use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) enum Screen {
    #[default]
    Download,
    Library,
    Settings,
}

impl View {
    pub(crate) fn show_download(&mut self) {
        self.navigate(Screen::Download);
        self.scroll_top = true;
        self.expanded = false;
    }
    pub(super) fn navigate(&mut self, to: Screen) {
        self.screen = to;
        self.entered = Some(Instant::now());
        self.confirm_history = false;
        self.confirm_clear = false;
    }

    pub(super) fn navigation(&mut self, ui: &mut Ui, margin: f32, active: usize) {
        Panel::bottom("navigation")
            .exact_size(92.)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(SURFACE))
            .show(ui, |ui| {
                ui.painter().hline(
                    ui.max_rect().x_range(),
                    ui.max_rect().top(),
                    Stroke::new(1., BORDER),
                );
                ui.add_space(4.);
                let r = row(ui, 62.).shrink2(vec2(margin, 0.));
                let options = [
                    (Screen::Download, "Download", Icon::Download),
                    (Screen::Library, "Library", Icon::Folder),
                    (Screen::Settings, "Settings", Icon::Settings),
                ];
                let w = r.width() / 3.;
                let index = options.iter().position(|x| x.0 == self.screen).unwrap_or(0);
                let slide = tween(ui, Id::unique("nav-selection"), index as f32, 0.19);
                let center = pos2(r.left() + w * (slide + 0.5), r.top() + 19.);
                ui.painter().rect_filled(
                    Rect::from_center_size(center, vec2(w.min(64.), 32.)),
                    16,
                    SELECTED,
                );
                for (i, (target, title, glyph)) in options.into_iter().enumerate() {
                    let area = part(r, w * i as f32, w);
                    let on = self.screen == target;
                    let res = tap(ui, area, ("nav", i), title, Some(on));
                    let p = ui.painter();
                    let fg = if on { MINT } else { MUTED };
                    let c = area.center_top() + vec2(0., 19.);
                    icon(p, c, 21., glyph, fg);
                    if i == 0 && active > 0 {
                        p.circle_filled(c + vec2(16., -7.), 3., MINT);
                    }
                    p.text(
                        area.center_bottom() - vec2(0., 13.),
                        Align2::CENTER_CENTER,
                        title,
                        medium(13.),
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
    let t = tween(ui, ui.scope_id().with("kind"), audio as u8 as f32, 0.17);
    let p = ui.painter();
    p.rect_filled(r, 14, FIELD);
    let thumb = part(r, t * w, w).shrink(3.);
    p.rect_filled(
        thumb,
        11,
        if audio {
            Color32::from_rgb(54, 44, 85)
        } else {
            SELECTED
        },
    );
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
            MINT
        };
        let g = p.layout_no_wrap(title.into(), medium(15.), fg);
        let center = area.center();
        icon(p, center - vec2(g.size().x * 0.5 + 4., 0.), 20., glyph, fg);
        p.galley(center + vec2(13., 0.) - g.size() * 0.5, g, fg);
        if tap(ui, area, ("kind", i), title, Some(on)).clicked() && !on {
            *selected = mode;
        }
    }
    ui.add_space(8.);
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
        let t = tween(ui, res.id.with("choice"), active as u8 as f32, 0.12);
        let accent = if audio { LILAC } else { MINT };
        let selected_color = if audio {
            Color32::from_rgb(54, 44, 85)
        } else {
            SELECTED
        };
        p.rect_filled(r, 12, FIELD.lerp_to_gamma(selected_color, t));
        p.rect_stroke(
            r,
            12,
            Stroke::new(1., BORDER.lerp_to_gamma(accent, t)),
            StrokeKind::Inside,
        );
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

fn heading(ui: &mut Ui, title: &str) {
    ui.add_space(20.);
    let r = row(ui, 32.);
    text(ui.painter(), r, title, bold(18.), WHITE);
    ui.add_space(6.);
}

impl Rustube {
    pub(super) fn settings_page(&mut self, ui: &mut Ui) {
        let r = row(ui, 42.);
        text(ui.painter(), r, "Settings", bold(28.), WHITE);
        heading(ui, "Default format");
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
        heading(ui, "Downloads");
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
                "Save history",
                "Keep the last 100 downloads in your library.",
                &mut self.settings.keep_history,
            );
            if !self.history.is_empty() {
                ui.add_space(10.);
                if self.view.confirm_history {
                    label(
                        ui,
                        "Clear the library? Your files will stay on this device.",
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
        heading(ui, "App");
        panel().show(ui,|ui|{
            toggle(ui,"Reduce motion","Turn off transitions and progress animations.",&mut self.settings.reduce_motion);
            #[cfg(feature="github-updates")]
            if self.updater.production {
                toggle(ui,"Automatic updates","Check GitHub daily while open. Download updates over any network and open the Android installer.",&mut self.settings.auto_update);
                if self.settings.auto_update {
                    if !self.updater.message.is_empty(){ label(ui,self.updater.message,13.,MUTED); }
                    self.update_banner(ui);
                }
            } else {label(ui,"Automatic installs are off for debug builds.",13.,MUTED);}
            #[cfg(not(feature="github-updates"))]
            label(ui,"F-Droid manages updates for this build.",14.,MINT);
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
                MINT,
            ) {
                self.updater.install(ui.ctx(), &self.android);
            }
            ui.add_space(8.);
        }
    }
}
