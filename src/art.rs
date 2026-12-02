pub use crate::fonts::{CaptionFont, Fonts};
use crate::{
    audio::{BANDS, Signal},
    effects, lettering,
    video::{self, MAX_EDGE, VideoFormat, VideoSettings},
};
use anyhow::{Context, Result};
use image::{DynamicImage, ImageDecoder, ImageReader};
use std::{path::Path, sync::Arc};
use tiny_skia::{Color, FilterQuality, Pixmap, PixmapPaint, Transform};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    Synthwave,
    Kaleidoscope,
    Vinyl,
    Terrain,
    Meteors,
    Helix,
    Eclipse,
    Aurora,
    Stars,
    Circle,
    Ring,
    Orbit,
    Rays,
    Neon,
    Spectrum,
    Wave,
    Scope,
    None,
}
pub const EFFECTS: [(Effect, &str, &str); 18] = [
    (Effect::Synthwave, "Синтвейв", "synthwave"),
    (Effect::Kaleidoscope, "Калейдоскоп", "kaleidoscope"),
    (Effect::Vinyl, "Винил", "vinyl"),
    (Effect::Terrain, "Горный рельеф", "terrain"),
    (Effect::Meteors, "Метеоры", "meteors"),
    (Effect::Helix, "Двойная спираль", "helix"),
    (Effect::Eclipse, "Затмение", "eclipse"),
    (Effect::Aurora, "Северное сияние", "aurora"),
    (Effect::Stars, "Созвездие", "stars"),
    (Effect::Circle, "Круговой спектр", "circle"),
    (Effect::Ring, "Пульсирующее кольцо", "ring"),
    (Effect::Orbit, "Двойная орбита", "orbit"),
    (Effect::Rays, "Звуковые лучи", "rays"),
    (Effect::Neon, "Неоновый спектр", "neon"),
    (Effect::Spectrum, "Эквалайзер", "spectrum"),
    (Effect::Wave, "Звуковая волна", "wave"),
    (Effect::Scope, "Стереоскоп", "scope"),
    (Effect::None, "Без визуализации", "none"),
];
impl Effect {
    pub fn name(self) -> &'static str {
        EFFECTS.iter().find(|e| e.0 == self).unwrap().1
    }
    pub fn uses_history(self) -> bool {
        matches!(self, Self::Neon | Self::Terrain)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptionPos {
    Bottom,
    Center,
    Top,
}
impl CaptionPos {
    pub fn name(self) -> &'static str {
        match self {
            Self::Bottom => "Снизу",
            Self::Center => "По центру",
            Self::Top => "Сверху",
        }
    }
}
pub type Rgb = [u8; 3];
pub const COLORS: [(&str, Rgb); 5] = [
    ("Мята", [106, 244, 197]),
    ("Лаванда", [181, 149, 255]),
    ("Янтарь", [255, 185, 93]),
    ("Роза", [255, 123, 164]),
    ("Лёд", [111, 203, 255]),
];
#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Design {
    pub effect: Effect,
    pub accent: Rgb,
    pub intensity: f32,
    pub bottom: bool,
    pub artist: String,
    #[serde(skip)]
    pub title: String,
    pub font: CaptionFont,
    pub caption: CaptionPos,
    pub text_scale: f32,
}
impl Default for Design {
    fn default() -> Self {
        Self {
            effect: Effect::Eclipse,
            accent: COLORS[0].1,
            intensity: 1.,
            bottom: false,
            artist: String::new(),
            title: String::new(),
            font: CaptionFont::default(),
            caption: CaptionPos::Bottom,
            text_scale: 1.,
        }
    }
}
pub struct Cover {
    pub pixels: Pixmap,
    pub name: String,
}
impl Cover {
    pub fn load(path: &Path) -> Result<Arc<Self>> {
        let reader = ImageReader::open(path)?.with_guessed_format()?;
        let mut decoder = reader
            .into_decoder()
            .context("Не удалось открыть картинку")?;
        let orientation = decoder
            .orientation()
            .unwrap_or(image::metadata::Orientation::NoTransforms);
        let mut img = DynamicImage::from_decoder(decoder)?;
        img.apply_orientation(orientation);
        let im = if img.width() > MAX_EDGE || img.height() > MAX_EDGE {
            img.resize(MAX_EDGE, MAX_EDGE, image::imageops::FilterType::Lanczos3)
        } else {
            img
        }
        .to_rgba8();
        let (w, h) = im.dimensions();
        let mut pix = Pixmap::new(w, h).unwrap();
        pix.fill(Color::BLACK);
        for (x, y, p) in im.enumerate_pixels() {
            let i = ((y * w + x) * 4) as usize;
            let a = p[3] as u16;
            for k in 0..3 {
                pix.data_mut()[i + k] = ((p[k] as u16 * a + 127) / 255) as u8;
            }
        }
        Ok(Arc::new(Self {
            pixels: pix,
            name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
        }))
    }
}

