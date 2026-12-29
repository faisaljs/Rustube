use super::*;
use eframe::egui::{self, *};
mod art;
mod design;
mod files;
mod playlist;
mod queue;
mod screens;
pub use design::fonts;
use design::*;
use files::{FileList, Filter};
use screens::{Screen, formats};
use std::time::Instant;

#[derive(Default)]
pub(super) struct View {
    launch: Option<Instant>,
    logo: Option<TextureHandle>,
    direction: f32,
    screen: Screen,
    entered: Option<Instant>,
    scroll_top: bool,
    confirm_history: bool,
    expanded: bool,
    confirm_clear: bool,
    confirm_failures: bool,
    visible_failures: usize,
    files: FileList,
    success: Option<Instant>,
}
impl View {
    pub(super) fn new(settings: &Settings, android: &Android, ctx: &Context) -> Self {
        let logo = android
            .logo()
            .ok()
            .map(|image| ctx.load_texture("rustube-mark", image, TextureOptions::LINEAR));
        Self {
            logo,
            screen: if settings.start_in_library {
                Screen::Library
            } else {
                Screen::Download
            },
            launch: settings.launch_animation.then(Instant::now),
            ..Default::default()
        }
    }
    // The intro is purely visual. An incoming share or first touch skips it.
    fn intro(&mut self, ui: &Ui, motion: bool) -> f32 {
        let Some(start) = self.launch else { return 1. };
        let t = (start.elapsed().as_secs_f32() / 0.82).min(1.);
        if !motion || t >= 1. || ui.input(|i| i.pointer.any_down()) {
            self.launch = None;
            return 1.;
        }
        ui.ctx().request_repaint();
        t
    }

