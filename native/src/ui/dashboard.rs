use super::*;

impl Rustube {
    pub(super) fn dashboard(&mut self, ui: &mut Ui) {
        let c = colors();
        ui.add_space(12.);
        let r = row(ui, 92.);
        let w = (r.width() - 12.) * 0.5;
        for (i, filter) in [Filter::Video, Filter::Audio].into_iter().enumerate() {
            let n = self
                .history
                .iter()
                .filter(|f| Filter::of(f) == filter)
                .count();
            let (glyph, accent, tone) = filter.style();
            let label = if i == 0 { "Videos" } else { "Audio" };
            let t = stagger(ui, self.view.entered, i + 1);
            let tile = part(r, i as f32 * (w + 12.), w).translate(vec2(0., 8. * (1. - t)));
            let res = tap(ui, tile, ("quick", i), label, None);
            let down = transition(
                ui,
                res.id.with("down"),
                res.is_pointer_button_down_on(),
                0.1,
            );
            let p = ui.painter();
            p.rect_filled(
                tile.shrink(down * 1.5),
                20,
                c.surface.lerp_to_gamma(tone, 0.32 + down * 0.42),
            );
            let at = tile.left_top() + vec2(27., 26.);
            p.circle_filled(at, 17., tone);
            icon(p, at, 19., glyph, accent);
            icon(
                p,
                tile.right_top() + vec2(-21., 26.),
                16.,
                Icon::Next,
                c.secondary,
            );
            let count = tween(ui, res.id.with("count"), n as f32, 0.24).round() as usize;
            p.text(
                tile.left_bottom() + vec2(14., -24.),
                Align2::LEFT_CENTER,
                label,
                medium(16.),
                c.text,
            );
            p.text(
                tile.right_bottom() - vec2(14., 24.),
                Align2::RIGHT_CENTER,
                count.to_string(),
                medium(15.),
                accent,
            );
            if res.clicked() {
                self.view.files.select(filter);
                self.view.navigate(Screen::Library);
            }
        }
        if let Some((free, total)) = self.view.device.state.free {
            ui.add_space(14.);
            let r = row(ui, 24.);
            text(ui.painter(), r, "Device storage", medium(13.), c.secondary);
            ui.painter().text(
                r.right_center(),
                Align2::RIGHT_CENTER,
                format!("{:.1} GB free", free as f64 / 1e9),
                medium(13.),
                c.text,
            );
            let bar = row(ui, 5.);
            let p = ui.painter();
            let used = 1. - (free as f64 / total as f64) as f32;
            p.rect_filled(bar, 3, c.raised);
            p.rect_filled(
                part(bar, 0., bar.width() * used.clamp(0., 1.)),
                3,
                if used > 0.95 { c.error } else { c.accent },
            );
        }
    }

    pub(super) fn welcome(&mut self, ui: &mut Ui) {
        let c = colors();
        let focus = ui.memory(|m| m.has_focus(Id::unique("link-input")));
        let amount = transition(ui, Id::unique("input-expand"), focus, 0.32);
        let h = if ui.ctx().content_rect().height() < 470. {
            52.
        } else {
            102. - 38. * amount
        };
        let hero = row(ui, h);
        let compact = hero.width() < 280.;
        let left = part(hero, 0., hero.width() * 0.64);
        text(
            ui.painter(),
            left.translate(vec2(0., -12.)),
            "New download",
            bold(if compact { 18. } else { 22. }),
            c.text,
        );
        text(
            ui.painter(),
            left.translate(vec2(0., 14.)),
            if compact {
                "YouTube links"
            } else {
                "Videos, Shorts & playlists"
            },
            body(13.),
            c.secondary,
        );
        let origin = hero.right_center() - vec2(hero.width() * 0.155, 0.);
        let reveal = self
            .view
            .entered
            .map_or(1., |_| stagger(ui, self.view.entered, 1));
        art::stack(
            ui.painter(),
            origin,
            (hero.width() / 302.).min(1.08) * (h / 96.).min(1.),
            reveal,
        );
        ui.add_space(4.);
        self.link_field(ui);
        ui.add_space(12.);
        let action = row(ui, 54.);
        let name = if self.view.device.state.clipboard {
            "Paste link"
        } else {
            "Paste from clipboard"
        };
        if button(ui, action, name, Some(Icon::Copy), c.accent, c.on_accent) {
            self.import_links(&self.android.paste().unwrap_or_default());
        }
    }
}
