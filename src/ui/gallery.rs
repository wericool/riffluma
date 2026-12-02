use super::{BG, LINE, MINT, PANEL, TEXT, button, dim, strong};
use crate::{
    art::{Cover, Design, EFFECTS, Effect, Fonts, Scene},
    audio::{self, BANDS, RATE, Signal, Track},
};
use eframe::egui::{
    self, Align, Align2, Color32 as C, ColorImage, Context, FontId, Layout, Rect, Sense, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Ui, pos2, vec2,
};
use std::{f32::consts::TAU, ops::Range, sync::Arc, time::Duration};

const FPS: usize = 15;
const STEP: usize = RATE / FPS;
const LOOP_FRAMES: usize = 2 * FPS;
const GAP: f32 = 8.;

struct Samples {
    frames: Vec<Signal>,
    start_frame: usize,
    poster: usize,
    from_track: bool,
}
impl Samples {
    fn from_track(track: &Track, range: &Range<usize>, cursor: usize) -> Option<Self> {
        let end = range.end.min(track.frames());
        let start = range.start;
        if start >= end {
            return None;
        }
        let total = (end - start).div_ceil(STEP);
        let count = total.min(LOOP_FRAMES);
        let max_first = total - count;
        let mut first = if cursor > start && cursor < end {
            (cursor - start) / STEP
        } else {
            3 * FPS
        }
        .min(max_first);
        let energy = |bin: usize| {
            track
                .levels(start + bin * STEP, (start + (bin + count) * STEP).min(end))
                .1
        };
        if energy(first) < 0.012 {
            let bin = (0..total)
                .step_by(FPS)
                .map(|k| k.min(max_first))
                .find(|&k| energy(k) >= 0.012)?;
            first = bin;
        }
        let frames: Vec<_> = (first..first + count)
            .map(|k| audio::analyze(track, start + k * STEP, start, end, true))
            .collect();
        let score = |s: &Signal| s.level + s.bands.iter().sum::<f32>() / (BANDS as f32);
        let poster = (0..count).max_by(|&a, &b| score(&frames[a]).total_cmp(&score(&frames[b])))?;
        if frames[poster].level < 0.035 {
            return None;
        }
        Some(Self {
            frames,
            start_frame: first,
            poster,
            from_track: true,
        })
    }
    fn demo() -> Self {
        fn spectrum(phase: f32, x: f32) -> f32 {
            let beat = (phase * 4.).rem_euclid(1.);
            let bump = |center: f32, width: f32| (-((x - center) / width).powi(2)).exp();
            let bass = (0.45 + 0.54 * (-4. * beat).exp()) * bump(0.13, 0.12);
            let mids = 0.73 * bump(0.45 + 0.13 * (TAU * phase).sin(), 0.095);
            let high = 0.53 * bump(0.78 + 0.07 * (2. * TAU * phase).cos(), 0.072);
            (0.055 + bass + mids + high + 0.075 * (x * 25. + phase * TAU).cos()).clamp(0., 1.)
        }
        let frames = (0..LOOP_FRAMES)
            .map(|n| {
                let phase = n as f32 / LOOP_FRAMES as f32;
                Signal {
                    bands: std::array::from_fn(|i| spectrum(phase, i as f32 / (BANDS - 1) as f32)),
                    level: 0.38 + 0.48 * (-4. * (phase * 4.).fract()).exp(),
                    wave: std::array::from_fn(|i| {
                        let a = TAU * (i as f32 / 95. * 2.2 + phase);
                        (
                            0.72 * a.sin() + 0.16 * (3. * a).sin(),
                            0.65 * (2. * a + 0.62).sin() + 0.18 * (a + 0.91).cos(),
                        )
                    }),
                    history: std::array::from_fn(|col| {
                        std::array::from_fn(|i| {
                            let t = phase - (47 - col) as f32 / LOOP_FRAMES as f32;
                            (255. * spectrum(t, i as f32 / (BANDS - 1) as f32)).round() as u8
                        })
                    }),
                }
            })
            .collect();
        Self {
            frames,
            start_frame: 0,
            poster: 8,
            from_track: false,
        }
    }
    fn time(&self, frame: usize) -> f32 {
        (self.start_frame + frame) as f32 / FPS as f32
    }
}

