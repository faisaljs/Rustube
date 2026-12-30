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
        self.exit = None;
        if to == self.screen {
            self.scroll_top = true;
            return;
        }
        self.direction = (to as i32 - self.screen as i32).signum() as f32;
        self.screen = to;
        self.entered = Some(Instant::now());
        self.scroll_top = true;
        self.confirm_history = false;
        self.confirm_clear = false;
        self.confirm_failures = false;
    }
}

pub(super) fn formats(ui: &mut Ui, selected: &mut Mode) {
    let audio = matches!(selected, Mode::Audio | Mode::M4a);
    let r = row(ui, 50.);
    let w = r.width() / 2.;
    let t = spring(ui, ui.scope_id().with("kind"), f32::from(audio), 540., 38.).clamp(0., 1.);
    let p = ui.painter();
    p.rect_filled(r, 26, colors().field);
    let thumb = part(r, t * w, w).shrink(3.);
    p.rect_filled(thumb, 23, colors().tint.lerp_to_gamma(colors().violet, t));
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
            colors().secondary
        } else if audio {
            colors().audio
        } else {
            colors().accent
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
        let accent = if audio {
            colors().audio
        } else {
            colors().accent
        };
        let chip = r
            .shrink2(vec2(0., 4.))
            .shrink(1.5 * (t * std::f32::consts::PI).sin());
        p.rect_filled(
            chip,
            14,
            colors().raised.lerp_to_gamma(
                if audio {
                    colors().violet
                } else {
                    colors().tint
                },
                t,
            ),
        );
        if t > 0.01 {
            p.rect_stroke(
                chip,
                14,
                Stroke::new(1.25, accent.gamma_multiply(t)),
                StrokeKind::Inside,
            );
        }
        let color = if active { accent } else { colors().text };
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

fn group(ui: &mut Ui, title: &str, description: &str, glyph: Icon, contents: impl FnOnce(&mut Ui)) {
    let c = colors();
    ui.add_space(10.);
    ui.push_id(title, |ui| {
        panel()
            .inner_margin(Margin::symmetric(16, 8))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let id = ui.scope_id().with("expanded");
                let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
                let r = row(ui, 58.);
                let response = tap(ui, r, "group", title, Some(open));
                if response.clicked() {
                    open = !open;
                    ui.data_mut(|d| d.insert_temp(id, open));
                }
                let t = transition(ui, id.with("slide"), open, 0.31);
                let p = ui.painter();
                let center = r.left_center() + vec2(16., 0.);
                p.circle_filled(center, 17., c.raised.lerp_to_gamma(c.tint, t));
                icon(p, center, 19., glyph, c.accent);
                let labels = part(r, 45., r.width() - 70.);
                text(
                    p,
                    labels.translate(vec2(0., -10.)),
                    title,
                    medium(16.),
                    c.text,
                );
                text(
                    p,
                    labels.translate(vec2(0., 11.)),
                    description,
                    body(13.),
                    c.secondary,
                );
                let rot = emath::Rot2::from_angle(t * std::f32::consts::PI);
                p.add(Shape::line(
                    [vec2(-5., -2.), vec2(0., 3.), vec2(5., -2.)]
                        .into_iter()
                        .map(|pt| r.right_center() - vec2(9., 0.) + rot * pt)
                        .collect(),
                    Stroke::new(1.7, c.secondary),
                ));
                if t > 0. {
                    let area = ui.available_rect_before_wrap();
                    let mut child = ui.new_child(UiBuilder::new().max_rect(area));
                    if t < 1. {
                        let height = ui
                            .data(|d| d.get_temp::<f32>(id.with("height")))
                            .unwrap_or(60.);
                        child.set_clip_rect(child.clip_rect().intersect(Rect::from_min_size(
                            area.min,
                            vec2(area.width(), height * t),
                        )));
                        child.multiply_opacity(t);
                        child.disable();
                    }
                    child.add_space(10.);
                    contents(&mut child);
                    child.add_space(8.);
                    let height = child.min_rect().height();
                    ui.data_mut(|d| d.insert_temp(id.with("height"), height));
                    ui.add_space(height * t);
                }
            });
    });
}

