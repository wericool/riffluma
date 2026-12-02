mod gallery;
mod queue;
mod video_panel;
use crate::{
    art::{self, CaptionFont, CaptionPos, Cover, Design, Effect, Fonts, Scene},
    audio::{self, Player, RATE, Track},
    media,
    preferences::Preferences,
    timeline::{Timeline, clock},
    video::VideoSettings,
};
use ab_glyph::Font;
use anyhow::Result;
use eframe::egui::{
    self, Align, Align2, Button, Color32 as C, FontFamily, FontId, Frame, Layout, Margin, RichText,
    Stroke, StrokeKind, pos2, vec2,
};
use std::{
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

const BG: C = C::from_rgb(17, 21, 26);
const PANEL: C = C::from_rgb(28, 33, 40);
const LINE: C = C::from_rgb(50, 58, 66);
const TEXT: C = C::from_rgb(236, 241, 245);
const DIM: C = C::from_rgb(164, 178, 188);
const MINT: C = C::from_rgb(117, 239, 197);
const DARK: C = C::from_rgb(14, 32, 28);
const AUDIO: &[&str] = &[
    "m4a", "mp3", "wav", "flac", "opus", "ogg", "aac", "webm", "mp4", "m4v", "mov", "mkv", "aif",
    "aiff", "wma", "caf", "ac3", "eac3",
];
const PICTURES: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp", "gif"];
fn strong(s: impl Into<String>, size: f32) -> RichText {
    RichText::new(s)
        .font(FontId::new(size, FontFamily::Name("studio-bold".into())))
        .color(TEXT)
}
fn dim(s: impl Into<String>) -> RichText {
    RichText::new(s).size(12.).color(DIM)
}
fn card() -> Frame {
    Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1_f32, LINE))
        .corner_radius(12)
        .inner_margin(16)
}
fn button(s: impl Into<String>) -> Button<'static> {
    Button::new(RichText::new(s).size(13.5))
        .min_size(vec2(0., 29.))
        .corner_radius(6)
}
fn configure(ctx: &egui::Context, fonts: &Fonts) {
    let mut defs = egui::FontDefinitions::empty();
    let mut add = |name: &str, data: &[u8], family: FontFamily| {
        defs.font_data.insert(
            name.into(),
            Arc::new(egui::FontData::from_owned(data.to_vec())),
        );
        defs.families.insert(family, vec![name.into()]);
    };
    add("Segoe", fonts.regular.font_data(), FontFamily::Proportional);
    add(
        "Segoe Semibold",
        fonts.bold.font_data(),
        FontFamily::Name("studio-bold".into()),
    );
    let mono = std::env::var_os("WINDIR")
        .and_then(|d| std::fs::read(PathBuf::from(d).join("Fonts/consola.ttf")).ok());
    add(
        "Time",
        mono.as_deref().unwrap_or(fonts.regular.font_data()),
        FontFamily::Monospace,
    );
    ctx.set_fonts(defs);
    let mut s = (*ctx.style()).clone();
    s.visuals = egui::Visuals::dark();
    s.visuals.panel_fill = BG;
    s.visuals.window_fill = PANEL;
    s.visuals.override_text_color = Some(TEXT);
    s.visuals.extreme_bg_color = C::from_rgb(19, 24, 30);
    s.visuals.selection.bg_fill = C::from_rgb(57, 114, 99);
    s.visuals.selection.stroke = Stroke::new(1_f32, MINT);
    for w in [
        &mut s.visuals.widgets.inactive,
        &mut s.visuals.widgets.hovered,
        &mut s.visuals.widgets.active,
    ] {
        w.corner_radius = 6.into();
    }
    s.visuals.widgets.inactive.bg_fill = C::from_rgb(42, 49, 58);
    s.visuals.widgets.inactive.weak_bg_fill = C::from_rgb(42, 49, 58);
    s.visuals.widgets.inactive.bg_stroke = Stroke::new(1_f32, C::from_rgb(63, 73, 82));
    s.visuals.widgets.hovered.weak_bg_fill = C::from_rgb(55, 68, 73);
    s.visuals.widgets.hovered.bg_stroke = Stroke::new(1_f32, C::from_rgb(105, 158, 143));
    s.spacing.item_spacing = vec2(8., 7.);
    s.spacing.button_padding = vec2(10., 4.);
    s.spacing.interact_size.y = 26.;
    s.spacing.combo_height = 285.;
    s.text_styles
        .insert(egui::TextStyle::Body, FontId::proportional(14.));
    s.text_styles
        .insert(egui::TextStyle::Button, FontId::proportional(14.));
    ctx.set_style(s);
}