struct Tile {
    scene: Scene,
    still: Arc<ColorImage>,
    texture: TextureHandle,
}
struct Motion {
    tile: usize,
    started: f64,
    frame: usize,
}
pub(super) enum Action {
    Open,
    Close,
    Choose(Effect),
}
pub(super) struct Gallery {
    tiles: Vec<Tile>,
    samples: Samples,
    motion: Option<Motion>,
    focus_selected: bool,
}
fn picture(scene: &Scene, samples: &Samples, n: usize) -> ColorImage {
    let p = scene.frame(&samples.frames[n], samples.time(n));
    ColorImage::from_rgba_premultiplied([p.width() as usize, p.height() as usize], p.data())
}
fn fit(rect: Rect, size: egui::Vec2) -> Rect {
    let factor = (rect.width() / size.x).min(rect.height() / size.y);
    Rect::from_center_size(rect.center(), size * factor)
}
pub(super) const SELECTOR: &str = "open-visualization-gallery";
pub(super) fn selector(ui: &mut Ui, name: &str, texture: Option<&TextureHandle>) -> egui::Response {
    let (_, r) = ui.allocate_space(vec2(ui.available_width(), 40.));
    let res = ui
        .interact(r, egui::Id::new(SELECTOR), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    res.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            ui.is_enabled(),
            format!("Галерея визуализаций. {name}"),
        )
    });
    let active = res.hovered() || res.has_focus();
    let painter = ui.painter();
    painter.rect_filled(
        r,
        6,
        if active {
            C::from_rgb(44, 55, 59)
        } else {
            C::from_rgb(38, 45, 53)
        },
    );
    painter.rect_stroke(
        r,
        6,
        Stroke::new(1.0_f32, if active { MINT } else { LINE }),
        StrokeKind::Inside,
    );
    let chip = Rect::from_min_size(r.min + vec2(4., 4.), vec2(44., 32.));
    painter.rect_filled(chip, 3, BG);
    if let Some(texture) = texture {
        painter.image(
            texture.id(),
            fit(chip.shrink(1.), texture.size_vec2()),
            Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
            C::WHITE,
        );
    }
    painter.text(
        pos2(chip.right() + 9., r.center().y),
        Align2::LEFT_CENTER,
        name,
        FontId::proportional(14.),
        TEXT,
    );
    painter.text(
        pos2(r.right() - 13., r.center().y),
        Align2::RIGHT_CENTER,
        "Галерея",
        FontId::proportional(12.5),
        MINT,
    );
    res.on_hover_text("Посмотреть все визуализации")
}

