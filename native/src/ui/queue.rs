use super::*;

impl Rustube {
    pub(super) fn queue_summary(&mut self, ui: &mut Ui) {
        let n = self.jobs.count();
        if n == 0 {
            return;
        }
        ui.add_space(14.);
        let r = row(ui, 80.);
        let open = tap(ui, r, "show-queue", "View queue", None);
        let p = ui.painter();
        p.rect_filled(
            r,
            22,
            if open.is_pointer_button_down_on() {
                colors().raised
            } else {
                colors().surface
            },
        );
        let info = part(r, 16., r.width() - 64.);
        let waiting = self.jobs.waiting.len();
        let failed = self.jobs.failed.len();
        let status;
        let (title, status) = if let Some(job) = &self.jobs.current {
            status = if waiting > 0 {
                format!(
                    "{waiting} {} · {}",
                    if self.jobs.paused {
                        "on hold"
                    } else {
                        "waiting"
                    },
                    job.stage
                )
            } else {
                job.stage.clone()
            };
            (job.title.as_str(), status.as_str())
        } else if self.jobs.paused {
            ("Queue on hold", "Open Queue to start downloads")
        } else if waiting > 0 {
            ("Starting downloads…", "Open Queue to see progress")
        } else {
            status = format!("{failed} failed · Tap to review and retry");
            ("Needs attention", status.as_str())
        };
        text(
            p,
            info.translate(vec2(0., -15.)),
            title,
            medium(16.),
            colors().text,
        );
        text(
            p,
            info.translate(vec2(0., 6.)),
            status,
            body(13.),
            colors().secondary,
        );
        let bar = Rect::from_min_size(r.left_bottom() + vec2(16., -15.), vec2(r.width() - 34., 4.));
        if let Some(job) = &self.jobs.current {
            progress(ui, bar, job.fraction, Id::unique(("summary", job.token)));
        }
        icon(
            p,
            r.right_center() - vec2(23., 2.),
            21.,
            Icon::Next,
            colors().accent,
        );
        if open.clicked() {
            self.view.navigate(Screen::Queue);
        }
    }
    pub(super) fn queue(&mut self, ui: &mut Ui) {
        ui.add_space(18.);
        let title = row(ui, 44.);
        text(ui.painter(), title, "Queue", bold(26.), colors().text);
        ui.add_space(12.);
        if !self.notice.is_empty() {
            label(ui, &self.notice, 14., colors().error);
            ui.add_space(12.);
        }
        if self.jobs.count() == 0 {
            self.view.confirm_clear = false;
            ui.add_space(36.);
            let art = row(ui, 108.);
            let p = ui.painter();
            art::stack(p, art.center(), 1.05, stagger(ui, self.view.entered, 0));
            let title = row(ui, 52.);
            ui.painter().text(
                title.center(),
                Align2::CENTER_CENTER,
                "Your queue is empty",
                bold(20.),
                colors().text,
            );
            ui.add_space(8.);
            let r = row(ui, 52.);
            if button(
                ui,
                r,
                if self.input.is_empty() {
                    "New download"
                } else {
                    "Review link"
                },
                Some(Icon::Download),
                colors().accent,
                colors().on_accent,
            ) {
                self.view.show_download();
            }
            return;
        }
        if self.jobs.current.is_some() || !self.jobs.waiting.is_empty() {
            panel().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                if let Some(job) = &self.jobs.current {
                    let status = row(ui, 28.);
                    let center = status.left_center() + vec2(7., 0.);
                    let c = colors();
                    ui.painter()
                        .circle_filled(center, 6., c.sky.gamma_multiply(0.22));
                    ui.painter().circle_filled(center, 3., c.sky);
                    text(
                        ui.painter(),
                        part(status, 20., status.width() - 20.),
                        "Active in background",
                        medium(13.),
                        c.sky,
                    );
                    let r = row(ui, 48.);
                    let p = ui.painter();
                    text(
                        p,
                        part(r, 0., r.width() - 94.),
                        &job.title,
                        bold(17.),
                        colors().text,
                    );
                    let saving = job.stage.starts_with("Saving");
                    if job.fraction > 0. {
                        p.text(
                            r.right_center() - vec2(48., 0.),
                            Align2::RIGHT_CENTER,
                            format!(
                                "{}%",
                                (tween(ui, Id::unique(("percent", job.token)), job.fraction, 0.18)
                                    .min(job.fraction)
                                    * 100.)
                                    .floor() as u32
                            ),
                            medium(14.),
                            colors().accent,
                        );
                    }
                    let cancel = !saving
                        && !job.cancel
                        && symbol(
                            ui,
                            part(r, r.width() - 48., 48.),
                            "Cancel download",
                            Icon::Close,
                            colors().secondary,
                        );
                    let bar = row(ui, 9.);
                    progress(ui, bar, job.fraction, Id::unique(("progress", job.token)));
                    ui.add_space(10.);
                    if let Some(stats) = job.transfer {
                        let rate = tween(
                            ui,
                            Id::unique(("rate", job.token)),
                            stats.bytes_per_second / 1e6,
                            0.18,
                        );
                        let r = row(ui, 24.);
                        let description = if stats.total == 0 {
                            format!("{:.1} MB", stats.bytes as f64 / 1e6)
                        } else {
                            format!(
                                "{:.1} / {:.1} MB",
                                stats.bytes as f64 / 1e6,
                                stats.total as f64 / 1e6
                            )
                        };
                        text(
                            ui.painter(),
                            part(r, 0., r.width() - 90.),
                            &description,
                            medium(14.),
                            c.text,
                        );
                        ui.painter().text(
                            r.right_center(),
                            Align2::RIGHT_CENTER,
                            format!("{rate:.1} MB/s"),
                            medium(14.),
                            c.accent,
                        );
                        if let Some(seconds) = stats.remaining() {
                            let eta =
                                tween(ui, Id::unique(("eta", job.token)), seconds as f32, 0.18)
                                    .round() as u64;
                            label(
                                ui,
                                format!("About {}:{:02} remaining", eta / 60, eta % 60),
                                13.,
                                c.secondary,
                            );
                        }
                    } else {
                        label(ui, &job.stage, 14., c.secondary);
                    }
                    if cancel {
                        let token = job.token;
                        self.edit_jobs(|jobs| jobs.cancel(token));
                    }
                }
                if self.jobs.waiting.is_empty() {
                    self.view.confirm_clear = false;
                    return;
                }
                if self.jobs.current.is_some() {
                    ui.add_space(16.);
                }
                let r = row(ui, 48.);
                text(
                    ui.painter(),
                    part(r, 0., r.width() - 152.),
                    &format!("{} waiting", self.jobs.waiting.len()),
                    medium(15.),
                    colors().text,
                );
                let action = part(r, r.width() - 151., 103.);
                let hold = tap(
                    ui,
                    action,
                    "hold-waiting",
                    if self.jobs.paused {
                        "Start queue"
                    } else {
                        "Hold waiting jobs"
                    },
                    Some(self.jobs.paused),
                );
                let t = transition(ui, hold.id.with("state"), self.jobs.paused, 0.2);
                let p = ui.painter();
                p.rect_filled(action, 18, colors().tint);
                play_pause(p, action.left_center() + vec2(24., 0.), t, colors().accent);
                p.text(
                    action.center() + vec2(8., 0.),
                    Align2::CENTER_CENTER,
                    if self.jobs.paused { "Start" } else { "Hold" },
                    medium(14.),
                    colors().accent,
                );
                if hold.clicked() {
                    let pause = !self.jobs.paused;
                    self.edit_jobs(|jobs| jobs.paused = pause && !jobs.waiting.is_empty());
                    if !pause {
                        self.notice.clear();
                        self.start();
                    }
                }
                if symbol(
                    ui,
                    part(r, r.width() - 48., 48.),
                    "Clear waiting links",
                    Icon::Trash,
                    colors().error,
                ) {
                    self.view.confirm_clear = !self.view.confirm_clear;
                }
                if self.view.confirm_clear {
                    ui.add_space(8.);
                    let r = row(ui, 48.);
                    let w = (r.width() - 8.) / 2.;
                    if button(
                        ui,
                        part(r, 0., w),
                        "Keep",
                        None,
                        colors().field,
                        colors().text,
                    ) {
                        self.view.confirm_clear = false;
                    }
                    if button(
                        ui,
                        part(r, w + 8., w),
                        "Clear queue",
                        None,
                        colors().field,
                        colors().error,
                    ) {
                        self.edit_jobs(|jobs| {
                            jobs.waiting.clear();
                            jobs.paused = false;
                        });
                        self.view.confirm_clear = false;
                    }
                }
                if self.jobs.paused {
                    ui.add_space(6.);
                    label(
                        ui,
                        "Waiting downloads are on hold. Tap Start to continue.",
                        14.,
                        colors().secondary,
                    );
                }
                let mut remove = None;
                let mut next = None;
                let limit = if self.view.expanded { usize::MAX } else { 12 };
                let count = self.jobs.waiting.len().min(limit);
                let visible = visible_rows(ui, count, 62.);
                ui.add_space(visible.start as f32 * 62.);
                for i in visible.clone() {
                    let (link, mode) = &self.jobs.waiting[i];
                    let r = row(ui, 62.);
                    let id = Id::unique(("waiting", link, mode.label()));
                    let swipe = gestures::swipe(ui, id, part(r, 0., r.width() - 96.));
                    let open = id.with("actions");
                    let mut exposed = ui.data(|d| d.get_temp::<bool>(open)).unwrap_or(false);
                    if let Some(distance) = swipe.end {
                        if !exposed && distance > 0. && i > 0 {
                            next = Some(i);
                        }
                        exposed = distance < 0.;
                        ui.data_mut(|d| d.insert_temp(open, exposed));
                    }
                    let goal = if exposed { -80. } else { 0. };
                    let shift = spring(
                        ui,
                        id.with("swipe"),
                        if swipe.end.is_some() {
                            goal
                        } else {
                            (goal + swipe.offset).clamp(-80., if i > 0 { 68. } else { 0. })
                        },
                        670.,
                        43.,
                    );
                    let swipe_area = part(r, r.width() - 80., 80.);
                    if shift < -6. {
                        ui.painter().rect_filled(
                            swipe_area.shrink2(vec2(0., 6.)),
                            15,
                            colors().field,
                        );
                        if exposed
                            && ui
                                .push_id(("dismiss", i), |ui| {
                                    button(
                                        ui,
                                        swipe_area.shrink2(vec2(0., 6.)),
                                        "Remove",
                                        None,
                                        colors().field,
                                        colors().error,
                                    )
                                })
                                .inner
                        {
                            remove = Some(i);
                        }
                    }
                    if shift > 6. {
                        icon(
                            ui.painter(),
                            r.left_center() + vec2(16., 0.),
                            18.,
                            Icon::Up,
                            colors().accent,
                        );
                    }
                    let r = r.translate(vec2(shift, 0.));
                    let r = if exposed || shift.abs() > 1. {
                        let width = (r.width() - shift.abs()).max(80.);
                        let shifted = part(r, if shift < 0. { -shift } else { 0. }, width);
                        ui.painter().rect_filled(shifted, 10, colors().surface);
                        shifted
                    } else {
                        r
                    };
                    if exposed || shift.abs() > 1. {
                        text(
                            ui.painter(),
                            r,
                            if shift > 0. {
                                "Move to front"
                            } else {
                                link.trim_start_matches("https://")
                            },
                            medium(13.),
                            colors().accent,
                        );
                        continue;
                    }
                    let width = r.width() - 96.;
                    if i > 0
                        && ui
                            .push_id(("next", i), |ui| {
                                symbol(
                                    ui,
                                    part(r, width, 48.),
                                    "Move to front",
                                    Icon::Up,
                                    colors().audio,
                                )
                            })
                            .inner
                    {
                        next = Some(i);
                    }
                    text(
                        ui.painter(),
                        part(r, 0., width).translate(vec2(0., -10.)),
                        mode.label(),
                        medium(14.),
                        colors().text,
                    );
                    text(
                        ui.painter(),
                        part(r, 0., width).translate(vec2(0., 10.)),
                        link.trim_start_matches("https://"),
                        body(13.),
                        colors().secondary,
                    );
                    if ui
                        .push_id(("remove", i), |ui| {
                            symbol(
                                ui,
                                part(r, width + 48., 48.),
                                "Remove waiting link",
                                Icon::Close,
                                colors().secondary,
                            )
                        })
                        .inner
                    {
                        remove = Some(i);
                    }
                }
                ui.add_space((count - visible.end) as f32 * 62.);
                if self.jobs.waiting.len() > 12 {
                    let r = row(ui, 48.);
                    if button(
                        ui,
                        r,
                        if self.view.expanded {
                            "Show less"
                        } else {
                            "Show all waiting"
                        },
                        Some(Icon::Chevron),
                        colors().field,
                        colors().secondary,
                    ) {
                        self.view.expanded = !self.view.expanded;
                    }
                }
                if let Some(i) = next.or(remove)
                    && let Some(entry) = self.jobs.waiting.get(i).cloned()
                {
                    self.edit_jobs(|jobs| jobs.change_waiting(&entry, next.is_some()));
                }
            });
        }
        if self.jobs.failed.is_empty() {
            return;
        }
        ui.add_space(18.);
        let r = row(ui, 48.);
        text(
            ui.painter(),
            part(r, 0., r.width() - 162.),
            &format!("{} failed", self.jobs.failed.len()),
            bold(19.),
            colors().text,
        );
        if self.jobs.failed.len() > 1
            && symbol(
                ui,
                part(r, r.width() - 160., 48.),
                "Dismiss all failures",
                Icon::Trash,
                colors().error,
            )
        {
            self.view.confirm_failures = !self.view.confirm_failures;
        }
        if self.jobs.failed.len() > 1
            && button(
                ui,
                part(r, r.width() - 106., 106.),
                "Retry all",
                None,
                colors().tint,
                colors().accent,
            )
        {
            self.view.confirm_failures = false;
            self.edit_jobs(|jobs| jobs.retry(None));
            self.start();
            return;
        }
        let mut action = None;
        if self.view.confirm_failures && self.jobs.failed.len() > 1 {
            let r = row(ui, 48.);
            let w = (r.width() - 8.) / 2.;
            if button(
                ui,
                part(r, 0., w),
                "Keep",
                None,
                colors().field,
                colors().text,
            ) {
                self.view.confirm_failures = false;
            }
            if button(
                ui,
                part(r, w + 8., w),
                "Dismiss all",
                None,
                colors().field,
                colors().error,
            ) {
                let seen = self.jobs.failed.len();
                self.edit_jobs(|jobs| {
                    jobs.failed.drain(..seen.min(jobs.failed.len()));
                });
                self.view.confirm_failures = false;
                return;
            }
        }
        let limit = self.view.visible_failures.max(12);
        for failure in self.jobs.failed.iter().take(limit) {
            ui.add_space(10.);
            ui.push_id(
                ("failed", &failure.entry.0, failure.entry.1.label()),
                |ui| {
                    panel().show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        let r = row(ui, 28.);
                        text(ui.painter(), r, &failure.title, medium(16.), colors().text);
                        label(ui, failure.entry.1.label(), 13., colors().secondary);
                        ui.add_space(8.);
                        label(ui, &failure.reason, 14., colors().error);
                        ui.add_space(12.);
                        let r = row(ui, 48.);
                        let w = (r.width() - 8.) / 2.;
                        if button(
                            ui,
                            part(r, 0., w),
                            "Dismiss",
                            None,
                            colors().field,
                            colors().secondary,
                        ) {
                            action = Some((failure.entry.clone(), false));
                        }
                        if button(
                            ui,
                            part(r, w + 8., w),
                            "Retry",
                            None,
                            colors().tint,
                            colors().accent,
                        ) {
                            action = Some((failure.entry.clone(), true));
                        }
                    });
                },
            );
        }
        if self.jobs.failed.len() > limit {
            ui.add_space(10.);
            let r = row(ui, 48.);
            if button(
                ui,
                r,
                "Show more",
                Some(Icon::Chevron),
                colors().field,
                colors().secondary,
            ) {
                self.view.visible_failures = limit + 12;
            }
        }
        if let Some((entry, retry)) = action {
            self.edit_jobs(|jobs| {
                if retry {
                    jobs.retry(Some(&entry));
                } else {
                    jobs.failed.retain(|f| f.entry != entry);
                }
            });
            if retry {
                self.start();
            }
        }
    }
}

fn play_pause(p: &Painter, c: Pos2, t: f32, fg: Color32) {
    // Two solid bars converge into the halves of a play triangle.
    let start = [
        (-6., -7.),
        (-2., -7.),
        (-2., 7.),
        (-6., 7.),
        (2., -7.),
        (6., -7.),
        (6., 7.),
        (2., 7.),
    ];
    let end = [
        (-5., -8.),
        (1., -4.),
        (1., 4.),
        (-5., 8.),
        (1., -4.),
        (8., 0.),
        (8., 0.),
        (1., 4.),
    ];
    for first in [0, 4] {
        let points = (first..first + 4)
            .map(|i| {
                c + vec2(
                    lerp(start[i].0..=end[i].0, t),
                    lerp(start[i].1..=end[i].1, t),
                )
            })
            .collect();
        p.add(Shape::convex_polygon(points, fg, Stroke::NONE));
    }
}