fn appearance(ui: &mut Ui, settings: &mut Settings) {
    use crate::settings::Theme;
    let c = colors();
    panel().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        let title = row(ui, 26.);
        text(ui.painter(), title, "Appearance", medium(16.), c.text);
        ui.add_space(8.);
        let r = row(ui, 82.);
        let w = (r.width() + 6.) / 4.;
        for (i, (name, theme, bg, fg)) in [
            ("System", Theme::System, c.raised, c.accent),
            (
                "Dark",
                Theme::Midnight,
                Color32::from_rgb(12, 25, 44),
                Color32::from_rgb(140, 216, 255),
            ),
            (
                "OLED",
                Theme::Oled,
                Color32::BLACK,
                Color32::from_rgb(140, 216, 255),
            ),
            (
                "Light",
                Theme::Light,
                Color32::from_rgb(234, 241, 252),
                Color32::from_rgb(12, 94, 162),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let active = theme == settings.theme;
            let tile = part(r, i as f32 * w, w - 6.);
            let res = tap(ui, tile, ("theme", i), name, Some(active));
            if res.clicked() {
                settings.theme = theme;
            }
            let t = transition(ui, res.id.with("choice"), active, 0.18);
            let p = ui.painter();
            let chip = Rect::from_min_size(tile.min, vec2(tile.width(), 54.));
            p.rect_filled(chip, 15, bg);
            p.rect_stroke(
                chip,
                15,
                Stroke::new(1. + t, c.line.lerp_to_gamma(c.accent, t)),
                StrokeKind::Inside,
            );
            let at = chip.center();
            if theme == Theme::System {
                p.circle_stroke(at, 11., Stroke::new(1.6, fg));
                p.with_clip_rect(
                    p.clip_rect()
                        .intersect(Rect::from_min_max(chip.min, pos2(at.x, chip.bottom()))),
                )
                .circle_filled(at, 11., fg);
            } else {
                for (j, width) in [21., 14., 24.].into_iter().enumerate() {
                    p.rect_filled(
                        Rect::from_min_size(at + vec2(-12., -11. + j as f32 * 9.), vec2(width, 4.)),
                        2,
                        fg.gamma_multiply(if j == 2 { 1. } else { 0.46 }),
                    );
                }
            }
            p.text(
                tile.center_bottom() - vec2(0., 12.),
                Align2::CENTER_CENTER,
                name,
                medium(12.5),
                if active { c.accent } else { c.secondary },
            );
        }
    });
}

fn motion_choices(ui: &mut Ui, setting: &mut crate::settings::Intensity) {
    use crate::settings::Intensity;
    let c = colors();
    let r = row(ui, 48.);
    let w = r.width() / 3.;
    for (i, (name, mode)) in [
        ("Subtle", Intensity::Subtle),
        ("Standard", Intensity::Standard),
        ("Expressive", Intensity::Expressive),
    ]
    .into_iter()
    .enumerate()
    {
        let area = part(r, i as f32 * w, w);
        let active = *setting == mode;
        let res = tap(ui, area, name, name, Some(active));
        if res.clicked() {
            *setting = mode;
        }
        let t = transition(ui, res.id.with("choice"), active, 0.16);
        ui.painter().rect_filled(
            area.shrink2(vec2(2., 4.)),
            16,
            c.field.lerp_to_gamma(c.tint, t),
        );
        ui.painter().text(
            area.center(),
            Align2::CENTER_CENTER,
            name,
            medium(if w < 88. { 12. } else { 13. }),
            c.secondary.lerp_to_gamma(c.accent, t),
        );
    }
}