impl Gallery {
    pub(super) fn source_label(&self) -> &'static str {
        if self.samples.from_track {
            "Ваш фрагмент"
        } else {
            "Демо-ритм"
        }
    }
    pub(super) fn new(
        ctx: &Context,
        design: &Design,
        cover: Option<&Cover>,
        fonts: &Fonts,
        video: &crate::video::VideoSettings,
        audio: Option<(&Track, Range<usize>, usize)>,
    ) -> Self {
        let samples = audio
            .and_then(|(t, range, cursor)| Samples::from_track(t, &range, cursor))
            .unwrap_or_else(Samples::demo);
        let template = Scene::thumbnail(
            &Design {
                effect: Effect::Eclipse,
                ..design.clone()
            },
            cover,
            fonts,
            video,
        );
        let tiles = EFFECTS
            .iter()
            .map(|&(effect, _, slug)| {
                let mut scene = if effect == Effect::None {
                    Scene::thumbnail(
                        &Design {
                            effect,
                            ..design.clone()
                        },
                        cover,
                        fonts,
                        video,
                    )
                } else {
                    template.clone()
                };
                scene.design.effect = effect;
                let still = Arc::new(picture(&scene, &samples, samples.poster));
                let texture = ctx.load_texture(
                    format!("gallery/{slug}"),
                    still.clone(),
                    TextureOptions::LINEAR,
                );
                Tile {
                    scene,
                    still,
                    texture,
                }
            })
            .collect();
        Self {
            tiles,
            samples,
            motion: None,
            focus_selected: true,
        }
    }
    fn animate(&mut self, ctx: &Context, active: Option<usize>) {
        let current = active.filter(|&i| {
            self.tiles[i].scene.design.effect != Effect::None && self.samples.frames.len() > 1
        });
        let now = ctx.input(|i| i.time);
        if self.motion.as_ref().map(|m| m.tile) != current {
            if let Some(old) = self.motion.take() {
                let tile = &mut self.tiles[old.tile];
                tile.texture.set(tile.still.clone(), TextureOptions::LINEAR);
            }
            self.motion = current.map(|tile| Motion {
                tile,
                started: now,
                frame: self.samples.poster,
            });
        }
        if let Some(m) = &mut self.motion {
            let ticks = ((now - m.started).max(0.) * FPS as f64) as usize;
            let n = (self.samples.poster + ticks) % self.samples.frames.len();
            if n != m.frame {
                let tile = &mut self.tiles[m.tile];
                tile.texture.set(
                    picture(&tile.scene, &self.samples, n),
                    TextureOptions::LINEAR,
                );
                m.frame = n;
            }
            ctx.request_repaint_after(Duration::from_secs_f64(1. / FPS as f64));
        }
    }
    pub(super) fn show(&mut self, ctx: &Context, selected: Effect) -> Action {
        let viewport = ctx.content_rect().size();
        let width = (viewport.x - 58.).clamp(160., 955.);
        let available_h = (viewport.y - 120.).max(82.);
        let modal = egui::Modal::new(egui::Id::new("visualization-gallery"))
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, LINE))
                    .corner_radius(12)
                    .inner_margin(16),
            )
            .backdrop_color(C::from_black_alpha(180))
            .show(ctx, |ui| {
                ui.set_width(width);
                let mut action = Action::Open;
                ui.horizontal(|ui| {
                    ui.label(strong("Визуализации", 22.));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(button("Закрыть")).clicked() {
                            action = Action::Close;
                        }
                    });
                });
                let source = self.source_label();
                ui.label(dim(format!(
                    "{source}   ·   Наведите для анимации, нажмите для выбора"
                )));
                ui.add_space(2.);
                egui::ScrollArea::vertical()
                    .id_salt("gallery-scroll")
                    .max_height(available_h)
                    .min_scrolled_height(available_h)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let inner = ui.available_width();
                        let min_w = if inner < 650. { 105. } else { 125. };
                        let cols = (((inner + GAP) / (min_w + GAP)).floor() as usize).clamp(1, 6);
                        let rows = EFFECTS.len().div_ceil(cols);
                        let w = ((inner - (cols - 1) as f32 * GAP) / cols as f32).floor();
                        let h = ((available_h - (rows - 1) as f32 * GAP) / rows as f32)
                            .floor()
                            .clamp(70., 145.)
                            .min(w + 22.);
                        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
                        let mut responses = Vec::with_capacity(EFFECTS.len());
                        for row in EFFECTS.chunks(cols) {
                            ui.horizontal_top(|ui| {
                                for &(effect, name, slug) in row {
                                    let (_, r) = ui.allocate_space(vec2(w, h));
                                    let res = ui
                                        .interact(
                                            r,
                                            egui::Id::new(("effect-tile", slug)),
                                            Sense::click(),
                                        )
                                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                                    res.widget_info(|| {
                                        egui::WidgetInfo::selected(
                                            egui::WidgetType::RadioButton,
                                            ui.is_enabled(),
                                            effect == selected,
                                            name,
                                        )
                                    });
                                    if self.focus_selected && effect == selected {
                                        res.request_focus();
                                    }
                                    if res.clicked() {
                                        action = Action::Choose(effect);
                                    }
                                    responses.push(res);
                                }
                            });
                        }
                        self.focus_selected = false;
                        let hovered = responses.iter().position(|r| r.hovered());
                        let focus = responses
                            .iter()
                            .position(|r| r.has_focus() && ui.is_rect_visible(r.rect));
                        self.animate(ctx, hovered.or(focus));
                        for (i, res) in responses.iter().enumerate() {
                            if !ui.is_rect_visible(res.rect) {
                                continue;
                            }
                            let (effect, name, _) = EFFECTS[i];
                            self.paint_tile(ui, res, i, name, effect == selected);
                        }
                    });
                action
            });
        if modal.should_close() {
            Action::Close
        } else {
            modal.inner
        }
    }
    fn paint_tile(&self, ui: &Ui, res: &egui::Response, index: usize, name: &str, selected: bool) {
        let r = res.rect;
        let hover = res.hovered() || res.has_focus();
        let edge = if selected {
            MINT
        } else if hover {
            C::from_rgb(142, 168, 173)
        } else {
            LINE
        };
        let paint = ui.painter();
        paint.rect_filled(
            r,
            7,
            if selected {
                C::from_rgb(34, 58, 51)
            } else {
                C::from_rgb(33, 39, 47)
            },
        );
        let tone = if selected { MINT } else { TEXT };
        let label_width = r.width() - 8.;
        let normal = if r.width() < 130. { 12.5 } else { 14. };
        let full = paint.layout_no_wrap(name.to_owned(), FontId::proportional(normal), tone);
        let label = if full.size().x <= label_width {
            full
        } else {
            let size = (normal * label_width / full.size().x - 0.15).max(11.5);
            paint.layout(
                name.to_owned(),
                FontId::proportional(size),
                tone,
                label_width,
            )
        };
        let caption_h = (label.size().y + 4.).max(if r.width() < 128. { 30. } else { 26. });
        let display =
            Rect::from_min_max(r.min + vec2(3., 3.), r.right_bottom() - vec2(3., caption_h));
        paint.rect_filled(display, 4, C::from_rgb(12, 15, 19));
        let tex = &self.tiles[index].texture;
        paint.image(
            tex.id(),
            fit(display, tex.size_vec2()),
            Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
            C::WHITE,
        );
        let center = pos2(r.center().x, (display.bottom() + r.bottom()) * 0.5);
        paint.galley(center - label.size() * 0.5, label, TEXT);
        paint.rect_stroke(
            r,
            7,
            Stroke::new(if selected { 2.0_f32 } else { 1.0_f32 }, edge),
            StrokeKind::Inside,
        );
        if selected {
            let c = display.right_top() + vec2(-10., 10.);
            paint.circle_filled(c, 7.5, MINT);
            let s = Stroke::new(1.5_f32, BG);
            paint.line_segment([c + vec2(-3.7, 0.), c + vec2(-1., 2.8)], s);
            paint.line_segment([c + vec2(-1., 2.8), c + vec2(3.9, -2.7)], s);
        }
    }
}
#[cfg(test)]
mod tests;
