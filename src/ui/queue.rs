use super::*;
use crate::video::VideoSettings;

pub(super) struct Entry {
    path: PathBuf,
    artist: String,
    title: String,
    trim: Option<Range<f64>>,
    cursor: usize,
    timeline: Timeline,
    result: Option<Result<PathBuf, String>>,
}
struct RenderItem {
    index: usize,
    path: PathBuf,
    track: Option<Arc<Track>>,
    range: Option<Range<f64>>,
    design: Design,
    output: PathBuf,
}
struct Batch {
    items: Vec<RenderItem>,
    unique_names: bool,
    fonts: Fonts,
    cover: Option<Arc<Cover>>,
    video: VideoSettings,
    audio_kbps: u16,
}
impl Batch {
    fn run(
        self,
        ctx: &egui::Context,
        tx: &mpsc::Sender<Event>,
        cancel: &AtomicBool,
        percent: &AtomicU8,
    ) {
        for item in self.items {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            percent.store(0, Ordering::Relaxed);
            let _ = tx.send(Event::Started(item.index));
            ctx.request_repaint();
            let result = (|| {
                let track = match item.track {
                    Some(track) => track,
                    None => Arc::new(Track::load(&item.path, cancel)?),
                };
                let range = item
                    .range
                    .map(|r| sample(r.start)..sample(r.end))
                    .unwrap_or(0..track.frames());
                let scene = Scene::new(
                    &item.design,
                    self.cover.as_deref(),
                    &self.fonts,
                    &self.video,
                );
                let dest = if self.unique_names {
                    media::Destination::Unique(&item.output)
                } else {
                    media::Destination::File(&item.output)
                };
                media::export(
                    &track,
                    &scene,
                    range,
                    self.audio_kbps,
                    dest,
                    cancel,
                    percent,
                )
            })();
            if !cancel.load(Ordering::Relaxed) || result.is_ok() {
                let _ = tx.send(Event::Rendered(
                    item.index,
                    result.map_err(|e| format!("{e:#}")),
                ));
            }
            ctx.request_repaint();
        }
        let _ = tx.send(Event::Finished(cancel.load(Ordering::Relaxed)));
        ctx.request_repaint();
    }
}