    pub(super) fn saved(&mut self) {
        self.success = Some(Instant::now());
    }
}
impl Rustube {
    fn header(&mut self, ui: &mut Ui) {
        let r = row(ui, 72.);
        let p = ui.painter();
        let center = r.left_center() + vec2(19., 0.);
        self.view.mark(p, center, 38.);
        p.text(
            r.left_center() + vec2(48., 0.),
            Align2::LEFT_CENTER,
            "Rustube",
            bold(27.),
            WHITE,
        );
        let star = part(r, r.width() - 48., 48.);
        p.circle_filled(star.center(), 21., SURFACE);
        if symbol(ui, star, "Open favorites", Icon::Star, LILAC) {
            self.view.files.select(Filter::Favorites);
            self.view.navigate(Screen::Library);
        }
    }
    fn is_mix(&self) -> bool {
        self.videos
            .playlist
            .as_deref()
            .is_some_and(youtube_extract::playlist::is_mix)
    }
    fn form(&mut self, ui: &mut Ui) {
        panel().show(ui, |ui| self.form_contents(ui));
    }
    fn form_contents(&mut self, ui: &mut Ui) {
        ui.set_min_width(ui.available_width());
        let ready = matches!(self.preview, Preview::Ready(..));
        let title = row(ui, if ready { 36. } else { 46. });
        let heading = if self.videos.explicit_playlist || !matches!(self.preview, Preview::Idle) {
            if self.is_mix() {
                "YouTube Mix".into()
            } else {
                "YouTube playlist".into()
            }
        } else {
            match self.videos.links.len() {
                0 => "New download".into(),
                1 => "YouTube video".into(),
                count => format!("{count} videos"),
            }
        };
        let title_font = bold(if title.width() < 285. { 19. } else { 21. });
        let title_width = ui
            .painter()
            .layout_no_wrap(heading.clone(), title_font.clone(), WHITE)
            .size()
            .x;
        if !ready {
            let illustration = Rect::from_min_max(
                title.min + vec2(title_width + 2., -10.),
                title.max + vec2(7., 9.),
            );
            let audio = transition(
                ui,
                Id::unique("sky-mode"),
                matches!(self.mode, Mode::Audio | Mode::M4a),
                0.42,
            );
            let rise = self.view.launch.map_or(1., |s| {
                ease_out(((s.elapsed().as_secs_f32() - 0.51) / 0.31).clamp(0., 1.))
            });
            art::horizon(ui.painter(), illustration, rise, audio);
        }
        text(ui.painter(), title, &heading, title_font, WHITE);
        if matches!(self.preview, Preview::Ready(..)) {
            let close =
                Rect::from_center_size(title.right_center() - vec2(14., 0.), vec2(48., 48.));
            if symbol(ui, close, "Close playlist", Icon::Close, MUTED) {
                self.preview = Preview::Idle;
                self.notice.clear();
            }
        } else {
            self.link_field(ui);
        }
        self.playlist_controls(ui);
        ui.add_space(12.);
        if self.videos.skipped && (!self.videos.links.is_empty() || self.videos.playlist.is_some())
        {
            label(
                ui,
                "Some links were skipped. Paste up to 50 videos and one playlist.",
                13.,
                MUTED,
            );
            ui.add_space(12.);
        }
        let before = self.mode;
        formats(ui, &mut self.mode);
        if before != self.mode {
            self.notice.clear();
        }
        ui.add_space(12.);
        let cta = row(ui, 56.);
        let preview = self.videos.explicit_playlist && matches!(self.preview, Preview::Idle);
        let loading = matches!(self.preview, Preview::Loading(_));
        let n = match self.preview {
            Preview::Ready(_, ref selected) => selected.iter().filter(|on| **on).count(),
            _ => self.videos.links.len(),
        };
        let disabled = loading || (matches!(self.preview, Preview::Ready(..)) && n == 0);
        let name = if preview {
            if self.is_mix() {
                "Preview Mix".into()
            } else {
                "Preview playlist".into()
            }
        } else if loading {
            "Loading…".into()
        } else if disabled {
            "Select videos".into()
        } else if self.jobs.current.is_some() || !self.jobs.waiting.is_empty() {
            if n > 1 {
                format!("Add {n} to queue")
            } else {
                "Add to queue".into()
            }
        } else if n > 1 {
            format!("Download {n} videos")
        } else if matches!(self.mode, Mode::Audio | Mode::M4a) {
            format!("Download {}", self.mode.label())
        } else {
            "Download video".into()
        };
        if disabled {
            ui.painter().rect_filled(cta, 28, BORDER);
            ui.painter().text(
                cta.center(),
                Align2::CENTER_CENTER,
                name,
                medium(16.),
                MUTED,
            );
        } else if button(
            ui,
            cta,
            &name,
            Some(if preview { Icon::List } else { Icon::Download }),
            if matches!(self.mode, Mode::Audio | Mode::M4a) {
                LILAC
            } else {
                PEACH
            },
            INK,
        ) {
            self.view.success = None;
            if preview {
                self.load_playlist(ui.ctx());
            } else {
                self.enqueue();
            }
        }
        if !self.notice.is_empty() {
            ui.add_space(12.);
            let r = row(ui, 48.);
            let note = part(r, 0., r.width() - 48.);
            let message = ui
                .painter()
                .layout(self.notice.clone(), body(14.), CORAL, note.width());
            let extra = message.size().y - note.height();
            ui.painter()
                .galley(note.min - vec2(0., extra.min(0.) * 0.5), message, CORAL);
            if symbol(
                ui,
                part(r, r.width() - 48., 48.),
                "Dismiss",
                Icon::Close,
                MUTED,
            ) {
                self.notice.clear();
            }
            ui.add_space(extra.max(0.));
        }
    }
    fn link_field(&mut self, ui: &mut Ui) {
        ui.add_space(10.);
        let field = row(ui, 56.);
        let empty = self.input.is_empty();
        let action = if empty { 84. } else { 48. };
        let edit = part(field, 38., field.width() - action - 44.);
        let id = Id::unique("link-input");
        let focused = ui.memory(|m| m.has_focus(id));
        let focus = transition(ui, id.with("focus"), focused, 0.18);
        let p = ui.painter();
        p.rect_filled(field, 18, FIELD);
        p.rect_stroke(
            field,
            18,
            Stroke::new(1. + focus, BORDER.lerp_to_gamma(PEACH, focus)),
            StrokeKind::Inside,
        );
        icon(
            p,
            field.left_center() + vec2(20., 0.),
            20.,
            Icon::Link,
            MUTED.lerp_to_gamma(PEACH, focus),
        );
        let response = ui.place(
            edit,
            TextEdit::singleline(&mut self.input)
                .id(id)
                .hint_text(RichText::new("YouTube link").font(body(15.)).color(MUTED))
                .frame(egui::Frame::NONE)
                .font(body(15.))
                .text_color(WHITE)
                .align(Align2::LEFT_CENTER)
                .char_limit(65536),
        );
        if response.changed() {
            self.preview = Preview::Idle;
            self.videos = VideoLinks::parse(&self.input);
            self.notice.clear();
        }
        let end = part(field, field.width() - action, action);
        if empty {
            let paste = tap(ui, end, "paste", "Paste from clipboard", None);
            let p = ui.painter();
            let press = transition(
                ui,
                paste.id.with("press"),
                paste.is_pointer_button_down_on(),
                0.09,
            );
            let area = end.shrink2(vec2(5., 7.)).shrink(1.8 * press);
            p.rect_filled(
                area,
                14,
                if paste.is_pointer_button_down_on() {
                    BORDER
                } else {
                    SELECTED
                },
            );
            icon(
                p,
                area.left_center() + vec2(15., 0.),
                16.,
                Icon::Copy,
                PEACH,
            );
            p.text(
                area.left_center() + vec2(28., 0.),
                Align2::LEFT_CENTER,
                "Paste",
                medium(14.),
                PEACH,
            );
            if paste.clicked() {
                self.import_links(&self.android.paste().unwrap_or_default());
            }
        } else if symbol(ui, end, "Clear links", Icon::Close, MUTED) {
            self.preview = Preview::Idle;
            self.input.clear();
            self.videos = VideoLinks::default();
            self.notice.clear();
        }
    }
}
fn progress(ui: &Ui, bar: Rect, fraction: f32, id: Id) {
    let p = ui.painter();
    p.rect_filled(bar, 3, BORDER);
    if fraction > 0. {
        let value = tween(ui, id, fraction.clamp(0., 1.), 0.17);
        p.rect_filled(part(bar, 0., bar.width() * value), 3, PEACH);
    } else if ui.style().animation_time > 0. && ui.is_rect_visible(bar) {
        let t = ui.input(|i| i.time as f32);
        let position = 0.5 - 0.5 * (t * 4.).cos();
        p.rect_filled(
            part(bar, position * bar.width() * 0.72, bar.width() * 0.28),
            3,
            PEACH,
        );
        ui.ctx().request_repaint();
    }
}

