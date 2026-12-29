use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) enum Screen {
    #[default]
    Download,
    Queue,
    Library,
    Settings,
}

impl View {
    pub(crate) fn show_library(&mut self) {
        self.files.select(Filter::All);
        self.navigate(Screen::Library);
        self.launch = None;
    }
    pub(crate) fn show_queue(&mut self) {
        self.navigate(Screen::Queue);
        self.launch = None;
    }
    pub(crate) fn show_download(&mut self) {
        self.navigate(Screen::Download);
        self.launch = None;
    }
    pub(super) fn navigate(&mut self, to: Screen) {
        self.direction = (to as i32 - self.screen as i32).signum() as f32;
        self.screen = to;
        self.entered = Some(Instant::now());
        self.scroll_top = true;
        self.confirm_history = false;
        self.confirm_clear = false;
        self.confirm_failures = false;
    }

    pub(super) fn navigation(&mut self, ui: &mut Ui, rail: bool, active: usize) {
        let panel = if rail {
            Panel::left("rail").exact_size(94.)
        } else {
            Panel::bottom("navigation").exact_size(104.)
        };
        panel
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(BG))
            .show(ui, |ui| {
                let bounds = ui.max_rect();
                let dock = if rail {
                    let height = (bounds.height() - 56.).clamp(208., 350.);
                    Rect::from_center_size(bounds.center(), vec2(78., height))
                } else {
                    let width = (bounds.width() - 24.).min(540.);
                    Rect::from_center_size(bounds.center_top() + vec2(0., 41.), vec2(width, 72.))
                };
                let p = ui.painter();
                p.rect_filled(dock, 36, SURFACE);
                p.rect_stroke(dock, 36, Stroke::new(1., ELEVATED), StrokeKind::Inside);
                let options = [
                    (Screen::Download, "Home", Icon::Home),
                    (Screen::Queue, "Queue", Icon::Queue),
                    (Screen::Library, "Library", Icon::Folder),
                    (Screen::Settings, "Settings", Icon::Settings),
                ];
                let content = dock.shrink(6.);
                let cell = |i: f32| {
                    if rail {
                        let h = content.height() / 4.;
                        Rect::from_min_size(content.min + vec2(0., i * h), vec2(content.width(), h))
                    } else {
                        let w = content.width() / 4.;
                        part(content, i * w, w)
                    }
                };
                let index = options.iter().position(|x| x.0 == self.screen).unwrap_or(0);
                let slide = tween(ui, Id::unique("nav-selection"), index as f32, 0.22);
                let centered = cell(slide);
                p.rect_filled(
                    Rect::from_center_size(
                        centered.center(),
                        vec2(centered.width().min(100.), centered.height().min(60.)),
                    ),
                    30,
                    PEACH,
                );
                for (i, (target, title, glyph)) in options.into_iter().enumerate() {
                    let area = cell(i as f32);
                    let on = self.screen == target;
                    let res = tap(ui, area, ("nav", i), title, Some(on));
                    let fg = MUTED
                        .lerp_to_gamma(INK, (1. - (i as f32 - slide).abs() * 1.6).clamp(0., 1.));
                    let selected = transition(ui, res.id.with("lift"), on, 0.29);
                    let lift = (selected * std::f32::consts::PI).sin();
                    let c = area.center() - vec2(0., 9. + 2.5 * lift);
                    icon(p, c, 21. + selected + 2. * lift, glyph, fg);
                    if target == Screen::Queue && active > 0 {
                        let badge = c + vec2(15., -5.);
                        p.circle_filled(badge, 8.5, LILAC);
                        p.text(
                            badge,
                            Align2::CENTER_CENTER,
                            if active > 99 {
                                "+".into()
                            } else {
                                active.to_string()
                            },
                            bold(11.),
                            INK,
                        );
                    }
                    p.text(
                        area.center() + vec2(0., 13.),
                        Align2::CENTER_CENTER,
                        title,
                        medium(if area.width() < 72. { 12. } else { 13. }),
                        fg,
                    );
                    if res.clicked() {
                        if on {
                            self.scroll_top = true
                        } else {
                            self.navigate(target);
                        }
                    }
                }
            });
    }
}

