use crate::art::{CaptionPos, Design, Fonts, Rgb, blend};
use ab_glyph::{Font, FontArc, ScaleFont, point};
use tiny_skia::Pixmap;
use unicode_segmentation::UnicodeSegmentation;

fn width(font: &FontArc, text: &str, size: f32) -> f32 {
    let s = font.as_scaled(size);
    let mut last = None;
    let mut x = 0.;
    for c in text.chars() {
        let id = s.glyph_id(c);
        if let Some(p) = last {
            x += s.kern(p, id);
        }
        x += s.h_advance(id);
        last = Some(id);
    }
    x
}
fn wrap(font: &FontArc, text: &str, size: f32, limit: f32) -> Vec<String> {
    let mut list = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let next = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if width(font, &next, size) <= limit {
            line = next;
            continue;
        }
        if !line.is_empty() {
            list.push(std::mem::take(&mut line));
        }
        for g in word.graphemes(true) {
            let mut test = line.clone();
            test.push_str(g);
            if !line.is_empty() && width(font, &test, size) > limit {
                list.push(std::mem::take(&mut line));
            }
            line.push_str(g);
        }
    }
    if !line.is_empty() {
        list.push(line);
    }
    list
}
fn fit(font: &FontArc, text: &str, mut size: f32, limit: f32, lines: usize) -> (f32, Vec<String>) {
    let min = size * 0.62;
    loop {
        let mut out = wrap(font, text, size, limit);
        if out.len() <= lines {
            return (size, out);
        }
        if size <= min {
            out.truncate(lines);
            let mut last = out.pop().unwrap();
            while !last.is_empty() && width(font, &format!("{last}…"), size) > limit {
                let pos = last.grapheme_indices(true).next_back().unwrap().0;
                last.truncate(pos);
            }
            last.push('…');
            out.push(last);
            return (size, out);
        }
        size = (size * 0.91).max(min);
    }
}
// All layer pixels are stored premultiplied, as required by tiny-skia.
fn over(layer: &mut Pixmap, x: i32, y: i32, rgb: Rgb, alpha: f32) {
    let (w, h) = (layer.width() as i32, layer.height() as i32);
    if x < 0 || y < 0 || x >= w || y >= h {
        return;
    }
    let i = ((y * w + x) * 4) as usize;
    let dst = &mut layer.data_mut()[i..i + 4];
    for k in 0..3 {
        dst[k] = (rgb[k] as f32 * alpha + dst[k] as f32 * (1. - alpha)).round() as u8;
    }
    dst[3] = (255. * alpha + dst[3] as f32 * (1. - alpha)).round() as u8;
}
fn draw_text(
    layer: &mut Pixmap,
    font: &FontArc,
    text: &str,
    size: f32,
    mut x: f32,
    baseline: f32,
    rgb: Rgb,
) {
    let s = font.as_scaled(size);
    let mut last = None;
    for c in text.chars() {
        let id = s.glyph_id(c);
        if let Some(prev) = last {
            x += s.kern(prev, id);
        }
        let mut g = id.with_scale(size);
        g.position = point(x, baseline);
        if let Some(out) = font.outline_glyph(g) {
            let rect = out.px_bounds();
            out.draw(|dx, dy, a| {
                over(
                    layer,
                    rect.min.x as i32 + dx as i32,
                    rect.min.y as i32 + dy as i32,
                    rgb,
                    a,
                )
            });
        }
        x += s.h_advance(id);
        last = Some(id);
    }
}
pub fn caption(w: u32, h: u32, design: &Design, fonts: &Fonts) -> Pixmap {
    let (regular, bold) = fonts.caption(design.font);
    let mut layer = Pixmap::new(w, h).unwrap();
    let (w, h) = (w as f32, h as f32);
    let margin = (w.min(h) * 0.065).max(1.);
    let limit = (w - 2. * margin).max(1.);
    let unit = (w * 0.112).min(h * 0.154) * design.text_scale;
    let (ts, title) = fit(bold, &design.title, unit, limit, 2);
    let (asize, artist) = fit(regular, &design.artist, (unit * 0.59).max(1.), limit, 1);
    let gap = if !title.is_empty() && !artist.is_empty() {
        unit * 0.14
    } else {
        0.
    };
    let height = ts * title.len() as f32 + asize * artist.len() as f32 + gap;
    let top = match design.caption {
        CaptionPos::Bottom => h - margin - height,
        CaptionPos::Center => (h - height) * 0.5,
        CaptionPos::Top => margin,
    }
    .max(0.);
    for y in 0..h as u32 {
        let dist = (top - y as f32).max(y as f32 - top - height).max(0.);
        let opacity = (1. - dist / (unit * 1.35).max(1.)).clamp(0., 1.) * 0.60;
        for px in layer.data_mut()
            [(y as usize * w as usize * 4)..((y as usize + 1) * w as usize * 4)]
            .as_chunks_mut::<4>()
            .0
        {
            px[3] = (opacity * 255.) as u8;
        }
    }
    let mut y = top;
    for (font, list, size, color) in [
        (regular, artist, asize, blend(design.accent, [255; 3], 0.56)),
        (bold, title, ts, [250, 251, 252]),
    ] {
        for text in list {
            let x = if design.caption == CaptionPos::Center {
                (w - width(font, &text, size)) * 0.5
            } else {
                margin
            };
            draw_text(
                &mut layer,
                font,
                &text,
                size,
                x,
                y + font.as_scaled(size).ascent(),
                color,
            );
            y += size;
        }
        y += gap;
    }
    layer
}
