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
                ELEVATED
            } else {
                SURFACE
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
        text(p, info.translate(vec2(0., -15.)), title, medium(16.), WHITE);
        text(p, info.translate(vec2(0., 6.)), status, body(13.), MUTED);
        let bar = Rect::from_min_size(r.left_bottom() + vec2(16., -15.), vec2(r.width() - 34., 4.));
        if let Some(job) = &self.jobs.current {
            progress(ui, bar, job.fraction, Id::unique(("summary", &job.link)));
        }
        icon(p, r.right_center() - vec2(23., 2.), 21., Icon::Next, PEACH);
        if open.clicked() {
            self.view.navigate(Screen::Queue);
        }
    }
    pub(super) fn queue(&mut self, ui: &mut Ui) {
        ui.add_space(18.);
        let title = row(ui, 44.);
        text(ui.painter(), title, "Queue", bold(30.), WHITE);
        ui.add_space(12.);
        if !self.notice.is_empty() {
            label(ui, &self.notice, 14., CORAL);
            ui.add_space(12.);
        }
        if self.jobs.count() == 0 {
            self.view.confirm_clear = false;
            ui.add_space(36.);
            let art = row(ui, 108.);
            let p = ui.painter();
            p.circle_filled(art.center(), 49., PLUM);
            icon(p, art.center(), 42., Icon::Queue, LILAC);
            let title = row(ui, 52.);
            ui.painter().text(
                title.center(),
                Align2::CENTER_CENTER,
                "Your queue is empty",
                bold(20.),
                WHITE,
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
                PEACH,
                INK,
            ) {
                self.view.show_download();
            }
            return;
        }
        if self.jobs.current.is_some() || !self.jobs.waiting.is_empty() {
            panel().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                if let Some(job) = &self.jobs.current {
                    ui.ctx().request_repaint_after(Duration::from_millis(140));
                    let r = row(ui, 48.);
                    let p = ui.painter();
                    text(
                        p,
                        part(r, 0., r.width() - 94.),
                        &job.title,
                        bold(17.),
                        WHITE,
                    );
                    let saving = job.stage.starts_with("Saving");
                    if job.fraction > 0. {
                        p.text(
                            r.right_center() - vec2(48., 0.),
                            Align2::RIGHT_CENTER,
                            format!("{:.0}%", job.fraction * 100.),
                            medium(14.),
                            PEACH,
                        );
                    }
                    let cancel = !saving
                        && !job.cancel
                        && symbol(
                            ui,
                            part(r, r.width() - 48., 48.),
                            "Cancel download",
                            Icon::Close,
                            MUTED,
                        );
                    let bar = row(ui, 6.);
                    progress(ui, bar, job.fraction, Id::unique(("progress", &job.link)));
                    ui.add_space(10.);
                    label(ui, &job.stage, 14., MUTED);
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
                    WHITE,
                );
                if button(
                    ui,
                    part(r, r.width() - 151., 103.),
                    if self.jobs.paused { "Start" } else { "Hold" },
                    Some(if self.jobs.paused {
                        Icon::Play
                    } else {
                        Icon::Pause
                    }),
                    SELECTED,
                    PEACH,
                ) {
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
                    CORAL,
                ) {
                    self.view.confirm_clear = !self.view.confirm_clear;
                }
                if self.view.confirm_clear {
                    ui.add_space(8.);
                    let r = row(ui, 48.);
                    let w = (r.width() - 8.) / 2.;
                    if button(ui, part(r, 0., w), "Keep", None, FIELD, WHITE) {
                        self.view.confirm_clear = false;
                    }
                    if button(ui, part(r, w + 8., w), "Clear queue", None, FIELD, CORAL) {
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
                        MUTED,
                    );
                }
                let mut remove = None;
                let mut next = None;
                let limit = if self.view.expanded { usize::MAX } else { 12 };
                for (i, (link, mode)) in self.jobs.waiting.iter().take(limit).enumerate() {
                    let r = row(ui, 58.);
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let width = r.width() - 96.;
                    if i > 0
                        && ui
                            .push_id(("next", i), |ui| {
                                symbol(ui, part(r, width, 48.), "Move to front", Icon::Up, LILAC)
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
                        WHITE,
                    );
                    text(
                        ui.painter(),
                        part(r, 0., width).translate(vec2(0., 10.)),
                        link.trim_start_matches("https://"),
                        body(13.),
                        MUTED,
                    );
                    if ui
                        .push_id(("remove", i), |ui| {
                            symbol(
                                ui,
                                part(r, width + 48., 48.),
                                "Remove waiting link",
                                Icon::Close,
                                MUTED,
                            )
                        })
                        .inner
                    {
                        remove = Some(i);
                    }
                }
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
                        FIELD,
                        MUTED,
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
            WHITE,
        );
        if self.jobs.failed.len() > 1
            && symbol(
                ui,
                part(r, r.width() - 160., 48.),
                "Dismiss all failures",
                Icon::Trash,
                CORAL,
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
                SELECTED,
                PEACH,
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
            if button(ui, part(r, 0., w), "Keep", None, FIELD, WHITE) {
                self.view.confirm_failures = false;
            }
            if button(ui, part(r, w + 8., w), "Dismiss all", None, FIELD, CORAL) {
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
                        text(ui.painter(), r, &failure.title, medium(16.), WHITE);
                        label(ui, failure.entry.1.label(), 13., MUTED);
                        ui.add_space(8.);
                        label(ui, &failure.reason, 14., CORAL);
                        ui.add_space(12.);
                        let r = row(ui, 48.);
                        let w = (r.width() - 8.) / 2.;
                        if button(ui, part(r, 0., w), "Dismiss", None, FIELD, MUTED) {
                            action = Some((failure.entry.clone(), false));
                        }
                        if button(ui, part(r, w + 8., w), "Retry", None, SELECTED, PEACH) {
                            action = Some((failure.entry.clone(), true));
                        }
                    });
                },
            );
        }
        if self.jobs.failed.len() > limit {
            ui.add_space(10.);
            let r = row(ui, 48.);
            if button(ui, r, "Show more", Some(Icon::Chevron), FIELD, MUTED) {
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