impl Rustube {
    pub(super) fn settings_page(&mut self, ui: &mut Ui) {
        let r = row(ui, 42.);
        text(ui.painter(), r, "Settings", bold(26.), colors().text);
        self.view
            .mark(ui.painter(), r.right_center() - vec2(17., 0.), 34.);
        ui.add_space(14.);
        appearance(ui, &mut self.settings);
        group(
            ui,
            "Motion & effects",
            "Transitions, glass and battery",
            Icon::Play,
            |ui| {
                toggle(
                    ui,
                    "Battery saver",
                    "Use simple surfaces and limit motion.",
                    &mut self.settings.battery_saver,
                );
                if self.view.device.state.saver {
                    label(
                        ui,
                        "Android battery saver is active.",
                        13.,
                        colors().secondary,
                    );
                }
                toggle(
                    ui,
                    "Liquid glass",
                    "Blur the content behind the dock on supported devices.",
                    &mut self.settings.glass,
                );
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
                        colors().secondary,
                    );
                } else if !self.settings.reduce_motion {
                    motion_choices(ui, &mut self.settings.intensity);
                    toggle(
                        ui,
                        "Launch animation",
                        "Show the logo on startup. Shared links skip it.",
                        &mut self.settings.launch_animation,
                    );
                    if self.settings.launch_animation {
                        ui.add_space(8.);
                        let bar = row(ui, 48.);
                        if button(
                            ui,
                            bar,
                            "Replay animation",
                            Some(Icon::Play),
                            colors().violet,
                            colors().audio,
                        ) {
                            self.view.launch = Some(Instant::now());
                            ui.ctx().request_repaint();
                        }
                    }
                }
            },
        );
        group(
            ui,
            "Default format",
            "Video quality and audio format",
            Icon::Film,
            |ui| {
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
                    colors().secondary,
                );
            },
        );
        group(
            ui,
            "Downloads",
            "Queue, previews and covers",
            Icon::Download,
            |ui| {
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
                    "Video preview",
                    "Fetch details from YouTube when you enter a video link.",
                    &mut self.settings.media_preview,
                );
                toggle(
                    ui,
                    "Save cover art",
                    "Fetch a small YouTube cover with new downloads when history is on.",
                    &mut self.settings.covers,
                );
            },
        );
        group(
            ui,
            "Notifications",
            "Progress and queue results",
            Icon::Queue,
            |ui| {
                toggle(
                    ui,
                    "Queue results",
                    "Show a summary when downloads finish or need attention.",
                    &mut self.settings.notify_results,
                );
                ui.add_space(10.);
                label(
                    ui,
                    "Downloads continue when you leave Rustube. Allow notifications to see progress and controls.",
                    13.,
                    colors().secondary,
                );
                ui.add_space(12.);
                let r = row(ui, 48.);
                if button(
                    ui,
                    r,
                    "Android notification settings",
                    None,
                    colors().field,
                    colors().accent,
                ) && self.android.notification_settings().is_err()
                {
                    self.notice = "Couldn’t open notification settings.".into();
                }
            },
        );
        group(
            ui,
            "Library",
            "History and home screen",
            Icon::Folder,
            |ui| {
                toggle(
                    ui,
                    "Start in Library",
                    "Shared links always open Home.",
                    &mut self.settings.start_in_library,
                );
                toggle(
                    ui,
                    "Show recent files",
                    "Display the last three downloads on Home.",
                    &mut self.settings.show_recent,
                );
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
                            colors().text,
                        );
                        ui.add_space(8.);
                        let r = row(ui, 48.);
                        let w = (r.width() - 8.) / 2.;
                        if button(
                            ui,
                            part(r, 0., w),
                            "Cancel",
                            None,
                            colors().field,
                            colors().text,
                        ) {
                            self.view.confirm_history = false;
                        }
                        if button(
                            ui,
                            part(r, w + 8., w),
                            "Clear history",
                            None,
                            colors().field,
                            colors().error,
                        ) {
                            self.history.clear();
                            covers::prune(&self.android, &self.history);
                            Self::persist_history(&self.android, &self.history);
                            self.view.files = FileList::default();
                            self.view.confirm_history = false;
                        }
                    } else {
                        let r = row(ui, 48.);
                        if button(
                            ui,
                            r,
                            "Clear history",
                            Some(Icon::Trash),
                            colors().field,
                            colors().error,
                        ) {
                            self.view.confirm_history = true;
                        }
                    }
                }
            },
        );
        group(ui, "App", "Version and updates", Icon::Settings, |ui| {
            #[cfg(feature = "github-updates")]
            if self.updater.production {
                toggle(
                    ui,
                    "Automatic updates",
                    "Check GitHub daily while open. Download updates over any network and open the Android installer.",
                    &mut self.settings.auto_update,
                );
                if self.settings.auto_update {
                    if !self.updater.message.is_empty() {
                        label(ui, self.updater.message, 13., colors().secondary);
                    }
                    self.update_banner(ui);
                }
            } else {
                label(
                    ui,
                    "Automatic installs are off for debug builds.",
                    13.,
                    colors().secondary,
                );
            }
            #[cfg(not(feature = "github-updates"))]
            label(
                ui,
                "F-Droid manages updates for this build.",
                14.,
                colors().accent,
            );
            ui.add_space(12.);
            label(
                ui,
                concat!("Rustube ", env!("CARGO_PKG_VERSION"), " · MIT"),
                14.,
                colors().text,
            );
            label(ui, "FFmpeg and LAME · LGPL", 13., colors().secondary);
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
                colors().tint,
                colors().accent,
            ) {
                self.updater.install(ui.ctx(), &self.android);
            }
            ui.add_space(8.);
        }
    }
}