pub(super) fn formats(ui: &mut Ui, selected: &mut Mode) {
    let audio = matches!(selected, Mode::Audio | Mode::M4a);
    let r = row(ui, 50.);
    let w = r.width() / 2.;
    let t = transition(ui, ui.scope_id().with("kind"), audio, 0.22);
    let p = ui.painter();
    p.rect_filled(r, 26, FIELD);
    let thumb = part(r, t * w, w).shrink(3.);
    p.rect_filled(thumb, 23, SELECTED.lerp_to_gamma(PLUM, t));
    for (i, (title, glyph, mode)) in [
        ("Video", Icon::Film, Mode::Best),
        ("Audio", Icon::Music, Mode::Audio),
    ]
    .into_iter()
    .enumerate()
    {
        let area = part(r, w * i as f32, w);
        let on = (i == 1) == audio;
        let fg = if !on {
            MUTED
        } else if audio {
            LILAC
        } else {
            PEACH
        };
        let g = p.layout_no_wrap(title.into(), medium(15.), fg);
        let center = area.center();
        icon(p, center - vec2(g.size().x * 0.5 + 4., 0.), 20., glyph, fg);
        p.galley(center + vec2(13., 0.) - g.size() * 0.5, g, fg);
        if tap(ui, area, ("kind", i), title, Some(on)).clicked() && !on {
            *selected = mode;
        }
    }
    ui.add_space(4.);
    let modes = if audio {
        &Mode::ALL[4..]
    } else {
        &Mode::ALL[..4]
    };
    let bounds = row(ui, 48.);
    let p = ui.painter();
    let w = (bounds.width() + 6.) / modes.len() as f32;
    for (i, mode) in modes.iter().enumerate() {
        let r = part(bounds, i as f32 * w, w - 6.);
        let active = *mode == *selected;
        let name = match mode {
            Mode::Best => "Best",
            Mode::M4a => "M4A",
            _ => mode.label(),
        };
        let res = tap(ui, r, ("quality", i), name, Some(active));
        let t = transition(ui, res.id.with("choice"), active, 0.18);
        let accent = if audio { LILAC } else { PEACH };
        let chip = r
            .shrink2(vec2(0., 4.))
            .shrink(1.5 * (t * std::f32::consts::PI).sin());
        p.rect_filled(
            chip,
            14,
            ELEVATED.lerp_to_gamma(if audio { PLUM } else { SELECTED }, t),
        );
        if t > 0.01 {
            p.rect_stroke(
                chip,
                14,
                Stroke::new(1.25, accent.gamma_multiply(t)),
                StrokeKind::Inside,
            );
        }
        let color = if active { accent } else { WHITE };
        let font = if r.width() < 62. { 13. } else { 14. };
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            name,
            if active { bold(font) } else { medium(font) },
            color,
        );
        if res.clicked() {
            *selected = *mode;
        }
    }
}

fn heading(ui: &mut Ui, title: &str, glyph: Icon) {
    ui.add_space(20.);
    let r = row(ui, 32.);
    icon(
        ui.painter(),
        r.left_center() + vec2(11., 0.),
        20.,
        glyph,
        PEACH,
    );
    text(
        ui.painter(),
        part(r, 30., r.width() - 30.),
        title,
        medium(16.),
        PEACH,
    );
    ui.add_space(6.);
}