enum Event {
    Track(u64, Result<Arc<Track>, String>),
    Started(usize),
    Rendered(usize, Result<PathBuf, String>),
    Finished(bool),
}
struct Job {
    cancel: Arc<AtomicBool>,
    percent: Arc<AtomicU8>,
    total: usize,
    ordinal: usize,
    current: String,
    saved: usize,
    errors: usize,
    last_error: String,
}
pub struct Studio {
    gallery: Option<gallery::Gallery>,
    measure_startup: bool,
    preferences: Preferences,
    fonts: Fonts,
    design: Design,
    cover: Option<Arc<Cover>>,
    cover_revision: u64,
    scene: Scene,
    scene_key: (Design, u64, VideoSettings),
    texture: Option<egui::TextureHandle>,
    frame_index: Option<(usize, usize, usize)>,
    track: Option<Arc<Track>>,
    player: Player,
    timeline: Timeline,
    selection: Range<f64>,
    kbps: u16,
    video: VideoSettings,
    video_dialog: bool,
    queue: Vec<queue::Entry>,
    active: Option<usize>,
    scroll_to_active: bool,
    load_id: u64,
    loading: Option<Arc<AtomicBool>>,
    export: Option<Job>,
    workers: Vec<(Arc<AtomicBool>, thread::JoinHandle<()>)>,
    tx: mpsc::Sender<Event>,
    rx: mpsc::Receiver<Event>,
    message: String,
    error: bool,
    last_path: Option<PathBuf>,
}
impl Studio {
    pub fn new(
        ctx: &egui::Context,
        fonts: Fonts,
        initial: Vec<PathBuf>,
        measure_startup: bool,
    ) -> Self {
        configure(ctx, &fonts);
        let preferences = Preferences::load();
        let mut design = preferences.design.clone();
        if !fonts.available(design.font) {
            design.font = CaptionFont::default();
        }
        let video = preferences.video;
        let scene = Scene::preview(&design, None, &fonts, &video);
        let key = (design.clone(), 0, video);
        let (tx, rx) = mpsc::channel();
        let mut app = Self {
            gallery: None,
            measure_startup,
            fonts,
            design,
            cover: None,
            cover_revision: 0,
            scene,
            scene_key: key,
            texture: None,
            frame_index: None,
            track: None,
            player: Default::default(),
            timeline: Default::default(),
            selection: 0.0..0.0,
            kbps: preferences.kbps,
            preferences,
            video,
            video_dialog: false,
            queue: Vec::new(),
            active: None,
            scroll_to_active: false,
            load_id: 0,
            loading: None,
            export: None,
            workers: Vec::new(),
            tx,
            rx,
            message: String::new(),
            error: false,
            last_path: None,
        };
        app.import_files(ctx, initial);
        app
    }
    fn note(&mut self, s: impl Into<String>, error: bool) {
        self.message = s.into();
        self.error = error;
    }
    fn load_audio(&mut self, ctx: &egui::Context, path: PathBuf) {
        let id = self.load_id;
        let cancel = Arc::new(AtomicBool::new(false));
        self.loading = Some(cancel.clone());
        let flag = cancel.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.note("Открываю звуковую дорожку…", false);
        self.workers.push((
            cancel,
            thread::spawn(move || {
                let result = Track::load(&path, &flag)
                    .map(Arc::new)
                    .map_err(|e| format!("{e:#}"));
                let _ = tx.send(Event::Track(id, result));
                ctx.request_repaint();
            }),
        ));
    }
    fn pick_audio(&mut self, ctx: &egui::Context) {
        if let Some(paths) = rfd::FileDialog::new()
            .set_title("Добавить треки")
            .add_filter("Аудио и видео", AUDIO)
            .add_filter("Все файлы", &["*"])
            .pick_files()
        {
            self.add_tracks(ctx, paths);
        }
    }
    fn open_cover(&mut self, path: &Path) {
        match Cover::load(path) {
            Ok(c) => {
                self.cover = Some(c);
                self.cover_revision += 1;
                self.note("", false);
            }
            Err(e) => self.note(format!("Картинка не открылась. {e:#}"), true),
        }
    }
    fn open_gallery(&mut self, ctx: &egui::Context) {
        self.gallery = Some(gallery::Gallery::new(
            ctx,
            &self.design,
            self.cover.as_deref(),
            &self.fonts,
            &self.video,
            self.track.as_deref().map(|t| {
                (
                    t,
                    sample(self.selection.start)..sample(self.selection.end),
                    self.player.position().0,
                )
            }),
        ));
        ctx.request_repaint();
    }
    fn import_files(&mut self, ctx: &egui::Context, paths: impl IntoIterator<Item = PathBuf>) {
        let (mut tracks, mut cover) = (Vec::new(), None);
        for p in paths {
            let ext = p
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            if PICTURES.contains(&ext.as_str()) {
                cover = Some(p);
            } else if AUDIO.contains(&ext.as_str()) {
                tracks.push(p);
            } else {
                self.note(
                    "Подойдут аудиофайл или картинка PNG, JPEG, WebP, BMP, GIF.",
                    true,
                );
            }
        }
        if let Some(p) = cover {
            self.open_cover(&p);
        }
        self.add_tracks(ctx, tracks);
    }
    fn process(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                Event::Track(id, result) if id == self.load_id => self.accept_track(ctx, result),
                Event::Started(i) => self.export_started(i),
                Event::Rendered(i, result) => self.export_result(i, result),
                Event::Finished(cancelled) => self.export_finished(cancelled),
                _ => {}
            }
        }
        self.workers.retain(|(_, handle)| !handle.is_finished());
        if let Some(e) = self.player.take_error() {
            self.note(e, true);
        }
        if self.export.is_some() {
            return;
        }
        let files = ctx.input_mut(|i| std::mem::take(&mut i.raw.dropped_files));
        if self.gallery.is_some() || self.video_dialog {
            if files.is_empty() {
                return;
            }
            self.gallery = None;
            self.video_dialog = false;
        }
        self.import_files(ctx, files.into_iter().filter_map(|f| f.path));
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::O)) {
            self.pick_audio(ctx);
        }
        if !ctx.wants_keyboard_input() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Space)) {
                self.play(false);
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Home))
                && let Some(t) = &self.track
            {
                self.timeline.reset(t.seconds());
            }
        }
    }
    fn play(&mut self, six: bool) {
        if self.loading.is_some() || self.track.is_none() {
            return;
        }
        let (p, running) = self.player.position();
        if running && !six {
            self.player.pause();
            return;
        }
        let start = sample(self.selection.start);
        let end = sample(self.selection.end);
        let from = if six || p < start || p >= end {
            start
        } else {
            p
        };
        let until = if six {
            (start + 6 * RATE).min(end)
        } else {
            end
        };
        if let Err(e) = self.player.play(from, until) {
            self.note(format!("Не удалось воспроизвести звук. {e:#}"), true);
        }
    }
    fn refresh_frame(&mut self, ctx: &egui::Context) {
        if self.scene_key.0 != self.design
            || self.scene_key.1 != self.cover_revision
            || self.scene_key.2 != self.video
        {
            self.scene = Scene::preview(
                &self.design,
                self.cover.as_deref(),
                &self.fonts,
                &self.video,
            );
            self.scene_key = (self.design.clone(), self.cover_revision, self.video);
            self.frame_index = None;
        }
        let (cursor, _) = self.player.position();
        let (mut start, mut end) = (sample(self.selection.start), sample(self.selection.end));
        if (cursor < start || cursor > end)
            && let Some(track) = &self.track
        {
            start = 0;
            end = track.frames();
        }
        let animated = self.design.effect != Effect::None;
        let step = RATE / self.scene.fps();
        // The live stage and the MP4 use the same frame times relative to the trim start.
        let n = if animated {
            cursor
                .clamp(start, end.saturating_sub(1).max(start))
                .saturating_sub(start)
                / step
        } else {
            0
        };
        if self.frame_index == Some((n, start, end)) {
            return;
        }
        let sig = if animated && let Some(t) = &self.track {
            audio::analyze(
                t,
                start + n * step,
                start,
                end,
                self.design.effect.uses_history(),
            )
        } else {
            Default::default()
        };
        let pix = self.scene.frame(&sig, n as f32 / self.scene.fps() as f32);
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [pix.width() as usize, pix.height() as usize],
            pix.data(),
        );
        if let Some(tex) = self.texture.as_mut() {
            tex.set(image, egui::TextureOptions::LINEAR);
        } else {
            self.texture = Some(ctx.load_texture("Кадр MP4", image, egui::TextureOptions::LINEAR));
        }
        self.frame_index = Some((n, start, end));
    }
    fn preview(&mut self, ui: &mut egui::Ui, stage_h: f32) {
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(strong("Предпросмотр", 18.));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (w, h) = self.scene.format.size;
                    ui.label(dim(format!("{w} × {h} · {} кадр/с", self.scene.fps())));
                });
            });
            let (r, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), stage_h), egui::Sense::hover());
            ui.painter().rect_filled(r, 6, C::from_rgb(12, 15, 19));
            if let Some(tex) = &self.texture {
                let size = tex.size_vec2();
                let factor = (r.width() / size.x).min(r.height() / size.y);
                let frame = egui::Rect::from_center_size(r.center(), size * factor);
                ui.painter().image(
                    tex.id(),
                    frame,
                    egui::Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                    C::WHITE,
                );
                ui.painter().rect_stroke(
                    frame,
                    0,
                    Stroke::new(0.7_f32, C::from_rgb(47, 54, 60)),
                    StrokeKind::Inside,
                );
            }
            ui.add_enabled_ui(self.track.is_some() && self.loading.is_none(), |ui| {
                ui.horizontal(|ui| {
                    let (p, playing) = self.player.position();
                    if ui
                        .add(button(if playing {
                            "Пауза"
                        } else {
                            "Слушать"
                        }))
                        .on_hover_text("Пробел")
                        .clicked()
                    {
                        self.play(false);
                    }
                    if ui
                        .add(button("Превью 6 с"))
                        .on_hover_text("Воспроизвести начало выбранного фрагмента")
                        .clicked()
                    {
                        self.play(true);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(clock(p as f64 / RATE as f64, false))
                                .monospace()
                                .color(DIM),
                        );
                    });
                });
            });
        });
    }
    fn look(&mut self, ui: &mut egui::Ui, min_height: f32) {
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !self.queue.is_empty() {
                ui.spacing_mut().item_spacing.y = 4.;
            }
            ui.set_min_height(min_height);
            ui.horizontal(|ui| {
                ui.label(strong("Оформление", 18.));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("caption-font")
                        .width(108.)
                        .selected_text(self.design.font.name())
                        .show_ui(ui, |ui| {
                            for font in CaptionFont::ALL {
                                if self.fonts.available(font) {
                                    ui.selectable_value(&mut self.design.font, font, font.name());
                                }
                            }
                        })
                        .response
                        .on_hover_text("Шрифт титров во всех видео");
                    ui.label(dim("Шрифт"));
                });
            });
            ui.columns(2, |cols| {
                cols[0].label(dim("Исполнитель"));
                cols[0]
                    .add(
                        egui::TextEdit::singleline(&mut self.design.artist)
                            .hint_text("Имя или псевдоним")
                            .char_limit(180)
                            .desired_width(f32::INFINITY)
                            .margin(Margin::symmetric(8, 5)),
                    )
                    .on_hover_text("Имя исполнителя в кадре видео");
                cols[1].label(dim("Название песни"));
                cols[1]
                    .add(
                        egui::TextEdit::singleline(&mut self.design.title)
                            .hint_text("Название трека")
                            .char_limit(240)
                            .desired_width(f32::INFINITY)
                            .margin(Margin::symmetric(8, 5)),
                    )
                    .on_hover_text("Название песни в кадре видео");
            });
            ui.label(dim("Визуализация"));
            if gallery::selector(ui, self.design.effect.name(), self.texture.as_ref()).clicked() {
                self.open_gallery(ui.ctx());
            }
            ui.horizontal(|ui| {
                ui.label(dim("Цвет"));
                for &(name, color) in &art::COLORS {
                    let (r, res) = ui.allocate_exact_size(vec2(24., 24.), egui::Sense::click());
                    if self.design.accent == color {
                        ui.painter()
                            .circle_stroke(r.center(), 10.6, Stroke::new(1.5_f32, TEXT));
                    }
                    ui.painter().circle_filled(
                        r.center(),
                        7.4,
                        C::from_rgb(color[0], color[1], color[2]),
                    );
                    if res.on_hover_text(name).clicked() {
                        self.design.accent = color;
                    }
                }
            });
            ui.horizontal(|ui| {
                if ui
                    .add(button(if self.cover.is_some() {
                        "Сменить обложку…"
                    } else {
                        "Добавить обложку…"
                    }))
                    .on_hover_text("Также можно перетащить картинку в окно")
                    .clicked()
                    && let Some(p) = rfd::FileDialog::new()
                        .set_title("Выберите обложку")
                        .add_filter("Картинки", PICTURES)
                        .pick_file()
                {
                    self.open_cover(&p);
                }
                if self.cover.is_some() && ui.small_button("Убрать").clicked() {
                    self.cover = None;
                    self.cover_revision += 1;
                }
                if let Some(c) = &self.cover {
                    ui.add(egui::Label::new(dim(&c.name)).truncate())
                        .on_hover_text(&c.name);
                }
            });
            ui.separator();
            egui::CollapsingHeader::new(dim("Параметры оформления")).show(ui, |ui| {
                egui::Grid::new("design-controls")
                    .num_columns(2)
                    .spacing(vec2(10., 7.))
                    .show(ui, |ui| {
                        ui.label(dim("Титры"));
                        egui::ComboBox::from_id_salt("text-location")
                            .selected_text(self.design.caption.name())
                            .show_ui(ui, |ui| {
                                for p in [CaptionPos::Bottom, CaptionPos::Center, CaptionPos::Top] {
                                    ui.selectable_value(&mut self.design.caption, p, p.name());
                                }
                            });
                        ui.end_row();
                        ui.label(dim("Размер текста"));
                        ui.add(
                            egui::Slider::new(&mut self.design.text_scale, 0.65..=1.45)
                                .custom_formatter(percent)
                                .custom_parser(parse_percent),
                        );
                        ui.end_row();
                        ui.label(dim("Эффект"));
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut self.design.bottom, false, "На весь кадр");
                            ui.selectable_value(&mut self.design.bottom, true, "Снизу");
                        });
                        ui.end_row();
                        ui.label(dim("Интенсивность"));
                        ui.add(
                            egui::Slider::new(&mut self.design.intensity, 0.30..=1.60)
                                .custom_formatter(percent)
                                .custom_parser(parse_percent),
                        );
                        ui.end_row();
                    });
            });
        });
    }
    fn waveform(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        card().inner_margin(13).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(strong("Фрагмент", 18.));
                if let Some(t) = &self.track {
                    ui.add(
                        egui::Label::new(dim(t
                            .source
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()))
                        .truncate(),
                    );
                }
                if let Some(t) = &self.track {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .small_button("Вся волна")
                            .on_hover_text("Сбросить масштаб · Home")
                            .clicked()
                        {
                            self.timeline.reset(t.seconds());
                        }
                    });
                }
            });
            if let Some(track) = self.track.clone() {
                let before = self.selection.clone();
                let pos = self.player.position().0 as f64 / RATE as f64;
                if let Some(t) = self.timeline.show(ui, &track, &mut self.selection, pos) {
                    self.player.seek(sample(t));
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(dim("Начало"));
                    ui.add(
                        egui::DragValue::new(&mut self.selection.start)
                            .speed(0.01)
                            .range(0.0..=(self.selection.end - 0.05).max(0.))
                            .fixed_decimals(3)
                            .suffix(" с"),
                    );
                    if ui
                        .small_button("А сюда")
                        .on_hover_text("Начало фрагмента на курсор")
                        .clicked()
                    {
                        self.selection.start = pos.clamp(0., (self.selection.end - 0.05).max(0.));
                    }
                    ui.label(dim("Конец"));
                    ui.add(
                        egui::DragValue::new(&mut self.selection.end)
                            .speed(0.01)
                            .range(
                                (self.selection.start + 0.05).min(track.seconds())
                                    ..=track.seconds(),
                            )
                            .fixed_decimals(3)
                            .suffix(" с"),
                    );
                    if ui
                        .small_button("Б сюда")
                        .on_hover_text("Конец фрагмента на курсор")
                        .clicked()
                    {
                        self.selection.end = pos.clamp(
                            (self.selection.start + 0.05).min(track.seconds()),
                            track.seconds(),
                        );
                    }
                    if ui.small_button("Весь трек").clicked() {
                        self.selection = 0.0..track.seconds();
                    }
                });
                if before != self.selection {
                    let end = sample(self.selection.end);
                    self.player.limit(end);
                    if self.player.position().1
                        && self.player.position().0 < sample(self.selection.start)
                    {
                        self.player.seek(sample(self.selection.start));
                    }
                }
            } else {
                let (r, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 76.), egui::Sense::click());
                ui.painter().rect_filled(r, 6, BG);
                ui.painter()
                    .rect_stroke(r, 6, Stroke::new(1_f32, LINE), StrokeKind::Inside);
                ui.painter().text(
                    r.center() - vec2(0., 9.),
                    Align2::CENTER_CENTER,
                    "Перетащите треки сюда",
                    FontId::proportional(17.),
                    TEXT,
                );
                ui.painter().text(
                    r.center() + vec2(0., 15.),
                    Align2::CENTER_CENTER,
                    "Можно сразу добавить и обложку",
                    FontId::proportional(12.),
                    DIM,
                );
                if resp.clicked() {
                    self.pick_audio(ctx);
                }
            }
        });
    }
}
fn percent(v: f64, _: std::ops::RangeInclusive<usize>) -> String {
    format!("{:.0} %", v * 100.)
}
fn parse_percent(s: &str) -> Option<f64> {
    s.trim()
        .trim_end_matches('%')
        .trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .map(|v| v / 100.)
}
pub fn sample(sec: f64) -> usize {
    (sec * RATE as f64).round() as usize
}
pub fn title_from_path(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    if let Some((name, id)) = stem.rsplit_once(" [")
        && let Some(id) = id.strip_suffix(']')
        && id.len() >= 8
        && id.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-')
    {
        return name.trim().into();
    }
    stem.trim().into()
}
fn output_name(design: &Design, path: &Path) -> String {
    let title = if design.title.trim().is_empty() {
        title_from_path(path)
    } else {
        design.title.trim().to_owned()
    };
    let name = if design.artist.trim().is_empty() {
        title
    } else {
        format!("{} — {title}", design.artist.trim())
    };
    let safe: String = name
        .chars()
        .take(100)
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let safe = safe.trim_matches(['.', ' ']);
    let safe = if safe.is_empty() { "Видео" } else { safe };
    let first = safe
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&first.as_str())
        || ["COM", "LPT"].iter().any(|prefix| {
            first.strip_prefix(prefix).is_some_and(|n| {
                matches!(
                    n,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        });
    format!("{}{safe}.mp4", if reserved { "_" } else { "" })
}
impl Studio {
    fn draw(&mut self, ctx: &egui::Context) {
        self.process(ctx);
        self.refresh_frame(ctx);
        let busy = self.export.is_some();
        egui::TopBottomPanel::top("top")
            .frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(22, 8)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (icon, _) = ui.allocate_exact_size(vec2(36., 36.), egui::Sense::hover());
                    ui.painter().rect_filled(icon, 10, MINT);
                    for (i, h) in [7., 13., 23., 16., 9.].into_iter().enumerate() {
                        let x = icon.center().x + (i as f32 - 2.) * 4.2;
                        ui.painter().line_segment(
                            [
                                pos2(x, icon.center().y - h * 0.5),
                                pos2(x, icon.center().y + h * 0.5),
                            ],
                            Stroke::new(2.4_f32, DARK),
                        );
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.;
                        ui.label(strong("RiffLuma", 24.));
                        ui.label(dim("Видео из музыки"));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add_enabled(!busy, button("Добавить треки…"))
                            .on_hover_text("Ctrl + O")
                            .clicked()
                        {
                            self.pick_audio(ctx);
                        }
                    });
                });
            });
        egui::TopBottomPanel::bottom("bottom")
            .frame(
                Frame::new()
                    .fill(PANEL)
                    .inner_margin(Margin::symmetric(22, 12)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let total = self.queue.len();
                    let controls = if total > 1 { 270. } else { 254. };
                    let status_w = (ui.available_width() - controls - 18.).max(95.);
                    ui.allocate_ui_with_layout(
                        vec2(status_w, 40.),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_max_width(status_w);
                            ui.spacing_mut().item_spacing.y = 1.;
                            if let Some(j) = &self.export {
                                let completed = j.ordinal.saturating_sub(1) as f32
                                    + j.percent.load(Ordering::Relaxed) as f32 / 100.;
                                ui.add(
                                    egui::Label::new(strong(
                                        format!(
                                            "{} / {}   {}",
                                            j.ordinal.max(1),
                                            j.total,
                                            j.current
                                        ),
                                        14.,
                                    ))
                                    .truncate(),
                                );
                                ui.add(
                                    egui::ProgressBar::new(completed / j.total as f32)
                                        .desired_width(status_w.min(340.))
                                        .desired_height(12.),
                                );
                            } else {
                                let status = if self.message.is_empty() {
                                    if self.track.is_some() {
                                        format!(
                                            "Фрагмент  {}",
                                            clock(self.selection.end - self.selection.start, true)
                                        )
                                    } else {
                                        "Готовое видео".into()
                                    }
                                } else {
                                    self.message.clone()
                                };
                                let color = if self.error {
                                    C::from_rgb(255, 154, 144)
                                } else if self.message.is_empty() {
                                    TEXT
                                } else {
                                    MINT
                                };
                                ui.add(
                                    egui::Label::new(RichText::new(&status).size(14.).color(color))
                                        .truncate(),
                                )
                                .on_hover_text(status);
                                if let Some(p) = self.last_path.as_ref().and_then(|p| p.parent()) {
                                    if ui.link("Открыть папку").clicked() {
                                        let _ = std::process::Command::new("explorer.exe")
                                            .arg(p)
                                            .spawn();
                                    }
                                } else {
                                    ui.label(dim(format!(
                                        "MP4 · H.264 · AAC {} кбит/с",
                                        self.kbps
                                    )));
                                }
                            }
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(j) = &self.export {
                            if ui.add(button("Отменить")).clicked() {
                                j.cancel.store(true, Ordering::Relaxed);
                            }
                        } else {
                            let all = total > 1;
                            let ready = all
                                || self.track.is_some()
                                    && self.loading.is_none()
                                    && self.selection.end - self.selection.start >= 0.0499999;
                            let label = if all {
                                format!("Сохранить все ({total})")
                            } else {
                                "Сохранить MP4".into()
                            };
                            let b =
                                Button::new(RichText::new(label).size(14.).color(DARK).strong())
                                    .fill(MINT)
                                    .stroke(Stroke::NONE)
                                    .corner_radius(8)
                                    .min_size(vec2(115., 36.));
                            if ui.add_enabled(ready, b).clicked() {
                                self.save(ctx, all);
                            }
                            if ui
                                .add(button("Настройки видео"))
                                .on_hover_text("Режим экспорта, разрешение, кадры и битрейт")
                                .clicked()
                            {
                                self.video_dialog = true;
                            }
                        }
                    });
                });
            });
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(18, 6)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_enabled_ui(!busy, |ui| {
                            self.queue_panel(ui);
                            if ui.available_width() >= 780. {
                                let queue_height = if self.queue.is_empty() {
                                    0.
                                } else {
                                    30. + 19. * self.queue.len().min(3) as f32
                                };
                                let stage_h = (ctx.content_rect().height() * 0.33 - queue_height)
                                    .clamp(154., 309.);
                                ui.columns(2, |cols| {
                                    self.preview(&mut cols[0], stage_h);
                                    self.look(&mut cols[1], stage_h + 69.);
                                });
                            } else {
                                self.preview(ui, 185.);
                                self.look(ui, 0.);
                            }
                            ui.add_space(3.);
                            self.waveform(ui, ctx);
                            ui.add_space(6.);
                        });
                    });
            });
        if ctx.input(|i| !i.raw.hovered_files.is_empty()) && !busy {
            let r = ctx.content_rect().shrink(4.);
            let paint = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("drop"),
            ));
            paint.rect_stroke(r, 10, Stroke::new(3_f32, MINT), StrokeKind::Inside);
        }
        if self.video_dialog {
            self.show_video_dialog(ctx);
        }
        if let Some(g) = self.gallery.as_mut() {
            match g.show(ctx, self.design.effect) {
                gallery::Action::Open => {}
                gallery::Action::Close => {
                    self.gallery = None;
                    ctx.request_repaint();
                }
                gallery::Action::Choose(effect) => {
                    self.design.effect = effect;
                    self.gallery = None;
                    ctx.request_repaint();
                }
            }
        }
        if self.scene_key.0 != self.design
            || self.scene_key.1 != self.cover_revision
            || self.scene_key.2 != self.video
        {
            ctx.request_repaint();
        }
        if self.loading.is_some() || busy || self.player.position().1 {
            let interval = if busy {
                Duration::from_millis(65)
            } else {
                Duration::from_secs_f64(1. / self.scene.fps().clamp(40, 60) as f64)
            };
            ctx.request_repaint_after(interval);
        }
        if self.measure_startup {
            if ctx.input(|i| {
                i.events
                    .iter()
                    .any(|e| matches!(e, egui::Event::Screenshot { .. }))
            }) {
                println!("ready");
                let _ = std::io::Write::flush(&mut std::io::stdout());
                self.measure_startup = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                ctx.request_repaint();
            }
        }
    }
}
impl eframe::App for Studio {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.draw(ctx);
    }
}
impl Drop for Studio {
    fn drop(&mut self) {
        self.player.pause();
        for (c, _) in &self.workers {
            c.store(true, Ordering::Relaxed);
        }
        for (_, h) in self.workers.drain(..) {
            let _ = h.join();
        }
        self.preferences
            .store_if_changed(&self.design, self.kbps, self.video);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_names_are_cleaned_only_for_hex_ids() {
        assert_eq!(
            title_from_path(Path::new("Сигнал [abcd1234].m4a")),
            "Сигнал"
        );
        assert_eq!(
            title_from_path(Path::new("Сигнал [ремикс].mp3")),
            "Сигнал [ремикс]"
        );
    }

    #[test]
    fn drop_audio_and_cover_then_cancel_during_export() {
        let _guard = media::TEST_MEDIA.lock().unwrap_or_else(|e| e.into_inner());
        let _runtime = media::Runtime;
        let dir = tempfile::tempdir().unwrap();
        let cover = dir.path().join("картинка.png");
        image::RgbImage::from_pixel(91, 63, image::Rgb([50, 80, 110]))
            .save(&cover)
            .unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/tone.m4a")
            .canonicalize()
            .unwrap();
        let ctx = egui::Context::default();
        let mut app = Studio::new(&ctx, Fonts::load().unwrap(), vec![], false);
        let raw = egui::RawInput {
            dropped_files: [source.clone(), cover]
                .into_iter()
                .map(|path| egui::DroppedFile {
                    path: Some(path),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| app.process(ctx));
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while app.loading.is_some() && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(12));
            let _ = ctx.run(Default::default(), |ctx| app.process(ctx));
        }
        let track = app.track.as_ref().unwrap();
        assert_eq!(track.source, source);
        assert_eq!(app.cover.as_ref().unwrap().pixels.width(), 91);
        let gallery = gallery::Gallery::new(
            &ctx,
            &app.design,
            app.cover.as_deref(),
            &app.fonts,
            &app.video,
            Some((track, 0..track.frames(), 0)),
        );
        assert_eq!(gallery.source_label(), "Ваш фрагмент");
        let design = Design {
            artist: "Музыкант".into(),
            title: "Фрагмент".into(),
            ..Default::default()
        };
        let scene = Scene::new(&design, app.cover.as_deref(), &app.fonts, &app.video);
        let progress = AtomicU8::new(0);
        let flag = AtomicBool::new(false);
        let out = dir.path().join("уже есть.mp4");
        std::fs::write(&out, b"previous export").unwrap();
        thread::scope(|scope| {
            let worker = scope.spawn(|| {
                media::export(
                    track,
                    &scene,
                    0..track.frames(),
                    192,
                    media::Destination::File(&out),
                    &flag,
                    &progress,
                )
            });
            while progress.load(Ordering::Acquire) == 0 && !worker.is_finished() {
                thread::yield_now();
            }
            flag.store(true, Ordering::Release);
            assert!(
                worker
                    .join()
                    .unwrap()
                    .unwrap_err()
                    .to_string()
                    .contains("отменён")
            );
        });
        assert_eq!(std::fs::read(&out).unwrap(), b"previous export");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }
}
