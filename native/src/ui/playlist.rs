use super::*;

impl Rustube {
    pub(super) fn playlist_controls(&mut self, ui: &mut Ui) {
        if self.videos.playlist.is_none() {
            return;
        }
        ui.add_space(10.);
        let mix = self.is_mix();
        let show = transition(
            ui,
            Id::unique("playlist-ready"),
            matches!(self.preview, Preview::Ready(..)),
            0.24,
        );
        match &mut self.preview {
            Preview::Idle => {
                if !self.videos.explicit_playlist {
                    let r = row(ui, 48.);
                    if button(
                        ui,
                        r,
                        if mix {
                            "Choose from Mix"
                        } else {
                            "Choose from playlist"
                        },
                        Some(Icon::List),
                        colors().tint,
                        colors().accent,
                    ) {
                        self.load_playlist(ui.ctx());
                    }
                } else {
                    label(
                        ui,
                        if mix {
                            "Preview the current public Mix."
                        } else {
                            "Preview this playlist to choose videos."
                        },
                        14.,
                        colors().secondary,
                    );
                }
            }
            Preview::Loading(_) => {
                let r = row(ui, 48.);
                text(
                    ui.painter(),
                    part(r, 0., r.width() - 48.),
                    if mix {
                        "Loading Mix…"
                    } else {
                        "Loading playlist…"
                    },
                    medium(15.),
                    colors().accent,
                );
                if symbol(
                    ui,
                    part(r, r.width() - 48., 48.),
                    "Cancel loading",
                    Icon::Close,
                    colors().secondary,
                ) {
                    self.preview = Preview::Idle;
                }
                let bar = row(ui, 4.);
                progress(ui, bar, 0., Id::unique("preview-bar"));
            }
            Preview::Ready(list, selected) => {
                ui.add_space(7. * (1. - show));
                let title = row(ui, 26.);
                text(ui.painter(), title, &list.title, medium(16.), colors().text);
                if list.mix {
                    label(
                        ui,
                        "Mixes change over time and may differ from your YouTube account.",
                        13.,
                        colors().secondary,
                    );
                }
                let controls = row(ui, 48.);
                let count = selected.iter().filter(|v| **v).count();
                text(
                    ui.painter(),
                    part(controls, 0., controls.width() - 100.),
                    &format!("{count} of {} selected", selected.len()),
                    medium(14.),
                    colors().accent,
                );
                let all = count == selected.len();
                if button(
                    ui,
                    part(controls, controls.width() - 96., 96.),
                    if all { "Select none" } else { "Select all" },
                    None,
                    colors().field,
                    colors().text,
                ) {
                    selected.fill(!all);
                }
                if list.incomplete {
                    label(
                        ui,
                        format!(
                            "Partial playlist. Showing the first {} available videos.",
                            list.entries.len()
                        ),
                        13.,
                        colors().error,
                    );
                }
                ui.add_space(6.);
                ScrollArea::vertical()
                    .id_salt(("playlist", &self.videos.playlist))
                    .max_height(if list.mix { 156. } else { 208. })
                    .auto_shrink([false, true])
                    .show_rows(ui, 52., list.entries.len(), |ui, range| {
                        ui.multiply_opacity(0.35 + show * 0.65);
                        for i in range {
                            let entry = &list.entries[i];
                            let r = row(ui, 52.);
                            let res = tap(ui, r, ("entry", i), &entry.title, Some(selected[i]));
                            if res.clicked() {
                                selected[i] = !selected[i];
                            }
                            let p = ui.painter();
                            if res.is_pointer_button_down_on() {
                                p.rect_filled(r, 12, colors().raised);
                            }
                            let check = Rect::from_center_size(
                                r.left_center() + vec2(12., 0.),
                                vec2(20., 20.),
                            );
                            let t = transition(ui, res.id.with("checked"), selected[i], 0.18);
                            let check = check.shrink(2. * (t * std::f32::consts::PI).sin());
                            p.rect_filled(
                                check,
                                6,
                                colors().surface.lerp_to_gamma(colors().accent, t),
                            );
                            p.rect_stroke(
                                check,
                                6,
                                Stroke::new(
                                    1.5,
                                    colors().secondary.lerp_to_gamma(colors().accent, t),
                                ),
                                StrokeKind::Inside,
                            );
                            if t > 0.15 {
                                icon(p, check.center(), 15. * t, Icon::Check, colors().on_accent);
                            }
                            let mut job = egui::text::LayoutJob::simple(
                                format!("{}. {}", i + 1, entry.title),
                                body(14.),
                                colors().text,
                                (r.width() - 42.).max(1.),
                            );
                            job.wrap.max_rows = 2;
                            let title = p.layout_job(job);
                            p.galley(
                                r.left_center() + vec2(34., -title.size().y * 0.5),
                                title,
                                colors().text,
                            );
                            p.hline(r.x_range(), r.bottom(), Stroke::new(1., colors().line));
                        }
                    });
                if !self.videos.explicit_playlist {
                    let r = row(ui, 48.);
                    if button(
                        ui,
                        r,
                        "Use video only",
                        None,
                        colors().field,
                        colors().secondary,
                    ) {
                        self.preview = Preview::Idle;
                    }
                }
            }
        }
    }
}
