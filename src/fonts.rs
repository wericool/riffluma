use ab_glyph::FontArc;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{Arc, OnceLock},
};

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptionFont {
    #[default]
    Segoe,
    Georgia,
    Consolas,
    Trebuchet,
    Impact,
}
impl CaptionFont {
    pub const ALL: [Self; 5] = [
        Self::Segoe,
        Self::Georgia,
        Self::Consolas,
        Self::Trebuchet,
        Self::Impact,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Segoe => "Segoe UI",
            Self::Georgia => "Georgia",
            Self::Consolas => "Consolas",
            Self::Trebuchet => "Trebuchet MS",
            Self::Impact => "Impact",
        }
    }
}
struct Family {
    font: CaptionFont,
    regular: PathBuf,
    bold: PathBuf,
    loaded: OnceLock<Option<(FontArc, FontArc)>>,
}
#[derive(Clone)]
pub struct Fonts {
    pub regular: FontArc,
    pub bold: FontArc,
    choices: Arc<Vec<Family>>,
}
impl Fonts {
    pub fn load() -> Result<Self> {
        let dir = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| "C:/Windows".into())
            .join("Fonts");
        let read = |a: &str, b: &str| -> Result<FontArc> {
            let bytes = std::fs::read(dir.join(a)).or_else(|_| std::fs::read(dir.join(b)))?;
            FontArc::try_from_vec(bytes).context("Не удалось открыть шрифт Windows")
        };
        let choices = [
            (CaptionFont::Georgia, "georgia.ttf", "georgiab.ttf"),
            (CaptionFont::Consolas, "consola.ttf", "consolab.ttf"),
            (CaptionFont::Trebuchet, "trebuc.ttf", "trebucbd.ttf"),
            (CaptionFont::Impact, "impact.ttf", "impact.ttf"),
        ]
        .into_iter()
        .filter_map(|(font, a, b)| {
            let (regular, bold) = (dir.join(a), dir.join(b));
            (regular.is_file() && bold.is_file()).then_some(Family {
                font,
                regular,
                bold,
                loaded: OnceLock::new(),
            })
        })
        .collect();
        Ok(Self {
            regular: read("segoeui.ttf", "arial.ttf")?,
            bold: read("seguisb.ttf", "arialbd.ttf")?,
            choices: Arc::new(choices),
        })
    }
    pub fn available(&self, font: CaptionFont) -> bool {
        font == CaptionFont::Segoe || self.choices.iter().any(|f| f.font == font)
    }
    pub fn caption(&self, font: CaptionFont) -> (&FontArc, &FontArc) {
        if let Some(f) = self.choices.iter().find(|f| f.font == font)
            && let Some((regular, bold)) = f.loaded.get_or_init(|| {
                let regular = FontArc::try_from_vec(std::fs::read(&f.regular).ok()?).ok()?;
                let bold = if f.bold == f.regular {
                    regular.clone()
                } else {
                    FontArc::try_from_vec(std::fs::read(&f.bold).ok()?).ok()?
                };
                Some((regular, bold))
            })
        {
            return (regular, bold);
        }
        (&self.regular, &self.bold)
    }
}
