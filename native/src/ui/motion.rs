//! Time-based primitives shared by navigation, previews and interactive controls.
use super::*;
use crate::settings::Intensity;
use std::collections::HashMap;

pub(super) use super::physics::*;
pub fn intensity(setting: Intensity) -> f32 {
    match setting {
        Intensity::Subtle => 0.55,
        Intensity::Standard => 1.,
        Intensity::Expressive => 1.28,
    }
}
pub fn strength(ui: &Ui) -> f32 {
    ui.style().animation_time / 0.16
}
pub fn transition(ui: &Ui, id: Id, on: bool, seconds: f32) -> f32 {
    smooth(tween(ui, id, f32::from(on), seconds).clamp(0., 1.))
}
// Keep animation state with the egui context. File and job IDs can change
// indefinitely. Prune off-screen entries in batches instead of every frame.
fn animate<T: Clone + Send + Sync + 'static>(
    ui: &Ui,
    id: Id,
    target: f32,
    initial: fn(f32, f64) -> T,
    advance: impl FnOnce(&mut T, f64) -> (f32, bool),
) -> f32 {
    let now = ui.input(|i| i.time);
    let (x, active) = ui.data_mut(|data| {
        let states =
            data.get_temp_mut_or_default::<HashMap<Id, (f64, T)>>(Id::unique("motion-cache"));
        if states.len() >= 512 && !states.contains_key(&id) {
            states.retain(|_, (last, _)| now - *last < 1.);
            if states.len() >= 512 {
                return (target, false);
            }
        }
        let (seen, state) = states
            .entry(id)
            .or_insert_with(|| (now, initial(target, now)));
        *seen = now;
        advance(state, now)
    });
    if active {
        ui.ctx().request_repaint();
    }
    x
}

pub fn tween(ui: &Ui, id: Id, target: f32, seconds: f32) -> f32 {
    let duration = seconds * strength(ui).min(1.1);
    animate(ui, id, target, Tween::new, |state, now| {
        let value = state.sample(target, now, duration);
        (value, value != target)
    })
}
pub fn spring(ui: &Ui, id: Id, target: f32, k: f32, damping: f32) -> f32 {
    let power = strength(ui);
    animate(ui, id, target, Spring::new, |state, now| {
        let active = state.update(target, now, k, damping + (1. - power) * 12., power > 0.);
        (state.x, active)
    })
}
pub fn container(from: Rect, to: Rect, t: f32) -> Rect {
    Rect::from_center_size(
        from.center().lerp(to.center(), t),
        lerp(from.size()..=to.size(), t),
    )
}
pub fn stagger(ui: &Ui, start: Option<Instant>, index: usize) -> f32 {
    let Some(start) = start else { return 1. };
    if strength(ui) == 0. {
        return 1.;
    }
    let t = ((start.elapsed().as_secs_f32() - index.min(5) as f32 * 0.026) / 0.26).clamp(0., 1.);
    if t < 1. {
        ui.ctx().request_repaint();
    }
    material(t)
}
pub fn shimmer(ui: &Ui, r: Rect) {
    if !ui.is_rect_visible(r) {
        return;
    }
    let p = ui.painter();
    let c = colors();
    p.rect_filled(r, 10, c.raised);
    if strength(ui) == 0. {
        return;
    }
    let phase = ui.input(|i| (i.time / 1.24).fract() as f32);
    let x = r.left() + lerp(-48. ..=r.width() + 48., phase);
    let clip = p.with_clip_rect(r.shrink(3.).intersect(p.clip_rect()));
    let highlight = c.secondary.gamma_multiply(0.16);
    for side in [false, true] {
        let area = Rect::from_min_size(
            pos2(if side { x } else { x - 44. }, r.top()),
            vec2(44., r.height()),
        );
        let clear = Color32::TRANSPARENT;
        fade(
            &clip,
            area,
            if side { highlight } else { clear },
            if side { clear } else { highlight },
            false,
        );
    }
    ui.ctx().request_repaint();
}
pub fn ripple(ui: &Ui, res: &Response, rect: Rect, fg: Color32) {
    if strength(ui) == 0. {
        return;
    }
    let now = ui.input(|i| i.time);
    let id = res.id.with("ripple");
    if res.is_pointer_button_down_on() && ui.input(|i| i.pointer.any_pressed()) {
        let origin = res.interact_pointer_pos().unwrap_or(rect.center());
        ui.data_mut(|d| d.insert_temp(id, (now, origin)));
    }
    if let Some((at, origin)) = ui.data(|d| d.get_temp::<(f64, Pos2)>(id)) {
        let t = ((now - at) / 0.28) as f32;
        if t < 1. {
            let center = rect.shrink(rect.height() * 0.35).clamp(origin);
            let radius = (rect.height() * 0.35).min(22.) * ease_out(t);
            ui.painter()
                .circle_filled(center, radius, fg.gamma_multiply(0.14 * (1. - t)));
            ui.ctx().request_repaint();
        }
    }
}

pub(super) struct Scene {
    pub offset: Vec2,
    pub scale: f32,
    pub opacity: f32,
}

impl View {
    // Redirect a pending tab change in place. Inbound intents bypass the exit
    // phase so a notification or share always opens its destination immediately.
    pub(super) fn change_tab(&mut self, ui: &Ui, to: Screen) {
        if to == self.screen || strength(ui) == 0. {
            self.navigate(to);
        } else if let Some((destination, ..)) = &mut self.exit {
            *destination = to;
        } else {
            let alpha = self
                .entered
                .map_or(1., |at| material(at.elapsed().as_secs_f32() / 0.23));
            self.exit = Some((to, Instant::now(), alpha));
        }
        ui.ctx().request_repaint();
    }

    pub(super) fn scene(&mut self, ui: &Ui, rail: bool) -> Scene {
        let power = strength(ui);
        let axis = if rail { Vec2::Y } else { Vec2::X };
        if let Some((to, start, alpha)) = self.exit {
            let t = start.elapsed().as_secs_f32() / 0.075;
            if power > 0. && t < 1. {
                ui.ctx().request_repaint();
                let direction = (to as i32 - self.screen as i32).signum() as f32;
                return Scene {
                    opacity: alpha * (1. - smooth(t)),
                    offset: axis * (-direction * power * 10. * t),
                    scale: 1. - 0.01 * t * power,
                };
            }
            self.navigate(to);
        }
        let t = self
            .entered
            .map_or(1., |at| at.elapsed().as_secs_f32() / 0.23);
        let enter = if power == 0. { 1. } else { material(t) };
        if enter < 1. {
            ui.ctx().request_repaint();
        }
        // Keep the origin for the final staggered items after the page settles.
        if t >= 1.8 || power == 0. {
            self.entered = None;
        }
        let delta = (1. - enter) * power;
        Scene {
            opacity: enter,
            offset: axis * (self.direction * 24. * delta),
            scale: 1.
                - delta
                    * if self.screen == Screen::Library {
                        0.042
                    } else {
                        0.014
                    },
        }
    }
}
