use super::*;
const TABS: [(Screen, &str, Icon); 4] = [
    (Screen::Download, "Home", Icon::Home),
    (Screen::Queue, "Queue", Icon::Queue),
    (Screen::Library, "Library", Icon::Grid),
    (Screen::Settings, "Settings", Icon::Settings),
];

impl View {
    pub(super) fn navigation(
        &mut self,
        ui: &Ui,
        frame: &eframe::Frame,
        dock: Rect,
        rail: bool,
        active: usize,
        use_glass: bool,
    ) {
        let c = colors();
        let content = dock.shrink(6.);
        let cell = |i: f32| {
            if rail {
                let h = content.height() / 4.;
                Rect::from_min_size(content.min + vec2(0., i * h), vec2(content.width(), h))
            } else {
                part(content, i * content.width() / 4., content.width() / 4.)
            }
        };
        let selected = self.exit.map_or(self.screen, |(to, ..)| to);
        let index = selected as usize;
        let drag = if !rail {
            gestures::swipe(ui, Id::unique("dock-drag"), dock)
        } else {
            Default::default()
        };
        let target = if drag.offset != 0. {
            (index as f32 + drag.offset / cell(0.).width()).clamp(0., 3.)
        } else {
            index as f32
        };
        if let Some(distance) = drag.end {
            let next = (index as f32 + distance / cell(0.).width())
                .round()
                .clamp(0., 3.) as usize;
            self.change_tab(ui, TABS[next].0);
        }
        let slide = spring(ui, Id::unique("tab-front"), target, 480., 36.).clamp(-0.02, 3.02);
        let tail = spring(ui, Id::unique("tab-tail"), target, 310., 31.).clamp(0., 3.);
        let stretch = (slide - tail).abs().min(0.55);
        let p = ui.painter();
        let gpu = if use_glass && let Some(state) = frame.wgpu_render_state() {
            self.glass
                .get_or_insert_with(|| glass::Glass::new(state))
                .draw(ui, state, dock, (slide + 0.5) * 0.25, stretch)
        } else {
            self.glass = None;
            false
        };
        if !gpu {
            p.rect_filled(dock, 32, c.surface);
        }
        p.rect_stroke(
            dock,
            32,
            Stroke::new(1., c.line.gamma_multiply(if gpu { 0.42 } else { 0.92 })),
            StrokeKind::Inside,
        );
        let rect = cell(slide);
        let trail = cell(tail);
        let axis = if rail { Vec2::Y } else { Vec2::X };
        let center = rect.center().lerp(trail.center(), 0.32);
        let size =
            rect.size() + axis * (stretch * 24.) - (Vec2::splat(1.) - axis) * (stretch * 10.);
        let capsule = Rect::from_center_size(center, size);
        p.rect_filled(
            capsule,
            26,
            c.tint.lerp_to_gamma(c.accent, 0.12 + stretch * 0.10),
        );
        p.rect_stroke(
            capsule,
            26,
            Stroke::new(1., c.accent.gamma_multiply(0.23)),
            StrokeKind::Inside,
        );
        for (i, (target, title, glyph)) in TABS.into_iter().enumerate() {
            let on = selected == target;
            let area = cell(i as f32);
            let res = tap(ui, area, ("nav", i), title, Some(on));
            let t = spring(ui, res.id.with("lift"), f32::from(on), 560., 31.);
            let fg = c.secondary.lerp_to_gamma(c.accent, t.clamp(0., 1.));
            let lift = 3.5 * (t * std::f32::consts::PI).sin() * strength(ui);
            let at = area.center() - vec2(0., 9. + lift);
            let press = transition(
                ui,
                res.id.with("touch"),
                res.is_pointer_button_down_on(),
                0.1,
            );
            icon(p, at, 21. + 1.5 * t - 2. * press, glyph, fg);
            if target == Screen::Queue && active > 0 {
                let badge = at + vec2(14., -5.);
                p.circle_filled(badge, 9., c.accent);
                p.text(
                    badge,
                    Align2::CENTER_CENTER,
                    if active > 99 {
                        "+".into()
                    } else {
                        active.to_string()
                    },
                    bold(11.),
                    c.on_accent,
                );
            }
            p.text(
                area.center() + vec2(0., 13.),
                Align2::CENTER_CENTER,
                title,
                medium(if area.width() < 68. { 11.5 } else { 12.5 }),
                fg,
            );
            if res.clicked() && drag.offset == 0. {
                self.change_tab(ui, target);
            }
        }
    }
}