#[derive(Clone)]
pub struct Scene {
    pub design: Design,
    pub format: VideoFormat,
    base: Arc<Pixmap>,
    captions: Option<Arc<Pixmap>>,
}
impl Scene {
    pub fn new(
        design: &Design,
        cover: Option<&Cover>,
        fonts: &Fonts,
        video: &VideoSettings,
    ) -> Self {
        Self::with_limit(design, cover, fonts, video, MAX_EDGE)
    }
    pub fn preview(
        design: &Design,
        cover: Option<&Cover>,
        fonts: &Fonts,
        video: &VideoSettings,
    ) -> Self {
        Self::with_limit(design, cover, fonts, video, 420)
    }
    pub fn thumbnail(
        design: &Design,
        cover: Option<&Cover>,
        fonts: &Fonts,
        video: &VideoSettings,
    ) -> Self {
        Self::with_limit(design, cover, fonts, video, 156)
    }
    fn with_limit(
        design: &Design,
        cover: Option<&Cover>,
        fonts: &Fonts,
        video: &VideoSettings,
        limit: u32,
    ) -> Self {
        let captions = !(design.artist.trim().is_empty() && design.title.trim().is_empty());
        let format = video.format(design, cover);
        let (w, h) = format.size;
        let (tw, th) = video::fit((w, h), w.max(h).min(limit));
        let mut base = Pixmap::new(tw, th).unwrap();
        base.fill(Color::BLACK);
        if let Some(c) = cover {
            let (cw, ch) = (c.pixels.width() as f32, c.pixels.height() as f32);
            let scale = (tw as f32 / cw).min(th as f32 / ch);
            let x = (tw as f32 - cw * scale) * 0.5;
            let y = (th as f32 - ch * scale) * 0.5;
            let paint = PixmapPaint {
                quality: FilterQuality::Bilinear,
                ..Default::default()
            };
            base.draw_pixmap(
                0,
                0,
                c.pixels.as_ref(),
                &paint,
                Transform::from_row(scale, 0., 0., scale, x, y),
                None,
            );
        }
        if design.effect != Effect::None {
            let w = base.width() as usize;
            let h = base.height() as f32;
            for (i, p) in base
                .data_mut()
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .enumerate()
            {
                let x = (i % w) as f32 / w as f32;
                let y = (i / w) as f32 / h;
                if design.bottom && y < 0.51 {
                    continue;
                }
                let fade = if design.bottom {
                    ((y - 0.51) * 7.).clamp(0., 1.)
                } else {
                    1.
                };
                let halo = (1. - ((x - 0.46).powi(2) * 2.2 + (y - 0.46).powi(2) * 1.5))
                    .clamp(0., 1.)
                    .powi(3);
                for (channel, tint) in p[..3].iter_mut().zip(design.accent) {
                    *channel = if cover.is_some() {
                        (*channel as f32 * (1. - 0.31 * fade)) as u8
                    } else {
                        ((2. + halo * (7. + tint as f32 * 0.052)) * fade) as u8
                    };
                }
            }
        }
        let (w, h) = (base.width(), base.height());
        let captions = captions.then(|| Arc::new(lettering::caption(w, h, design, fonts)));
        Self {
            design: design.clone(),
            format,
            base: Arc::new(base),
            captions,
        }
    }
    pub fn size(&self) -> (u32, u32) {
        (self.base.width(), self.base.height())
    }
    pub fn fps(&self) -> usize {
        self.format.fps
    }
    pub fn frame(&self, sig: &Signal, seconds: f32) -> Pixmap {
        let mut p = self.base.as_ref().clone();
        if self.design.effect != Effect::None {
            effects::draw(&mut p, &self.design, sig, seconds);
        }
        if let Some(text) = self.captions.as_deref() {
            p.draw_pixmap(
                0,
                0,
                text.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
        p
    }
}
// A bounded, deterministic interpolation across logarithmic FFT bands.
pub fn band(sig: &Signal, t: f32) -> f32 {
    let f = t.clamp(0., 1.) * (BANDS - 1) as f32;
    let a = f as usize;
    sig.bands[a] + (sig.bands[(a + 1).min(BANDS - 1)] - sig.bands[a]) * (f - a as f32)
}
pub fn blend(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t.clamp(0., 1.)) as u8)
}