impl Rustube {
    pub(super) fn settings_page(&mut self, ui: &mut Ui) {
        let r = row(ui, 42.);
        text(ui.painter(), r, "Settings", bold(30.), WHITE);
        self.view
            .mark(ui.painter(), r.right_center() - vec2(17., 0.), 34.);
        heading(ui, "Default format", Icon::Film);
        panel().show(ui, |ui| {
            let previous = self.settings.mode;
            formats(ui, &mut self.settings.mode);
            if self.settings.mode != previous {
                self.mode = self.settings.mode;
            }
            ui.add_space(12.);
            label(
                ui,
                "Video quality sets a maximum. M4A keeps the original audio when available.",
                13.,
                MUTED,
            );
        });
        heading(ui, "Downloads", Icon::Download);
        panel().show(ui, |ui| {
            toggle(
                ui,
                "Resume queue",
                "Restart interrupted files on launch. Held queues stay paused.",
                &mut self.settings.auto_resume,
            );
            toggle(
                ui,
                "Skip saved videos",
                "Skip links already in your library in the same format.",
                &mut self.settings.skip_saved,
            );
            toggle(
                ui,
                "Save cover art",
                "Fetch a small YouTube cover with new downloads when history is on.",
                &mut self.settings.covers,
            );
        });
        heading(ui, "Notifications", Icon::Queue);
        panel().show(ui, |ui| {
            toggle(ui, "Queue results", "Show a summary when downloads finish or need attention.", &mut self.settings.notify_results);
            ui.add_space(10.);
            label(ui, "Downloads continue when you leave Rustube. Allow notifications to see progress and controls.", 13., MUTED);
            ui.add_space(12.);
            let r = row(ui, 48.);
            if button(ui, r, "Android notification settings", None, FIELD, PEACH)
                && self.android.notification_settings().is_err() {
                self.notice = "Couldn’t open notification settings.".into();
            }
        });
        heading(ui, "Library", Icon::Folder);
        panel().show(ui, |ui| {
            toggle(ui,"Start in Library","Shared links always open Home.", &mut self.settings.start_in_library);
            toggle(ui,"Show recent files","Display the last three downloads on Home.", &mut self.settings.show_recent);
            toggle(
                ui,
                "Save history",
                "Keep the last 100 downloads in your library.",
                &mut self.settings.keep_history,
            );
            if !self.history.is_empty() {
                ui.add_space(10.);
                if self.view.confirm_history {
                    label(
                        ui,
                        "Clear history, favorites and cached covers? Your files will stay on this device.",
                        14.,
                        WHITE,
                    );
                    ui.add_space(8.);
                    let r = row(ui, 48.);
                    let w = (r.width() - 8.) / 2.;
                    if button(ui, part(r, 0., w), "Cancel", None, FIELD, WHITE) {
                        self.view.confirm_history = false;
                    }
                    if button(ui, part(r, w + 8., w), "Clear history", None, FIELD, CORAL) {
                        self.history.clear();
                        covers::prune(&self.android, &self.history);
                        Self::persist_history(&self.android, &self.history);
                        self.view.files = FileList::default();
                        self.view.confirm_history = false;
                    }
                } else {
                    let r = row(ui, 48.);
                    if button(ui, r, "Clear history", Some(Icon::Trash), FIELD, CORAL) {
                        self.view.confirm_history = true;
                    }
                }
            }
        });
        heading(ui, "Motion", Icon::Play);
        panel().show(ui, |ui| {
            toggle(
                ui,
                "Reduce motion",
                "Skip the intro, transitions and progress animations.",
                &mut self.settings.reduce_motion,
            );
            if !self.system_motion {
                label(
                    ui,
                    "Animations are disabled in Android settings.",
                    13.,
                    MUTED,
                );
            } else if !self.settings.reduce_motion {
                toggle(
                    ui,
                    "Launch animation",
                    "Show the logo on startup. Shared links skip it.",
                    &mut self.settings.launch_animation,
                );
                if self.settings.launch_animation {
                    ui.add_space(8.);
                    let bar = row(ui, 48.);
                    if button(ui, bar, "Replay animation", Some(Icon::Play), PLUM, LILAC) {
                        self.view.launch = Some(Instant::now());
                        ui.ctx().request_repaint();
                    }
                }
            }
        });
        heading(ui, "App", Icon::Settings);
        panel().show(ui,|ui|{
            #[cfg(feature="github-updates")]
            if self.updater.production {
                toggle(ui,"Automatic updates","Check GitHub daily while open. Download updates over any network and open the Android installer.",&mut self.settings.auto_update);
                if self.settings.auto_update {
                    if !self.updater.message.is_empty(){ label(ui,self.updater.message,13.,MUTED); }
                    self.update_banner(ui);
                }
            } else {label(ui,"Automatic installs are off for debug builds.",13.,MUTED);}
            #[cfg(not(feature="github-updates"))]
            label(ui,"F-Droid manages updates for this build.",14.,PEACH);
            ui.add_space(12.);
            label(ui,concat!("Rustube ", env!("CARGO_PKG_VERSION")," · MIT"),14.,WHITE);
            label(ui,"FFmpeg and LAME · LGPL",13.,MUTED);
        });
    }

    #[cfg(feature = "github-updates")]
    pub(super) fn update_banner(&mut self, ui: &mut Ui) {
        if self.settings.auto_update
            && let Some(ready) = self.updater.ready()
        {
            ui.add_space(8.);
            let r = row(ui, 48.);
            if button(
                ui,
                r,
                &format!("Install Rustube {}", ready.version),
                Some(Icon::Download),
                SELECTED,
                PEACH,
            ) {
                self.updater.install(ui.ctx(), &self.android);
            }
            ui.add_space(8.);
        }
    }
}
