use super::*;

impl Rustube {
    pub(super) fn playlist_controls(&mut self, ui: &mut Ui) {
        if self.videos.playlist.is_none() {
            return;
        }
        ui.add_space(10.);
        match &mut self.preview {
            Preview::Idle => {
                if !self.videos.explicit_playlist {
                    let r = row(ui, 48.);
                    if button(
                        ui,
                        r,
                        "Choose from playlist",
                        Some(Icon::List),
                        SELECTED,
                        MINT,
                    ) {
                        self.load_playlist(ui.ctx());
                    }
                } else {
                    label(ui, "Preview this playlist to choose videos.", 14., MUTED);
                }
            }
            Preview::Loading(_) => {
                let r = row(ui, 48.);
                text(
                    ui.painter(),
                    part(r, 0., r.width() - 48.),
                    "Loading playlist…",
                    medium(15.),
                    MINT,
                );
                if symbol(
                    ui,
                    part(r, r.width() - 48., 48.),
                    "Cancel loading",
                    Icon::Close,
                    MUTED,
                ) {
                    self.preview = Preview::Idle;
                }
                let bar = row(ui, 4.);
                progress(ui, bar, 0., Id::unique("preview-bar"));
            }
            Preview::Ready(list, selected) => {
                label(ui, &list.title, 16., WHITE);
                let controls = row(ui, 48.);
                let count = selected.iter().filter(|v| **v).count();
                text(
                    ui.painter(),
                    part(controls, 0., controls.width() - 100.),
                    &format!("{count} of {} selected", selected.len()),
                    medium(14.),
                    MINT,
                );
                let all = count == selected.len();
                if button(
                    ui,
                    part(controls, controls.width() - 96., 96.),
                    if all { "Select none" } else { "Select all" },
                    None,
                    FIELD,
                    WHITE,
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
                        CORAL,
                    );
                }
                ui.add_space(6.);
                ScrollArea::vertical()
                    .id_salt(("playlist", &self.videos.playlist))
                    .max_height(208.)
                    .auto_shrink([false, true])
                    .show_rows(ui, 52., list.entries.len(), |ui, range| {
                        for i in range {
                            let entry = &list.entries[i];
                            let r = row(ui, 52.);
                            let res = tap(ui, r, ("entry", i), &entry.title, Some(selected[i]));
                            if res.clicked() {
                                selected[i] = !selected[i];
                            }
                            let p = ui.painter();
                            let check = Rect::from_center_size(
                                r.left_center() + vec2(12., 0.),
                                vec2(20., 20.),
                            );
                            if selected[i] {
                                p.rect_filled(check, 6, MINT);
                                icon(p, check.center(), 15., Icon::Check, INK);
                            } else {
                                p.rect_stroke(
                                    check,
                                    6,
                                    Stroke::new(1.5, MUTED),
                                    StrokeKind::Inside,
                                );
                            }
                            text(
                                p,
                                part(r, 34., r.width() - 42.),
                                &format!("{}. {}", i + 1, entry.title),
                                body(14.),
                                WHITE,
                            );
                            p.hline(r.x_range(), r.bottom(), Stroke::new(1., BORDER));
                        }
                    });
                if !self.videos.explicit_playlist {
                    let r = row(ui, 48.);
                    if button(ui, r, "Use video only", None, FIELD, MUTED) {
                        self.preview = Preview::Idle;
                    }
                }
            }
        }
    }
}
