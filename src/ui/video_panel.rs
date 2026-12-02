use super::*;
use crate::video::{Aspect, EDGES, FRAME_RATES};

impl Studio {
    fn manual_video_controls(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("video-options")
            .spacing(vec2(18., 9.))
            .show(ui, |ui| {
                ui.label("Формат кадра");
                egui::ComboBox::from_id_salt("video-aspect")
                    .width(176.)
                    .selected_text(self.video.aspect.name())
                    .show_ui(ui, |ui| {
                        for aspect in Aspect::ALL {
                            ui.selectable_value(&mut self.video.aspect, aspect, aspect.name());
                        }
                    });
                ui.end_row();

                ui.label("Разрешение");
                let size_label = |edge| {
                    let settings = VideoSettings { edge, ..self.video };
                    let (w, h) = settings.format(&self.design, self.cover.as_deref()).size;
                    format!("{w} × {h}")
                };
                let sizes = EDGES.map(|edge| (edge, size_label(edge)));
                egui::ComboBox::from_id_salt("video-size")
                    .width(176.)
                    .selected_text(size_label(self.video.edge))
                    .show_ui(ui, |ui| {
                        for (edge, label) in sizes {
                            ui.selectable_value(&mut self.video.edge, edge, label);
                        }
                    });
                ui.end_row();

                ui.label("Кадры в секунду");
                egui::ComboBox::from_id_salt("video-fps")
                    .width(92.)
                    .selected_text(self.video.fps.to_string())
                    .show_ui(ui, |ui| {
                        for fps in FRAME_RATES {
                            ui.selectable_value(&mut self.video.fps, fps, fps.to_string());
                        }
                    });
                ui.end_row();

                ui.label("Битрейт видео");
                ui.horizontal(|ui| {
                    let input = egui::DragValue::new(&mut self.video.bitrate)
                        .range(64..=30_000)
                        .speed(25);
                    ui.add(input).on_hover_text(
                        "Целевой битрейт H.264. Простые кадры могут занимать меньше.",
                    );
                    ui.label(dim("кбит/с"));
                });
                ui.end_row();
            });
    }
    pub(super) fn show_video_dialog(&mut self, ctx: &egui::Context) {
        let response = egui::Modal::new(egui::Id::new("video-settings"))
            .frame(card())
            .show(ctx, |ui| {
                ui.set_width((ctx.content_rect().width() - 70.).clamp(290., 410.));
                ui.label(strong("Настройки видео", 21.));
                if self.queue.len() > 1 {
                    ui.label(dim("Применяются ко всем трекам очереди."));
                }
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.video.manual, false, "По умолчанию");
                    ui.selectable_value(&mut self.video.manual, true, "Вручную");
                });
                ui.separator();
                if self.video.manual {
                    self.manual_video_controls(ui);
                } else {
                    ui.label("До 360 пикселей по длинной стороне. Визуализация — 15 кадров/с, статичная картинка — 1 кадр/с.");
                    ui.label(dim("Битрейт видео подбирается автоматически. Пропорции задаёт обложка."));
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("Звук AAC");
                    for kbps in [128, 192, 256] {
                        ui.selectable_value(&mut self.kbps, kbps, kbps.to_string());
                    }
                    ui.label(dim("кбит/с"));
                });
                ui.separator();
                let format = self.video.format(&self.design, self.cover.as_deref());
                ui.horizontal(|ui| {
                    let (w, h) = format.size;
                    ui.label(dim(format!("MP4 · {w} × {h} · {} кадр/с", format.fps)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(button("Готово")).clicked() {
                            ui.close();
                        }
                    });
                });
            });
        if response.should_close() {
            self.video_dialog = false;
        }
    }
}