impl Studio {
    pub(super) fn add_tracks(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let first = self.queue.len();
        for path in paths {
            let title = if self.queue.is_empty() && !self.design.title.trim().is_empty() {
                self.design.title.clone()
            } else {
                title_from_path(&path)
            };
            self.queue.push(Entry {
                path,
                title,
                artist: self.design.artist.clone(),
                trim: None,
                cursor: 0,
                timeline: Timeline::default(),
                result: None,
            });
        }
        self.scroll_to_active = true;
        self.activate(ctx, first);
    }
    fn stash_active(&mut self) {
        if let Some(i) = self.active {
            let entry = &mut self.queue[i];
            entry.artist.clone_from(&self.design.artist);
            entry.title.clone_from(&self.design.title);
            if self.track.is_some() {
                entry.trim = Some(self.selection.clone());
                entry.cursor = self.player.position().0;
                entry.timeline.clone_from(&self.timeline);
            }
        }
    }
    fn clear_audio(&mut self) {
        if let Some(old) = self.loading.take() {
            old.store(true, Ordering::Relaxed);
        }
        self.load_id += 1;
        self.player.clear();
        self.track = None;
        self.frame_index = None;
        self.selection = 0.0..0.0;
        self.timeline = Timeline::default();
    }
    fn activate(&mut self, ctx: &egui::Context, index: usize) {
        self.stash_active();
        self.clear_audio();
        self.active = Some(index);
        let entry = &self.queue[index];
        self.design.title.clone_from(&entry.title);
        self.design.artist.clone_from(&entry.artist);
        self.load_audio(ctx, entry.path.clone());
    }
    fn remove_current(&mut self, ctx: &egui::Context) {
        let Some(i) = self.active.take() else {
            return;
        };
        self.clear_audio();
        self.queue.remove(i);
        self.design.title.clear();
        self.note("", false);
        if !self.queue.is_empty() {
            self.activate(ctx, i.min(self.queue.len() - 1));
        }
    }
    pub(super) fn accept_track(&mut self, ctx: &egui::Context, result: Result<Arc<Track>, String>) {
        self.loading = None;
        let Some(i) = self.active else { return };
        let entry = &mut self.queue[i];
        match result {
            Ok(t) => {
                let duration = t.seconds();
                self.selection = entry
                    .trim
                    .clone()
                    .filter(|r| r.start < duration && r.end <= duration)
                    .unwrap_or(0.0..duration);
                self.timeline.clone_from(&entry.timeline);
                self.timeline.resume(duration);
                self.player.set_track(t.clone());
                self.player.seek(entry.cursor.min(t.frames()));
                self.track = Some(t);
                self.frame_index = None;
                self.note("", false);
                if self.gallery.is_some() {
                    self.open_gallery(ctx);
                }
            }
            Err(e) => {
                entry.result = Some(Err(e.clone()));
                self.note(e, true);
            }
        }
    }
    pub(super) fn save(&mut self, ctx: &egui::Context, all: bool) {
        let Some(i) = self.active else {
            return;
        };
        let path = &self.queue[i].path;
        let mut dialog = rfd::FileDialog::new();
        if let Some(d) = path.parent() {
            dialog = dialog.set_directory(d);
        }
        if all {
            if let Some(dir) = dialog
                .set_title("Выберите папку для готовых видео")
                .pick_folder()
            {
                self.start_export(ctx, dir, true);
            }
            return;
        }
        let suggested =
            media::suggested_output(path.with_file_name(output_name(&self.design, path)));
        if let Some(mut out) = dialog
            .set_title("Сохранить видео")
            .add_filter("Видео MP4", &["mp4"])
            .set_file_name(suggested.file_name().unwrap_or_default().to_string_lossy())
            .save_file()
        {
            if out.extension().is_none() {
                out.set_extension("mp4");
            }
            self.start_export(ctx, out, false);
        }
    }
    fn start_export(&mut self, ctx: &egui::Context, destination: PathBuf, all: bool) {
        let Some(active) = self.active else { return };
        if self.export.is_some() {
            return;
        }
        if !all
            && let Ok(target) = destination.canonicalize()
            && self
                .queue
                .iter()
                .any(|e| e.path.canonicalize().is_ok_and(|p| p == target))
        {
            self.note("Это исходный файл из очереди. Выберите другое имя.", true);
            return;
        }
        self.player.pause();
        self.stash_active();
        let mut items = Vec::new();
        for (index, entry) in self.queue.iter_mut().enumerate() {
            if !all && index != active {
                continue;
            }
            entry.result = None;
            let design = Design {
                title: entry.title.clone(),
                artist: entry.artist.clone(),
                ..self.design.clone()
            };
            let output = if all {
                destination.join(output_name(&design, &entry.path))
            } else {
                destination.clone()
            };
            items.push(RenderItem {
                index,
                path: entry.path.clone(),
                track: if active == index {
                    self.track.clone()
                } else {
                    None
                },
                range: entry.trim.clone(),
                design,
                output,
            });
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let percent = Arc::new(AtomicU8::new(0));
        self.export = Some(Job {
            cancel: cancel.clone(),
            percent: percent.clone(),
            total: items.len(),
            ordinal: 0,
            current: String::new(),
            saved: 0,
            errors: 0,
            last_error: String::new(),
        });
        self.last_path = None;
        self.note("", false);
        let batch = Batch {
            items,
            unique_names: all,
            fonts: self.fonts.clone(),
            cover: self.cover.clone(),
            video: self.video,
            audio_kbps: self.kbps,
        };
        let flag = cancel.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.workers.push((
            cancel,
            thread::spawn(move || batch.run(&ctx, &tx, &flag, &percent)),
        ));
    }
    pub(super) fn export_started(&mut self, i: usize) {
        if let Some(j) = &mut self.export {
            j.ordinal += 1;
            j.current = self.queue[i].title.clone();
            if j.current.is_empty() {
                j.current = title_from_path(&self.queue[i].path);
            }
        }
    }
    pub(super) fn export_result(&mut self, i: usize, result: Result<PathBuf, String>) {
        let Some(j) = &mut self.export else {
            return;
        };
        match &result {
            Ok(p) => {
                self.last_path = Some(p.clone());
                j.saved += 1;
            }
            Err(e) => {
                j.errors += 1;
                j.last_error = e.clone();
            }
        }
        self.queue[i].result = Some(result);
    }
    pub(super) fn export_finished(&mut self, cancelled: bool) {
        let Some(j) = self.export.take() else {
            return;
        };
        let message = if cancelled {
            format!("Экспорт отменён. Сохранено {} из {}", j.saved, j.total)
        } else if j.errors > 0 {
            if j.total == 1 {
                j.last_error
            } else {
                format!("Сохранено {} из {}. Ошибок: {}", j.saved, j.total, j.errors)
            }
        } else if j.total == 1 {
            "MP4 сохранён".into()
        } else {
            format!("Готово. Сохранено видео: {}", j.saved)
        };
        self.note(message, j.errors > 0);
    }
    pub(super) fn queue_panel(&mut self, ui: &mut egui::Ui) {
        if self.queue.is_empty() {
            return;
        }
        let mut select = None;
        let mut remove = false;
        let mut export_current = false;
        Frame::new()
            .fill(PANEL)
            .stroke(Stroke::new(1_f32, LINE))
            .corner_radius(10)
            .inner_margin(Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(strong(format!("Треки · {}", self.queue.len()), 15.));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        remove = ui
                            .small_button("Убрать")
                            .on_hover_text("Убрать выбранный трек из очереди")
                            .clicked();
                        if self.queue.len() > 1 {
                            export_current = ui
                                .add_enabled(
                                    self.track.is_some(),
                                    Button::new("Сохранить выбранный…").small(),
                                )
                                .clicked();
                        }
                    });
                });
                egui::ScrollArea::vertical()
                    .id_salt("track-list")
                    .max_height(88.)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.;
                        for (i, e) in self.queue.iter().enumerate() {
                            let active = self.active == Some(i);
                            let (artist, title) = if active {
                                (&self.design.artist, &self.design.title)
                            } else {
                                (&e.artist, &e.title)
                            };
                            let filename = e.path.file_name().unwrap_or_default().to_string_lossy();
                            let title = if title.trim().is_empty() {
                                filename.as_ref()
                            } else {
                                title.trim()
                            };
                            let label = if artist.trim().is_empty() {
                                title.to_owned()
                            } else {
                                format!("{} — {title}", artist.trim())
                            };
                            let (status, color) = match &e.result {
                                Some(Ok(_)) => ("Сохранено", MINT),
                                Some(Err(_)) => ("Ошибка", C::from_rgb(255, 154, 144)),
                                _ => ("", DIM),
                            };
                            let r = ui.add_sized(
                                [ui.available_width(), 22.],
                                Button::selectable(active, format!("{}    {label}", i + 1))
                                    .small()
                                    .right_text(RichText::new(status).size(12.).color(color))
                                    .truncate(),
                            );
                            if r.clicked() {
                                select = Some(i);
                            }
                            if self.scroll_to_active && active {
                                r.scroll_to_me(Some(Align::Center));
                            }
                            let hint = match &e.result {
                                Some(Err(msg)) => format!("{}\n{msg}", e.path.display()),
                                Some(Ok(path)) => format!("Сохранено в {}", path.display()),
                                None => e.path.to_string_lossy().into_owned(),
                            };
                            r.on_hover_text(hint);
                        }
                    });
            });
        self.scroll_to_active = false;
        let ctx = ui.ctx();
        if remove {
            self.remove_current(ctx);
        } else if export_current {
            self.save(ctx, false);
        } else if let Some(i) = select
            && (self.active != Some(i) || self.track.is_none() && self.loading.is_none())
        {
            self.activate(ctx, i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(ctx: &egui::Context, app: &mut Studio) {
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while app.loading.is_some() || app.export.is_some() {
            assert!(
                std::time::Instant::now() < deadline,
                "Истекло время ожидания"
            );
            thread::sleep(Duration::from_millis(8));
            let _ = ctx.run(Default::default(), |ctx| app.process(ctx));
        }
    }

    #[test]
    fn dropped_queue_keeps_edits_exports_each_trim_and_survives_bad_input() {
        let _guard = media::TEST_MEDIA.lock().unwrap_or_else(|e| e.into_inner());
        let _runtime = media::Runtime;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tone.m4a");
        let first = dir.join("Один.m4a");
        let broken = dir.join("Битый.wav");
        let last = dir.join("Три.m4a");
        std::fs::copy(&src, &first).unwrap();
        std::fs::write(&broken, b"invalid audio").unwrap();
        std::fs::copy(&src, &last).unwrap();
        let ctx = egui::Context::default();
        let mut app = Studio::new(&ctx, Fonts::load().unwrap(), vec![], false);
        let raw = egui::RawInput {
            dropped_files: [first.clone(), broken, last.clone()]
                .into_iter()
                .map(|path| egui::DroppedFile {
                    path: Some(path),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| app.draw(ctx));
        wait(&ctx, &mut app);
        assert_eq!(app.queue.len(), 3);
        assert_eq!(app.design.title, "Один");
        app.design.artist = "Тест A".into();
        app.design.title = "Ветер".into();
        app.selection = 0.1..0.81;
        app.player.seek(sample(0.52));
        // Switch again before decoding completes. The first request may finish out of order.
        app.activate(&ctx, 1);
        app.activate(&ctx, 2);
        app.design.artist = "Тест Б".into();
        app.design.title = "Волна".into();
        wait(&ctx, &mut app);
        assert_eq!(app.design.title, "Волна");
        app.selection = 0.42..1.07;
        app.activate(&ctx, 0);
        wait(&ctx, &mut app);
        assert_eq!(
            (&app.design.artist[..], &app.design.title[..]),
            ("Тест A", "Ветер")
        );
        assert_eq!(app.selection, 0.1..0.81);
        assert_eq!(app.player.position().0, sample(0.52));
        // The same rendering route as the GUI, including fonts, queue names and output publication.
        app.design.font = CaptionFont::Georgia;
        app.design.effect = Effect::Vinyl;
        app.video = VideoSettings {
            manual: true,
            edge: 360,
            aspect: crate::video::Aspect::Portrait,
            fps: 1,
            bitrate: 800,
        };
        let exists = dir.join("Тест A — Ветер.mp4");
        std::fs::write(&exists, b"previous").unwrap();
        assert_eq!(
            media::suggested_output(exists.clone()),
            dir.join("Тест A — Ветер (2).mp4")
        );
        app.start_export(&ctx, dir.to_owned(), true);
        wait(&ctx, &mut app);
        assert!(app.message.contains("2 из 3") && app.error);
        assert_eq!(std::fs::read(&exists).unwrap(), b"previous");
        assert!(app.queue[1].result.as_ref().unwrap().is_err());
        for (i, path, title, artist, trim, saved) in [
            (
                0,
                first,
                "Ветер",
                "Тест A",
                0.1..0.81,
                "Тест A — Ветер (2).mp4",
            ),
            (2, last, "Волна", "Тест Б", 0.42..1.07, "Тест Б — Волна.mp4"),
        ] {
            assert_eq!(
                app.queue[i].result.as_ref().unwrap().as_ref().unwrap(),
                &dir.join(saved)
            );
            let flags = AtomicBool::new(false);
            let track = Track::load(&path, &flags).unwrap();
            let design = Design {
                title: title.into(),
                artist: artist.into(),
                ..app.design.clone()
            };
            let scene = Scene::new(&design, None, &app.fonts, &app.video);
            let expected = dir.join("эталон.mp4");
            media::export(
                &track,
                &scene,
                sample(trim.start)..sample(trim.end),
                app.kbps,
                media::Destination::File(&expected),
                &flags,
                &AtomicU8::new(0),
            )
            .unwrap();
            assert!(
                std::fs::read(dir.join(saved)).unwrap() == std::fs::read(expected).unwrap(),
                "Кадры, титры и звук должны совпадать с отдельным экспортом {title}"
            );
        }
        app.activate(&ctx, 1);
        app.remove_current(&ctx);
        wait(&ctx, &mut app);
        assert_eq!(app.queue.len(), 2);
        assert_eq!(app.design.title, "Волна");

        // Cancel after the first file has been published, while the second is still rendering.
        let partial = dir.join("часть");
        std::fs::create_dir(&partial).unwrap();
        app.selection = 0.0..app.track.as_ref().unwrap().seconds();
        app.video.fps = 60;
        app.video.edge = 1280;
        app.start_export(&ctx, partial.clone(), true);
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while app.queue[0].result.is_none() {
            assert!(std::time::Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
            let _ = ctx.run(Default::default(), |ctx| app.process(ctx));
        }
        app.export
            .as_ref()
            .unwrap()
            .cancel
            .store(true, Ordering::Relaxed);
        wait(&ctx, &mut app);
        assert!(app.message.contains("отменён") && app.message.contains("1 из 2"));
        assert!(partial.join("Тест A — Ветер.mp4").is_file());
        assert_eq!(std::fs::read_dir(partial).unwrap().count(), 1);
    }
}
