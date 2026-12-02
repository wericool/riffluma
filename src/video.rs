use crate::art::{Cover, Design, Effect};
use serde::{Deserialize, Serialize};

pub const FRAME_RATES: [usize; 9] = [1, 12, 15, 24, 25, 30, 48, 50, 60];
pub const EDGES: [u32; 7] = [240, 360, 480, 720, 1080, 1280, 1920];
pub const MAX_EDGE: u32 = 1920;

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Aspect {
    #[default]
    Cover,
    Square,
    Landscape,
    Portrait,
}
impl Aspect {
    pub const ALL: [Self; 4] = [Self::Cover, Self::Square, Self::Landscape, Self::Portrait];
    pub fn name(self) -> &'static str {
        match self {
            Self::Cover => "По обложке",
            Self::Square => "Квадрат · 1:1",
            Self::Landscape => "Горизонтальный · 16:9",
            Self::Portrait => "Вертикальный · 9:16",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoSettings {
    pub manual: bool,
    pub aspect: Aspect,
    pub edge: u32,
    pub fps: usize,
    pub bitrate: u32,
}
impl Default for VideoSettings {
    fn default() -> Self {
        Self {
            manual: false,
            aspect: Aspect::Cover,
            edge: 1280,
            fps: 30,
            bitrate: 2500,
        }
    }
}

#[derive(Clone, Copy)]
pub struct VideoFormat {
    pub size: (u32, u32),
    pub fps: usize,
    pub target_kbps: Option<u32>,
}

pub fn fit((w, h): (u32, u32), long_edge: u32) -> (u32, u32) {
    let m = u64::from(w.max(h));
    let scale = |v: u32| ((u64::from(v) * u64::from(long_edge) + m / 2) / m).max(1) as u32;
    (scale(w), scale(h))
}

impl VideoSettings {
    pub fn valid(&self) -> bool {
        EDGES.contains(&self.edge)
            && FRAME_RATES.contains(&self.fps)
            && (64..=30_000).contains(&self.bitrate)
    }
    pub fn format(&self, design: &Design, cover: Option<&Cover>) -> VideoFormat {
        let art = cover.map(|c| (c.pixels.width(), c.pixels.height()));
        let animated = design.effect != Effect::None;
        let text = !design.artist.trim().is_empty() || !design.title.trim().is_empty();
        let (w, h) = if self.manual {
            let ratio = match self.aspect {
                Aspect::Cover => art.unwrap_or((1, 1)),
                Aspect::Square => (1, 1),
                Aspect::Landscape => (16, 9),
                Aspect::Portrait => (9, 16),
            };
            fit(ratio, self.edge)
        } else if let Some((w, h)) = art {
            fit((w, h), w.max(h).min(360))
        } else if animated || text {
            (360, 360)
        } else {
            (100, 100)
        };
        VideoFormat {
            size: (w.next_multiple_of(2), h.next_multiple_of(2)),
            fps: if self.manual {
                self.fps
            } else if animated {
                15
            } else {
                1
            },
            target_kbps: self.manual.then_some(self.bitrate),
        }
    }
}
