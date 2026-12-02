use crate::{art::Design, video::VideoSettings};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub design: Design,
    pub kbps: u16,
    pub video: VideoSettings,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            design: Design::default(),
            kbps: 192,
            video: VideoSettings::default(),
        }
    }
}
impl Preferences {
    fn path() -> Option<PathBuf> {
        if cfg!(test) {
            return None;
        }
        Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("RiffLuma/settings.json"))
    }
    pub fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self::default();
        };
        if path.exists() {
            return Self::read_from(&path).unwrap_or_default();
        }
        let migrated = path
            .parent()
            .and_then(Path::parent)
            .and_then(|root| Self::read_from(&root.join("DemoStudio/settings.json")));
        if let Some(settings) = migrated {
            let _ = settings.write_to(&path);
            return settings;
        }
        Self::default()
    }
    fn read_from(path: &Path) -> Option<Self> {
        if std::fs::metadata(path).ok()?.len() > 32_768 {
            return None;
        }
        let mut p: Self = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        p.design.artist = p.design.artist.chars().take(180).collect();
        p.design.intensity = p.design.intensity.clamp(0.30, 1.60);
        p.design.text_scale = p.design.text_scale.clamp(0.65, 1.45);
        if !matches!(p.kbps, 128 | 192 | 256) {
            p.kbps = 192;
        }
        if !p.video.valid() {
            p.video = VideoSettings::default();
        }
        Some(p)
    }
    pub fn store_if_changed(&self, design: &Design, kbps: u16, video: VideoSettings) {
        let mut design = design.clone();
        design.title.clear();
        let next = Self {
            design,
            kbps,
            video,
        };
        if *self != next
            && let Some(path) = Self::path()
        {
            let _ = next.write_to(&path);
        }
    }
    fn write_to(&self, path: &Path) -> anyhow::Result<()> {
        let dir = path.parent().unwrap();
        std::fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(&mut tmp, self)?;
        tmp.flush()?;
        tmp.persist(path)?;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_preferences_open_in_default_video_mode() {
        let old = r#"{"kbps":256,"design":{"artist":"Имя","effect":"vinyl"}}"#;
        let prefs: Preferences = serde_json::from_str(old).unwrap();
        assert_eq!(prefs.kbps, 256);
        assert!(prefs.design.font == crate::fonts::CaptionFont::Segoe && !prefs.video.manual);
        let mut custom = prefs;
        custom.video.manual = true;
        custom.video.fps = 60;
        custom.design.font = crate::fonts::CaptionFont::Georgia;
        let json = serde_json::to_string(&custom).unwrap();
        assert!(serde_json::from_str::<Preferences>(&json).unwrap() == custom);
    }
    #[test]
    fn settings_store_artist_but_never_song_title() {
        let mut p = Preferences::default();
        p.design.artist = "Имя".into();
        p.design.title = "Личный черновик".into();
        let s = serde_json::to_string(&p).unwrap();
        assert!(s.contains("Имя"));
        assert!(!s.contains("черновик"));
    }
}
