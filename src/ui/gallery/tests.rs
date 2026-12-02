use super::*;
use crate::{art, ui::Studio};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Vec2};

struct Editor {
    ctx: Context,
    studio: Studio,
    time: f64,
    size: Vec2,
    labels: Vec<(String, Pos2)>,
}
impl Editor {
    fn new(w: f32, h: f32) -> Self {
        let ctx = Context::default();
        let studio = Studio::new(&ctx, Fonts::load().unwrap(), vec![], false);
        let mut editor = Self {
            ctx,
            studio,
            time: 0.,
            size: vec2(w, h),
            labels: Vec::new(),
        };
        editor.frame(vec![]);
        editor.frame(vec![]);
        editor
    }
    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.1;
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let output = self.ctx.run(raw, |ctx| self.studio.draw(ctx));
        self.labels.clear();
        for clipped in output.shapes {
            if let egui::Shape::Text(text) = clipped.shape {
                let center = text.visual_bounding_rect().center();
                if clipped.clip_rect.contains(center) {
                    self.labels.push((text.galley.job.text.clone(), center));
                }
            }
        }
    }
    fn rect(&self, id: egui::Id) -> Rect {
        self.ctx
            .read_response(id)
            .expect("виджет должен быть в окне")
            .rect
    }
    fn click(&mut self, id: egui::Id) {
        self.click_at(self.rect(id).center());
    }
    fn click_label(&mut self, label: &str) {
        let (_, pos) = self
            .labels
            .iter()
            .rev()
            .find(|(s, _)| s == label)
            .unwrap_or_else(|| panic!("Виджет {label} отсутствует"));
        self.click_at(*pos);
        self.frame(vec![]);
    }
    fn click_at(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.frame(vec![]);
    }
    fn open(&mut self) {
        self.click(egui::Id::new(SELECTOR));
        self.frame(vec![]);
        self.frame(vec![]);
        assert!(self.studio.gallery.is_some());
    }
    fn key(&mut self, key: Key, pressed: bool) {
        self.frame(vec![Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
    }
}
fn tile_id(slug: &str) -> egui::Id {
    egui::Id::new(("effect-tile", slug))
}

#[test]
fn gallery_compares_all_styles_and_commits_only_on_selection() {
    let mut e = Editor::new(989., 711.);
    let initial = e.studio.design.effect;
    e.open();
    let g = e.studio.gallery.as_ref().unwrap();
    assert_eq!(g.source_label(), "Демо-ритм");
    assert_eq!(g.tiles.len(), EFFECTS.len());
    let bounds = Rect::from_min_size(Pos2::ZERO, e.size);
    for (_, _, slug) in EFFECTS {
        let r = e.ctx.read_response(tile_id(slug)).unwrap();
        assert!(
            bounds.contains_rect(r.rect) && r.interact_rect.contains_rect(r.rect.shrink(1.)),
            "{slug}: {:?} / {:?}",
            r.rect,
            r.interact_rect
        );
    }
    let p = e.rect(tile_id("vinyl")).center();
    e.frame(vec![Event::PointerMoved(p)]);
    e.frame(vec![]);
    e.frame(vec![]);
    let g = e.studio.gallery.as_ref().unwrap();
    let motion = g.motion.as_ref().unwrap();
    assert_eq!(g.tiles[motion.tile].scene.design.effect, Effect::Vinyl);
    assert_ne!(motion.frame, g.samples.poster);
    assert_eq!(e.studio.design.effect, initial);
    e.key(Key::Escape, true);
    e.key(Key::Escape, false);
    assert!(e.studio.gallery.is_none());
    assert_eq!(e.studio.design.effect, initial);
    e.open();
    e.click(tile_id("kaleidoscope"));
    assert!(e.studio.gallery.is_none());
    assert_eq!(e.studio.design.effect, Effect::Kaleidoscope);
    assert_eq!(e.studio.scene.design.effect, Effect::Kaleidoscope);
    e.open();
    e.click(tile_id("none"));
    assert_eq!(e.studio.scene.fps(), 1);
}

#[test]
fn gallery_fits_narrow_editor_and_accepts_keyboard() {
    let mut e = Editor::new(540., 520.);
    // The formatting card is below the stage in the narrow layout.
    e.studio.open_gallery(&e.ctx);
    for _ in 0..4 {
        e.frame(vec![]);
    }
    let screen = Rect::from_min_size(Pos2::ZERO, e.size);
    for (_, _, slug) in EFFECTS {
        let r = e.ctx.read_response(tile_id(slug)).unwrap();
        assert!(
            screen.contains_rect(r.rect) && r.interact_rect.contains_rect(r.rect.shrink(1.)),
            "{slug}: {:?} / {:?}",
            r.rect,
            r.interact_rect
        );
    }
    let target = tile_id("meteors");
    e.ctx.memory_mut(|m| m.request_focus(target));
    e.frame(vec![]);
    e.key(Key::Enter, true);
    e.key(Key::Enter, false);
    assert!(e.studio.gallery.is_none());
    assert_eq!(e.studio.scene.design.effect, Effect::Meteors);
}

#[test]
fn editor_changes_font_and_video_through_visible_controls() {
    let mut e = Editor::new(989., 711.);
    e.click_label("Настройки видео");
    assert!(e.studio.video_dialog);
    e.click_label("Вручную");
    assert!(e.studio.video.manual);
    e.click_label("По обложке");
    e.click_label("Вертикальный · 9:16");
    e.click_label("30");
    e.click_label("24");
    e.click_label("Готово");
    assert!(!e.studio.video_dialog);
    assert_eq!(e.studio.scene.format.size, (720, 1280));
    assert_eq!(e.studio.scene.fps(), 24);
    e.click_label("Segoe UI");
    e.click_label("Georgia");
    assert!(e.studio.design.font == crate::fonts::CaptionFont::Georgia);
    e.click_label("Настройки видео");
    e.click_label("По умолчанию");
    e.click_label("Готово");
    assert_eq!(e.studio.scene.format.size, (360, 360));
    assert_eq!(e.studio.scene.fps(), 15);
}

#[test]
fn new_styles_respond_to_audio_at_a_fixed_time() {
    let samples = Samples::demo();
    let signal = &samples.frames[samples.poster];
    let quiet = Signal::default();
    let fonts = Fonts::load().unwrap();
    for effect in [
        Effect::Synthwave,
        Effect::Kaleidoscope,
        Effect::Vinyl,
        Effect::Terrain,
        Effect::Meteors,
        Effect::Helix,
    ] {
        let design = Design {
            effect,
            ..Default::default()
        };
        let scene = Scene::thumbnail(&design, None, &fonts, &Default::default());
        let a = scene.frame(&quiet, 1.3);
        let b = scene.frame(signal, 1.3);
        let changed = a
            .pixels()
            .iter()
            .zip(b.pixels())
            .filter(|(x, y)| x.red().abs_diff(y.red()) > 8 || x.green().abs_diff(y.green()) > 8)
            .count();
        assert!(
            changed > 140,
            "{effect:?} изменил только {changed} пикселей"
        );
    }
}
#[test]
fn thumbnail_preserves_cover_geometry_and_plain_frame() {
    let cover = Cover {
        pixels: tiny_skia::Pixmap::new(200, 360).unwrap(),
        name: String::new(),
    };
    let fonts = Fonts::load().unwrap();
    let design = Design {
        title: "Сигнал".into(),
        artist: "Демо".into(),
        effect: Effect::Helix,
        bottom: true,
        accent: art::COLORS[3].1,
        ..Default::default()
    };
    assert_eq!(
        Scene::thumbnail(&design, Some(&cover), &fonts, &Default::default()).size(),
        (87, 156)
    );
    let plain = Design {
        effect: Effect::None,
        ..Default::default()
    };
    assert_eq!(
        Scene::thumbnail(&plain, None, &fonts, &Default::default()).size(),
        (100, 100)
    );
}

#[test]
#[ignore = "Записывает снимок окна в RIFFLUMA_CAPTURE_PNG для визуальной проверки релиза"]
fn capture_native_gallery_or_editor() {
    use std::path::PathBuf;
    use winit::platform::windows::EventLoopBuilderExtWindows;
    struct Capture {
        studio: Studio,
        frames: usize,
        destination: PathBuf,
        view: String,
        tracks: tempfile::TempDir,
    }
    impl eframe::App for Capture {
        fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
            if self.frames == 0 {
                match self.view.as_str() {
                    "editor" | "video" => {
                        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
                        let fixture = root.join("tests/fixtures/tone.m4a");
                        let tracks = ["Этюд A.m4a", "Этюд Б.m4a"].map(|name| {
                            let path = self.tracks.path().join(name);
                            std::fs::copy(&fixture, &path).unwrap();
                            path
                        });
                        self.studio.add_tracks(ctx, Vec::from(tracks));
                        self.studio.design.artist = "RiffLuma".into();
                        self.studio.design.title = "Этюд A".into();
                        self.studio.design.font = crate::fonts::CaptionFont::Georgia;
                        self.studio.design.effect = Effect::Synthwave;
                        self.studio.video = crate::video::VideoSettings {
                            manual: true,
                            aspect: crate::video::Aspect::Landscape,
                            ..Default::default()
                        };
                        self.studio.video_dialog = self.view == "video";
                    }
                    _ => self.studio.open_gallery(ctx),
                }
            }
            if self.frames > 0
                && self.studio.track.is_some()
                && self.studio.player.position().0 == 0
            {
                self.studio.player.seek(crate::ui::sample(0.8));
            }
            self.studio.draw(ctx);
            let image = ctx.input(|i| {
                i.events.iter().find_map(|e| {
                    if let Event::Screenshot { image, .. } = e {
                        Some(image.clone())
                    } else {
                        None
                    }
                })
            });
            if let Some(image) = image {
                let [w, h] = image.size;
                let rgba: Vec<_> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                image::save_buffer(
                    &self.destination,
                    &rgba,
                    w as u32,
                    h as u32,
                    image::ColorType::Rgba8,
                )
                .unwrap();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else if self.frames >= 12 && self.studio.loading.is_none() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            }
            self.frames += 1;
            ctx.request_repaint();
        }
    }
    let destination =
        PathBuf::from(std::env::var_os("RIFFLUMA_CAPTURE_PNG").expect("Укажите файл снимка"));
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([989., 711.])
            .with_active(false)
            .with_taskbar(false),
        event_loop_builder: Some(Box::new(|builder| {
            builder.with_any_thread(true);
        })),
        ..Default::default()
    };
    eframe::run_native(
        "RiffLuma",
        opts,
        Box::new(move |cc| {
            Ok(Box::new(Capture {
                studio: Studio::new(&cc.egui_ctx, Fonts::load()?, vec![], false),
                frames: 0,
                tracks: tempfile::tempdir()?,
                view: std::env::var("RIFFLUMA_CAPTURE_VIEW").unwrap_or_default(),
                destination,
            }))
        }),
    )
    .unwrap();
}