impl eframe::App for Rustube {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.receive_share();
        self.poll_playlist();
        self.poll_cover();
        self.update();
        if self.jobs.current.is_some() || self.jobs.runnable() {
            ui.ctx().request_repaint_after(Duration::from_millis(300));
        }
        let saved_settings = self.settings.clone();
        #[cfg(feature = "github-updates")]
        self.updater.tick(
            ui.ctx(),
            &self.android,
            self.settings.auto_update,
            self.jobs.current.is_none()
                && self.input.is_empty()
                && self.jobs.waiting.is_empty()
                && ui.input(|i| i.focused),
        );
        if ui.input(|i| i.key_pressed(Key::Escape)) && self.view.screen != Screen::Download {
            self.view.show_download();
        }
        ui.painter().rect_filled(ui.max_rect(), 0, BG);
        ui.visuals_mut().override_text_color = Some(WHITE);
        ui.visuals_mut().selection.bg_fill = SELECTED;
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let motion = !self.settings.reduce_motion && self.system_motion;
        ui.style_mut().animation_time = if motion { 0.16 } else { 0. };
        let full = ui.max_rect();
        let intro = self.view.intro(ui, motion);
        let compact = full.height() < 510.;
        let rail = full.width() >= 600. && full.height() >= 280.;
        if rail || !compact || !ui.ctx().egui_wants_keyboard_input() {
            self.view.navigation(ui, rail, self.jobs.count());
        }
        let available = ui.available_rect_before_wrap();
        let margin = ((available.width()
            - if self.view.screen == Screen::Library {
                760.
            } else {
                540.
            })
            / 2.)
            .max(if available.width() < 338. { 12. } else { 16. });
        self.feedback(ui, margin);
        let screen = self.view.screen;
        let mut scroll = ScrollArea::vertical()
            .id_salt(screen)
            .auto_shrink([false, false]);
        if std::mem::take(&mut self.view.scroll_top) {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        // Keep scrolling content clear of Android's transparent status bar.
        ui.add_space(26.);
        scroll.show(ui, |ui| {
            let mut area = ui.max_rect();
            area.min.x += margin;
            area.max.x -= margin;
            let enter = if let Some(start) = self.view.entered
                && motion
            {
                let t = (start.elapsed().as_secs_f32() / 0.28).min(1.);
                if t < 1. {
                    ui.ctx().request_repaint();
                } else {
                    self.view.entered = None;
                }
                ease_out(t)
            } else {
                1.
            };
            let rise = ease_out(((intro - 0.65) / 0.35).clamp(0., 1.));
            area = area.translate(vec2(
                self.view.direction * 22. * (1. - enter),
                16. * (1. - rise) + 6. * (1. - enter),
            ));
            ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
                ui.set_min_width(ui.available_width());
                ui.multiply_opacity((0.45 + 0.55 * enter) * rise);
                match screen {
                    Screen::Download => {
                        self.header(ui);
                        #[cfg(feature = "github-updates")]
                        self.update_banner(ui);
                        self.form(ui);
                        self.queue_summary(ui);
                        if self.settings.show_recent {
                            self.files(ui, true);
                        }
                    }
                    Screen::Queue => self.queue(ui),
                    Screen::Library => {
                        ui.add_space(10.);
                        self.files(ui, false);
                    }
                    Screen::Settings => {
                        ui.add_space(18.);
                        self.settings_page(ui);
                    }
                }
                ui.add_space(28.);
            });
        });
        if intro < 1. {
            self.view.launch_art(ui, full, intro);
        }
        if self.settings != saved_settings && self.settings.save(&self.android).is_err() {
            self.notice = "Couldn’t save your settings.".into();
        }
    }
}
