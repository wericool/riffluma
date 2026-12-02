use crate::art::{Design, Effect, Rgb, band, blend};
use crate::audio::{BANDS, Signal};
use std::f32::consts::{PI, TAU};
use tiny_skia::{
    FillRule, FilterQuality, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, PixmapPaint,
    Rect, Stroke, Transform,
};
mod studio;

type Pt = (f32, f32);
fn ink(rgb: Rgb, a: u8) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(rgb[0], rgb[1], rgb[2], a);
    p
}
fn path(points: impl IntoIterator<Item = Pt>, closed: bool) -> Option<Path> {
    let mut p = PathBuilder::new();
    let mut it = points.into_iter();
    let (x, y) = it.next()?;
    p.move_to(x, y);
    for (x, y) in it {
        p.line_to(x, y);
    }
    if closed {
        p.close();
    }
    p.finish()
}
fn line(p: &mut Pixmap, s: &Path, color: Rgb, alpha: u8, width: f32) {
    let stroke = Stroke {
        width: width.max(0.55),
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    };
    p.stroke_path(s, &ink(color, alpha), &stroke, Transform::identity(), None);
}
fn glow(p: &mut Pixmap, s: &Path, color: Rgb, width: f32) {
    line(p, s, color, 18, width * 7.);
    line(p, s, color, 42, width * 3.);
    line(p, s, color, 232, width);
}
fn dot(p: &mut Pixmap, x: f32, y: f32, r: f32, c: Rgb, a: u8) {
    if let Some(path) = PathBuilder::from_circle(x, y, r.max(0.38)) {
        p.fill_path(
            &path,
            &ink(c, a),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}
fn random(n: usize) -> f32 {
    let mut x = (n as u32 + 3).wrapping_mul(0x9E3779B9);
    x ^= x >> 16;
    x = x.wrapping_mul(0x85ebca6b);
    x ^= x >> 13;
    (x as f64 / u32::MAX as f64) as f32
}
struct Field<'a> {
    w: f32,
    h: f32,
    s: f32,
    c: Rgb,
    alt: Rgb,
    bright: Rgb,
    amount: f32,
    t: f32,
    sig: &'a Signal,
}
impl Field<'_> {
    fn freq(&self, x: f32) -> f32 {
        (band(self.sig, x) * self.amount).min(1.45)
    }
    fn level(&self) -> f32 {
        (self.sig.level * self.amount).min(1.4)
    }
    fn polar(&self, a: f32, r: f32) -> Pt {
        (
            self.w * 0.5 + a.cos() * self.s * r,
            self.h * 0.5 + a.sin() * self.s * r,
        )
    }
    fn curve(&self, steps: usize, start: f32, range: f32, rad: impl Fn(f32) -> f32) -> Path {
        path(
            (0..=steps).map(|i| {
                let a = start + range * i as f32 / steps as f32;
                self.polar(a, rad(a))
            }),
            range.abs() >= TAU,
        )
        .unwrap()
    }
    fn dust(&self, p: &mut Pixmap, n: usize) {
        for i in 0..n {
            let x = random(3 * i) * self.w;
            let y = random(3 * i + 1) * self.h;
            let f = self.freq(random(3 * i + 2));
            dot(
                p,
                x,
                y,
                self.s * (0.0016 + 0.002 * f),
                self.bright,
                (35. + 115. * f).min(230.) as u8,
            );
        }
    }
}
pub fn draw(p: &mut Pixmap, d: &Design, sig: &Signal, t: f32) {
    if d.bottom {
        let h = (p.height() as f32 * 0.48).round().max(1.) as u32;
        let mut fx = Pixmap::new(p.width(), h).unwrap();
        paint(&mut fx, d, sig, t);
        p.draw_pixmap(
            0,
            (p.height() - h) as i32,
            fx.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    } else {
        paint(p, d, sig, t);
    }
}
fn paint(p: &mut Pixmap, d: &Design, sig: &Signal, t: f32) {
    let c = d.accent;
    let secondary = blend([c[2], c[0], c[1]], [159, 110, 255], 0.44);
    let f = Field {
        w: p.width() as f32,
        h: p.height() as f32,
        s: p.width().min(p.height()) as f32,
        c,
        alt: secondary,
        bright: blend(c, [250, 254, 255], 0.74),
        amount: d.intensity,
        t,
        sig,
    };
    match d.effect {
        Effect::Synthwave => studio::synthwave(p, &f),
        Effect::Kaleidoscope => studio::kaleidoscope(p, &f),
        Effect::Vinyl => studio::vinyl(p, &f),
        Effect::Terrain => studio::terrain(p, &f),
        Effect::Meteors => studio::meteors(p, &f),
        Effect::Helix => studio::helix(p, &f),
        Effect::Eclipse => eclipse(p, &f),
        Effect::Aurora => aurora(p, &f),
        Effect::Stars => stars(p, &f),
        Effect::Circle | Effect::Rays | Effect::Orbit | Effect::Ring => radial(p, &f, d.effect),
        Effect::Spectrum => spectrum(p, &f),
        Effect::Wave | Effect::Scope => wave(p, &f, d.effect),
        Effect::Neon => neon(p, &f),
        Effect::None => {}
    }
}
fn eclipse(p: &mut Pixmap, f: &Field) {
    f.dust(p, 48);
    let base = 0.267 + 0.045 * f.level();
    let rim = |a: f32| {
        let index = (a * 0.5 - 0.63).sin().abs();
        base + 0.038 * f.freq(index)
            + 0.011 * (3. * a + 0.37 * f.t).sin()
            + 0.008 * (6. * a - 0.52 * f.t).sin() * f.level()
    };
    for k in (1..=4).rev() {
        let q = k as f32;
        let contour = f.curve(144, -PI, TAU, |a| {
            rim(a) + q * (0.006 + 0.004 * (2. * a + f.t * 0.24).sin())
        });
        line(
            p,
            &contour,
            blend(f.c, f.alt, q / 4.),
            (85. / q) as u8,
            f.s * 0.003,
        );
    }
    let ring = f.curve(170, -PI, TAU, rim);
    glow(p, &ring, f.c, f.s * 0.006);
    let arc = f.curve(95, 2.52 + 0.28 * (f.t * 0.19).sin(), 2.89, |a| {
        rim(a) - 0.005
    });
    glow(p, &arc, f.bright, f.s * (0.005 + 0.003 * f.level()));
    for i in 0..4 {
        let a = 3.0 + i as f32 * 0.76 + f.t * (0.13 + i as f32 * 0.023);
        let (x, y) = f.polar(a, rim(a) + 0.015);
        let r = f.s * (0.003 + 0.006 * f.freq(i as f32 / 4.));
        dot(p, x, y, r * 3.3, f.c, 31);
        dot(p, x, y, r, f.bright, 245);
    }
}
fn aurora(p: &mut Pixmap, f: &Field) {
    f.dust(p, 46);
    for k in 0..4 {
        let k = k as f32;
        let center = |x: f32| {
            let v = (TAU * (x * 0.74 + k * 0.082) + f.t * 0.32).sin() * 0.11
                + (TAU * (x * 1.6 - k * 0.081) - f.t * 0.21).cos() * 0.055;
            let freq = f.freq((x * 0.87 + k * 0.05).clamp(0., 1.));
            f.h * (0.37 + k * 0.070 + v - freq * 0.14)
        };
        let top: Vec<_> = (0..=72)
            .map(|i| {
                let x = i as f32 / 72.;
                (x * f.w, center(x))
            })
            .collect();
        let lower = (0..=72).rev().map(|i| {
            let x = i as f32 / 72.;
            (
                x * f.w,
                center(x) + f.h * (0.11 + 0.07 * (x * PI).sin() + f.freq(x) * 0.07),
            )
        });
        let color = blend(f.c, f.alt, k / 3.);
        let sheet = path(top.iter().copied().chain(lower), true).unwrap();
        p.fill_path(
            &sheet,
            &ink(color, 29),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
        let edge = path(top, false).unwrap();
        glow(p, &edge, color, f.s * (0.0025 + 0.0016 * k));
        for n in 0..45 {
            let x = (n as f32 + 0.36 * k) / 45.;
            let y = center(x);
            let tip = y + f.h * (0.016 + 0.073 * f.freq(x));
            if let Some(ray) = path([(x * f.w, y), (x * f.w - f.s * 0.013, tip)], false) {
                line(p, &ray, color, 38, f.s * 0.002);
            }
        }
    }
}
fn stars(p: &mut Pixmap, f: &Field) {
    f.dust(p, 56);
    let nodes: Vec<_> = (0..31)
        .map(|i| {
            let seed = random(i * 5 + 17);
            let v = f.freq(seed);
            let phase = seed * TAU + f.t * (0.13 + seed * 0.23);
            let x = (0.065 + 0.87 * random(i * 5) + 0.027 * phase.sin() * (0.3 + v)) * f.w;
            let y = (0.09 + 0.82 * random(i * 5 + 1) + 0.042 * phase.cos() * (0.3 + v)) * f.h;
            (x, y, v)
        })
        .collect();
    for (i, &(x, y, v)) in nodes.iter().enumerate() {
        for &(xx, yy, u) in nodes.iter().skip(i + 1) {
            let dist = ((xx - x).hypot(yy - y) / f.s).min(1.);
            if dist < 0.24 {
                let s = path([(x, y), (xx, yy)], false).unwrap();
                line(
                    p,
                    &s,
                    blend(f.c, f.alt, random(i)),
                    ((1. - dist / 0.24) * (65. + 100. * v.max(u))) as u8,
                    f.s * 0.0027,
                );
            }
        }
        let r = f.s * (0.0029 + v * 0.008);
        let c = blend(f.c, f.bright, random(i * 3));
        dot(p, x, y, r * 3.9, c, 25);
        dot(p, x, y, r * 1.65, c, 75);
        dot(p, x, y, r, c, 247);
        if i % 7 == 0 {
            let a = r * (2.5 + v);
            for (dx, dy) in [(a, 0.), (0., a)] {
                line(
                    p,
                    &path([(x - dx, y - dy), (x + dx, y + dy)], false).unwrap(),
                    f.bright,
                    185,
                    f.s * 0.0019,
                );
            }
        }
    }
}
fn radial(p: &mut Pixmap, f: &Field, effect: Effect) {
    if effect == Effect::Ring {
        let r = 0.16 + 0.227 * f.level().min(1.2);
        let ring = f.curve(124, 0., TAU, |_| r);
        glow(p, &ring, f.c, f.s * 0.015);
        let thin = f.curve(124, 0., TAU, |_| r + 0.022);
        line(p, &thin, f.bright, 117, f.s * 0.003);
        return;
    }
    let n = if effect == Effect::Rays { 72 } else { 64 };
    for i in 0..n {
        let u = i as f32 / n as f32;
        let a = u * TAU - PI * 0.5;
        let idx = (u * 2. - 1.).abs();
        let v = f.freq(idx);
        let tint = blend(f.c, f.alt, idx * 0.8);
        let (inner, outer) = match effect {
            Effect::Rays => (0.062, 0.12 + 0.30 * v),
            Effect::Orbit => (0.275, 0.288 + 0.13 * v),
            _ => (0.22, 0.234 + 0.21 * v),
        };
        let angle = if effect == Effect::Orbit {
            a + f.t * 0.12
        } else {
            a
        };
        line(
            p,
            &path([f.polar(angle, inner), f.polar(angle, outer)], false).unwrap(),
            tint,
            235,
            f.s * if effect == Effect::Rays { 0.005 } else { 0.011 },
        );
        if effect == Effect::Orbit {
            let angle = a - f.t * 0.19;
            line(
                p,
                &path(
                    [
                        f.polar(angle, 0.127),
                        f.polar(angle, 0.141 + 0.10 * f.freq(1. - idx)),
                    ],
                    false,
                )
                .unwrap(),
                blend(f.bright, f.alt, idx),
                220,
                f.s * 0.007,
            );
        }
    }
}
fn spectrum(p: &mut Pixmap, f: &Field) {
    let n = 32;
    let step = f.w * 0.89 / n as f32;
    for i in 0..n {
        let u = i as f32 / (n - 1) as f32;
        let x = f.w * 0.055 + i as f32 * step;
        let h = (0.012 + 0.69 * f.freq(u)).min(0.86) * f.h;
        let b = f.h * 0.90;
        if let Some(r) = Rect::from_xywh(x, b - h, step * 0.66, h) {
            p.fill_rect(
                r,
                &ink(blend(f.c, f.alt, u), 222),
                Transform::identity(),
                None,
            );
        }
        if let Some(r) = Rect::from_xywh(x, b - h, step * 0.66, f.h * 0.008) {
            p.fill_rect(r, &ink(f.bright, 255), Transform::identity(), None);
        }
    }
}
fn wave(p: &mut Pixmap, f: &Field, e: Effect) {
    let points = f.sig.wave.iter().enumerate().map(|(i, &(l, r))| {
        if e == Effect::Wave {
            (
                f.w * (0.04 + 0.92 * i as f32 / 95.),
                f.h * (0.5 + (l + r) * 0.17 * f.amount),
            )
        } else {
            (
                f.w * 0.5 + (l - r) * 0.205 * f.s * f.amount,
                f.h * 0.5 + (l + r) * 0.205 * f.s * f.amount,
            )
        }
    });
    if let Some(line) = path(points, false) {
        glow(p, &line, f.c, f.s * 0.007);
    }
}
fn neon(p: &mut Pixmap, f: &Field) {
    let mut small = Pixmap::new(48, BANDS as u32).unwrap();
    for (x, col) in f.sig.history.iter().enumerate() {
        for (y, v) in col.iter().enumerate() {
            let val = (*v as f32 / 255. * f.amount).min(1.);
            let c = if val < 0.5 {
                blend(f.alt, f.c, val * 2.)
            } else {
                blend(f.c, f.bright, (val - 0.5) * 2.)
            };
            let alpha = (val * 1.55).min(1.);
            let idx = ((BANDS - 1 - y) * 48 + x) * 4;
            for (dst, channel) in small.data_mut()[idx..idx + 3].iter_mut().zip(c) {
                *dst = (channel as f32 * alpha) as u8;
            }
            small.data_mut()[idx + 3] = (alpha * 255.) as u8;
        }
    }
    let paint = PixmapPaint {
        quality: FilterQuality::Bilinear,
        ..Default::default()
    };
    p.draw_pixmap(
        0,
        0,
        small.as_ref(),
        &paint,
        Transform::from_scale(f.w / 48., f.h / BANDS as f32),
        None,
    );
}
