use crate::audio::{RATE, Track};
use eframe::egui::{
    self, Align2, Color32 as C, FontId, PointerButton, Rect, Sense, Stroke, Vec2, pos2, vec2,
};
use std::ops::Range;

pub fn clock(seconds: f64, ms: bool) -> String {
    let t = (seconds.max(0.) * 1000.).round() as u64;
    let (m, s) = (t / 60_000, t / 1000 % 60);
    if ms {
        format!("{m}:{s:02}.{:03}", t % 1000)
    } else {
        format!("{m}:{s:02}")
    }
}
#[derive(Clone, Copy)]
enum Drag {
    Seek,
    A,
    B,
    Pan(f64, f32),
}
#[derive(Clone, Default)]
pub struct Timeline {
    view: Range<f64>,
    drag: Option<Drag>,
}
impl Timeline {
    pub fn reset(&mut self, total: f64) {
        self.view = 0.0..total;
        self.drag = None;
    }
    pub fn resume(&mut self, total: f64) {
        self.drag = None;
        self.view.end = self.view.end.min(total);
        if self.view.end <= self.view.start {
            self.reset(total);
        }
    }
    pub fn zoom(&mut self, total: f64, fraction: f64, factor: f64) {
        let span = self.view.end - self.view.start;
        let width = (span / factor).clamp(total.min(0.25), total);
        let start =
            (self.view.start + fraction * (span - width)).clamp(0., (total - width).max(0.));
        self.view = start..(start + width);
    }
    fn pan(&mut self, total: f64, start: f64) {
        let span = self.view.end - self.view.start;
        let a = start.clamp(0., (total - span).max(0.));
        self.view = a..(a + span);
    }
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        track: &Track,
        selection: &mut Range<f64>,
        cursor: f64,
    ) -> Option<f64> {
        let total = track.seconds();
        if self.view.end <= self.view.start {
            self.reset(total);
        }
        let (r, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 88.), Sense::click_and_drag());
        let area = Rect::from_min_max(
            pos2(r.left() + 6., r.top()),
            pos2(r.right() - 6., r.bottom()),
        );
        let frac = |x: f32| ((x - area.left()) / area.width()).clamp(0., 1.) as f64;
        let hovered = response.hovered();
        if hovered {
            let (wheel, shift) = ui.input(|i| (i.raw_scroll_delta, i.modifiers.shift));
            if wheel != Vec2::ZERO {
                let x = ui.input(|i| i.pointer.hover_pos()).unwrap_or(r.center()).x;
                if shift || wheel.x.abs() > wheel.y.abs() {
                    let delta = if wheel.x != 0. { wheel.x } else { wheel.y };
                    self.pan(
                        total,
                        self.view.start - (self.view.end - self.view.start) * (delta as f64) / 390.,
                    );
                } else {
                    self.zoom(
                        total,
                        frac(x),
                        2.0f64.powf((wheel.y as f64 / 105.).clamp(-4., 4.)),
                    );
                }
                ui.input_mut(|i| {
                    i.raw_scroll_delta = Vec2::ZERO;
                    i.smooth_scroll_delta = Vec2::ZERO;
                });
            }
        }
        let span = self.view.end - self.view.start;
        let left = self.view.start;
        let x_at = |t: f64| area.left() + ((t - left) / span) as f32 * area.width();
        let sec = |x: f32| left + frac(x) * span;
        let painter = ui.painter_at(r);
        let mint = C::from_rgb(112, 236, 198);
        let gold = C::from_rgb(248, 180, 118);
        painter.rect_filled(r, 6, C::from_rgb(17, 21, 26));
        let ax = x_at(selection.start);
        let bx = x_at(selection.end);
        let body = Rect::from_min_max(
            pos2(area.left(), r.top() + 23.),
            pos2(area.right(), r.bottom() - 17.),
        );
        if bx >= area.left() && ax <= area.right() {
            painter.rect_filled(
                Rect::from_min_max(
                    pos2(ax.max(area.left()), body.top() - 1.),
                    pos2(bx.min(area.right()), body.bottom() + 2.),
                ),
                0,
                C::from_rgb(23, 47, 45),
            );
        }
        let bars = (area.width() / 2.5).max(1.) as usize;
        for i in 0..bars {
            let u = i as f64 / bars as f64;
            let t = left + u * span;
            let (peak, body_level) = track.levels(
                (t * RATE as f64) as usize,
                ((t + span / bars as f64) * RATE as f64) as usize,
            );
            let x = area.left() + (i as f32 + 0.5) * area.width() / bars as f32;
            let mid = body.center().y;
            let selected = selection.contains(&t);
            let edge = (peak * body.height() * 0.48).max(0.65);
            painter.line_segment(
                [pos2(x, mid - edge), pos2(x, mid + edge)],
                Stroke::new(
                    1.3_f32,
                    if selected {
                        C::from_rgb(50, 102, 90)
                    } else {
                        C::from_rgb(52, 60, 67)
                    },
                ),
            );
            let h = (body_level.min(peak) * (body.height() * 0.48)).max(0.65);
            painter.line_segment(
                [pos2(x, mid - h), pos2(x, mid + h)],
                Stroke::new(
                    1.55_f32,
                    if selected {
                        mint
                    } else {
                        C::from_rgb(83, 98, 110)
                    },
                ),
            );
        }
        let goal = span / (area.width() / 79.).max(1.) as f64;
        let pow = 10f64.powf(goal.log10().floor());
        let unit = [1., 2., 5., 10.]
            .into_iter()
            .find(|f| *f * pow >= goal)
            .unwrap()
            * pow;
        let mut tick = (left / unit).ceil() * unit;
        while tick <= self.view.end + 1e-8 {
            let x = x_at(tick);
            let label = if unit < 1. {
                format!("{tick:.2}")
            } else {
                clock(tick, false)
            };
            let xx = x.clamp(r.left() + 3., (r.right() - 34.).max(r.left() + 3.));
            painter.text(
                pos2(xx, r.bottom() - 1.),
                Align2::LEFT_BOTTOM,
                label,
                FontId::monospace(9.5),
                C::from_gray(151),
            );
            tick += unit;
        }
        let grip = |x: f32, a: bool| {
            let left = if a { x } else { x - 17. };
            let top = r.top() + 2.;
            Rect::from_min_size(pos2(left, top), vec2(17., 17.))
        };
        let draw_handle = |time: f64, a: bool| {
            let x = x_at(time);
            if x < area.left() - 0.05 || x > area.right() + 0.05 {
                return;
            }
            let col = if a { mint } else { gold };
            painter.line_segment(
                [pos2(x, r.top() + 16.), pos2(x, body.bottom() + 2.)],
                Stroke::new(1_f32, col),
            );
            let handle = grip(x, a);
            painter.rect_filled(handle, 3, col);
            painter.text(
                handle.center(),
                Align2::CENTER_CENTER,
                if a { "А" } else { "Б" },
                FontId::proportional(11.),
                C::from_rgb(20, 29, 30),
            );
        };
        draw_handle(selection.start, true);
        draw_handle(selection.end, false);
        let px = x_at(cursor);
        if area.x_range().contains(px) {
            painter.line_segment(
                [pos2(px, r.top() + 20.), pos2(px, body.bottom() + 3.)],
                Stroke::new(1.5_f32, C::WHITE),
            );
            painter.add(egui::Shape::convex_polygon(
                vec![
                    pos2(px - 4., r.top() + 19.),
                    pos2(px + 4., r.top() + 19.),
                    pos2(px, r.top() + 24.),
                ],
                C::WHITE,
                Stroke::NONE,
            ));
        }
        let (point, primary, middle, down, shift) = ui.input(|i| {
            (
                i.pointer.interact_pos(),
                i.pointer.button_pressed(PointerButton::Primary),
                i.pointer.button_pressed(PointerButton::Middle),
                i.pointer.primary_down() || i.pointer.middle_down(),
                i.modifiers.shift,
            )
        });
        let mut seek = None;
        if let Some(pos) = point {
            if (primary || middle)
                && ui.is_enabled()
                && response.contains_pointer()
                && r.contains(pos)
            {
                let near = |time: f64, a: bool| {
                    let x = x_at(time);
                    x >= area.left() - 0.05
                        && x <= area.right() + 0.05
                        && (grip(x, a).expand(3.).contains(pos)
                            || (pos.x - x).abs() <= 5. && pos.y < r.top() + 20.)
                };
                self.drag = Some(if middle || shift {
                    Drag::Pan(self.view.start, pos.x)
                } else if pos.y < r.top() + 20. {
                    match (near(selection.start, true), near(selection.end, false)) {
                        (true, true) => {
                            if (pos.x - ax).abs() < (pos.x - bx).abs() {
                                Drag::A
                            } else {
                                Drag::B
                            }
                        }
                        (true, false) => Drag::A,
                        (false, true) => Drag::B,
                        _ => Drag::Seek,
                    }
                } else {
                    Drag::Seek
                });
            }
            if down {
                match self.drag {
                    Some(Drag::Pan(start, x)) => self.pan(
                        total,
                        start + (x - pos.x) as f64 * span / area.width() as f64,
                    ),
                    Some(Drag::A) => {
                        selection.start = sec(pos.x).clamp(0., (selection.end - 0.05).max(0.))
                    }
                    Some(Drag::B) => {
                        selection.end = sec(pos.x).clamp((selection.start + 0.05).min(total), total)
                    }
                    Some(Drag::Seek) => seek = Some(sec(pos.x)),
                    None => {}
                }
            } else {
                self.drag = None;
            }
        }
        if hovered {
            ui.ctx()
                .set_cursor_icon(if ui.input(|i| i.modifiers.shift) {
                    egui::CursorIcon::Grab
                } else {
                    egui::CursorIcon::Crosshair
                });
        }
        if span < total - 0.0001 {
            let (rail, res) =
                ui.allocate_exact_size(vec2(ui.available_width(), 12.), Sense::click_and_drag());
            let track_rect = rail.shrink2(vec2(1., 3.));
            ui.painter()
                .rect_filled(track_rect, 3, C::from_rgb(22, 28, 34));
            let l = track_rect.left() + track_rect.width() * (self.view.start / total) as f32;
            let width = (track_rect.width() * (span / total) as f32).max(6.);
            ui.painter().rect_filled(
                Rect::from_min_size(
                    pos2(l.min(track_rect.right() - width), track_rect.top()),
                    vec2(width, track_rect.height()),
                ),
                3,
                C::from_rgb(75, 108, 103),
            );
            if (res.clicked() || res.dragged())
                && let Some(p) = res.interact_pointer_pos()
            {
                self.pan(
                    total,
                    ((p.x - track_rect.left()) / track_rect.width()) as f64 * total - span / 2.,
                );
            }
        }
        response.on_hover_text(
            "Колесо меняет масштаб, Shift + колесо прокручивает. Захваты А и Б задают границы.",
        );
        seek
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wheel_keeps_time_under_pointer() {
        let mut v = Timeline::default();
        v.reset(96.);
        v.zoom(96., 0.25, 4.);
        assert_eq!(v.view, 18.0..42.0);
        v.zoom(96., 0.25, 0.01);
        assert_eq!(v.view, 0.0..96.0);
    }
}
