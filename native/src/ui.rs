use super::*;
use eframe::egui::{self, *};
mod art;
mod design;
mod files;
mod glass;
mod motion;
mod navigation;
mod physics;
mod playlist;
mod queue;
mod screens;
mod theme;
mod typography;
pub(crate) use glass::configure as configure_renderer;
mod dashboard;
mod device;
mod gestures;
mod media;
use design::*;
use files::{FileList, Filter};
use motion::*;
use screens::{Screen, formats};
use std::time::Instant;
use theme::colors;
pub use typography::fonts;
use typography::*;

#[derive(Default)]
pub(super) struct View {
    launch: Option<Instant>,
    first_frame: bool,
    theme: Option<theme::ThemeFade>,
    device: device::Monitor,
    glass: Option<glass::Glass>,
    conserve: bool,
    media: media::Media,

    exit: Option<(Screen, Instant, f32)>,
    budget: glass::Budget,
    footer: f32,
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
            first_frame: true,
            ..Default::default()
        }
    }
    // The intro is purely visual. An incoming share or first touch skips it.
    fn intro(&mut self, ui: &Ui, motion: bool) -> f32 {
        // NativeActivity can draw before Android grants focus. Keep the mark
        // stationary until the first foreground frame, without a repaint loop.
        if self.first_frame {
            if !ui.input(|i| i.focused) {
                return if self.launch.is_some() { 0. } else { 1. };
            }
            self.first_frame = false;
            if self.launch.is_some() {
                self.launch = Some(Instant::now());
            }
        }
        let Some(start) = self.launch else { return 1. };
        let t = (start.elapsed().as_secs_f32() / 0.68).min(1.);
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
            colors().text,
        );
        let status = transition(ui, Id::unique("island"), self.jobs.current.is_some(), 0.32);
        let star = part(r, r.width() - 48., 48.);
        if status > 0. && r.width() > 288. {
            let w = (r.width() - 218.).clamp(70., 106.);
            let slot = part(r, r.width() - w - 54., w).shrink2(vec2(0., 12.));
            let capsule = Rect::from_center_size(slot.center(), vec2(lerp(32. ..=w, status), 34.));
            p.rect_filled(capsule, 17, colors().tint.gamma_multiply(status));
            if let Some(job) = &self.jobs.current {
                let label = if job.fraction > 0. {
                    format!("{}%", (job.fraction * 100.).floor() as u32)
                } else {
                    "Active".into()
                };
                icon(
                    p,
                    capsule.left_center() + vec2(15., 0.),
                    15.,
                    Icon::Download,
                    colors().accent.gamma_multiply(status),
                );
                if status > 0.6 {
                    p.text(
                        capsule.center() + vec2(9., 0.),
                        Align2::CENTER_CENTER,
                        label,
                        medium(12.),
                        colors().accent.gamma_multiply(status),
                    );
                }
                if tap(ui, slot, "status", "Show active download", None).clicked() {
                    self.view.navigate(Screen::Queue);
                }
            }
        }
        p.circle_filled(star.center(), 21., colors().surface);
        if symbol(ui, star, "Open favorites", Icon::Star, colors().audio) {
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
        let empty = self.input.is_empty() && matches!(self.preview, Preview::Idle);
        panel().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if empty {
                self.welcome(ui);
            } else {
                self.form_contents(ui);
            }
            self.message(ui);
        });
        if empty && self.input.is_empty() {
            self.dashboard(ui);
        }
    }
    fn form_contents(&mut self, ui: &mut Ui) {
        let ready = matches!(self.preview, Preview::Ready(..));
        let title = row(ui, if ready { 48. } else { 34. });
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
        text(ui.painter(), title, &heading, title_font, colors().text);
        if matches!(self.preview, Preview::Ready(..)) {
            let close =
                Rect::from_center_size(title.right_center() - vec2(14., 0.), vec2(48., 48.));
            if symbol(ui, close, "Close playlist", Icon::Close, colors().secondary) {
                self.preview = Preview::Idle;
                self.notice.clear();
            }
        } else {
            self.link_field(ui);
            if self.settings.media_preview
                && self.videos.links.len() == 1
                && matches!(self.preview, Preview::Idle)
                && !self.videos.explicit_playlist
            {
                self.view.media.show(ui, self.mode);
            }
        }
        self.playlist_controls(ui);
        ui.add_space(12.);
        if self.videos.skipped && (!self.videos.links.is_empty() || self.videos.playlist.is_some())
        {
            label(
                ui,
                "Some links were skipped. Paste up to 50 videos and one playlist.",
                13.,
                colors().secondary,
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
        let mut name = if preview {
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
        if !disabled
            && !preview
            && n == 1
            && cta.width() > 260.
            && let Some(size) = self.view.media.estimate(self.mode)
        {
            name.push_str(&format!("  ·  {size}"));
        }
        if disabled {
            ui.painter().rect_filled(cta, 28, colors().line);
            ui.painter().text(
                cta.center(),
                Align2::CENTER_CENTER,
                name,
                medium(16.),
                colors().secondary,
            );
        } else if button(
            ui,
            cta,
            &name,
            Some(if preview { Icon::List } else { Icon::Download }),
            if matches!(self.mode, Mode::Audio | Mode::M4a) {
                colors().audio
            } else {
                colors().accent
            },
            colors().on_accent,
        ) {
            self.view.success = None;
            if preview {
                self.load_playlist(ui.ctx());
            } else {
                self.enqueue();
            }
        }
    }
    fn message(&mut self, ui: &mut Ui) {
        if !self.notice.is_empty() {
            ui.add_space(12.);
            let r = row(ui, 48.);
            let note = part(r, 0., r.width() - 48.);
            let message =
                ui.painter()
                    .layout(self.notice.clone(), body(14.), colors().error, note.width());
            let extra = message.size().y - note.height();
            ui.painter().galley(
                note.min - vec2(0., extra.min(0.) * 0.5),
                message,
                colors().error,
            );
            if symbol(
                ui,
                part(r, r.width() - 48., 48.),
                "Dismiss",
                Icon::Close,
                colors().secondary,
            ) {
                self.notice.clear();
            }
            ui.add_space(extra.max(0.));
        }
    }
    fn link_field(&mut self, ui: &mut Ui) {
        ui.add_space(10.);
        let id = Id::unique("link-input");
        let focused = ui.memory(|m| m.has_focus(id));
        let focus = transition(ui, id.with("focus"), focused, 0.22);
        let field = row(ui, 56. + focus * 12.);
        let empty = self.input.is_empty();
        let action = if empty { 4. } else { 48. };
        let edit = part(field, 38., field.width() - action - 44.);

        let p = ui.painter();
        p.rect_filled(field, 18, colors().field);
        p.rect_stroke(
            field,
            18,
            Stroke::new(
                1. + focus,
                colors().line.lerp_to_gamma(colors().accent, focus),
            ),
            StrokeKind::Inside,
        );
        icon(
            p,
            field.left_center() + vec2(20., 0.),
            20.,
            Icon::Link,
            colors().secondary.lerp_to_gamma(colors().accent, focus),
        );
        let response = ui.place(
            edit,
            TextEdit::singleline(&mut self.input)
                .id(id)
                .hint_text(
                    RichText::new("Enter a YouTube link")
                        .font(body(15.))
                        .color(colors().secondary),
                )
                .frame(egui::Frame::NONE)
                .font(body(15.))
                .text_color(colors().text)
                .align(Align2::LEFT_CENTER)
                .min_size(vec2(0., 48.))
                .char_limit(65536),
        );
        if response.changed() {
            self.view.media = Default::default();
            self.preview = Preview::Idle;
            self.videos = VideoLinks::parse(&self.input);
            self.notice.clear();
        }
        let end = part(field, field.width() - action, action);
        if !empty && symbol(ui, end, "Clear links", Icon::Close, colors().secondary) {
            self.preview = Preview::Idle;
            self.input.clear();
            self.videos = VideoLinks::default();
            self.notice.clear();
        }
    }
}
fn progress(ui: &Ui, bar: Rect, fraction: f32, id: Id) {
    let p = ui.painter();
    if !ui.is_rect_visible(bar) {
        return;
    }
    p.rect_filled(bar, 5, colors().raised);
    if fraction > 0. {
        let value = tween(ui, id, fraction, 0.19).min(fraction).clamp(0., 1.);
        let fill = part(bar, 0., bar.width() * value);
        p.rect_filled(fill, 5, colors().accent);
        if fill.width() > bar.height() * 2. && strength(ui) > 0. {
            let r = bar.height() * 0.5;
            let end = fill.right_center() - vec2(r, 0.);
            let stretch = (fraction - value) * 35.;
            art::bridge(p, end - vec2(stretch.min(3. * r), 0.), end, r, colors().sky);
        }
    } else if strength(ui) > 0.5 {
        let t = ui.input(|i| (i.time % 4.) as f32) * std::f32::consts::PI;
        let x = bar.width() - bar.height();
        let point = |phase: f32| {
            bar.left_center() + vec2(bar.height() / 2. + (0.5 - 0.48 * (t + phase).cos()) * x, 0.)
        };
        let a = point(-0.26);
        let b = point(0.26);
        p.rect_filled(
            Rect::from_two_pos(a, b).expand(bar.height() * 0.5),
            5,
            colors().accent,
        );
        ui.ctx().request_repaint();
    }
}

impl eframe::App for Rustube {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let focused = ui.input(|i| i.focused);
        self.view.device.update(
            ui,
            &self.android,
            self.settings.theme,
            &mut self.system_motion,
        );
        let device = self.view.device.state;
        self.view.conserve = self.settings.battery_saver || device.saver;
        let use_glass =
            self.settings.glass && !self.view.conserve && self.view.budget.available(ui, focused);
        let motion = focused && self.system_motion && !self.settings.reduce_motion;
        ui.style_mut().animation_time = if !motion {
            0.
        } else if self.view.conserve {
            0.07
        } else {
            0.16 * intensity(self.settings.intensity)
        };
        theme::ThemeFade::apply(
            &mut self.view.theme,
            ui,
            theme::resolve(self.settings.theme, device.night),
        );
        self.receive_share();
        let single = self.settings.media_preview
            && self.videos.links.len() == 1
            && !self.videos.explicit_playlist
            && matches!(self.preview, Preview::Idle);
        let link = single.then(|| self.videos.links[0].as_str());
        self.view.media.update(ui.ctx(), link, self.settings.covers);
        self.poll_playlist();
        self.poll_cover();
        self.update();
        if focused && (self.jobs.current.is_some() || self.jobs.runnable()) {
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
        ui.painter()
            .rect_filled(ui.max_rect(), 0, colors().background);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let full = ui.max_rect();
        let intro = self.view.intro(ui, motion);
        let [left, top, right, bottom] = device.insets;
        let safe = Rect::from_min_max(
            full.min + vec2(left, top.max(4.)),
            full.max - vec2(right, bottom.min(full.height() * 0.7)),
        );
        let rail = safe.width() >= 600. && safe.height() >= 244.;
        let hide = bottom > 96. || safe.height() < 210.;
        self.view.footer = if rail || hide { 0. } else { 88. };
        let dock = if rail {
            Rect::from_center_size(
                safe.left_center() + vec2(46., 0.),
                vec2(72., (safe.height() - 32.).min(344.)),
            )
        } else {
            Rect::from_center_size(
                safe.center_bottom() - vec2(0., 44.),
                vec2((safe.width() - 28.).clamp(204., 460.), 68.),
            )
        };
        let scene = self.view.scene(ui, rail);
        let mut available = safe;
        if rail && !hide {
            available.min.x += 92.;
        }
        ui.scope_builder(UiBuilder::new().max_rect(available), |ui| {
            ui.set_clip_rect(available);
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
            ui.add_space(2.);
            scroll.show(ui, |ui| {
                let mut area = ui.max_rect();
                area.min.x += margin;
                area.max.x -= margin;
                let rise = ease_out(((intro - 0.65) / 0.35).clamp(0., 1.));
                area = area.translate(scene.offset + vec2(0., 16. * (1. - rise)));
                let first = ui.ctx().graphics_mut(|g| g.entry(ui.layer_id()).next_idx());
                ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.multiply_opacity(scene.opacity * rise);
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
                    ui.add_space(20. + self.view.footer);
                });
                if scene.scale != 1. {
                    let translation = available.center().to_vec2() * (1. - scene.scale);
                    let transform = emath::TSTransform::new(translation, scene.scale);
                    ui.ctx().graphics_mut(|g| {
                        let list = g.entry(ui.layer_id());
                        list.transform_range(first, list.next_idx(), transform);
                    });
                }
            });
        });
        if !hide && intro >= 0.65 {
            self.view
                .navigation(ui, frame, dock, rail, self.jobs.count(), use_glass);
        }
        if intro < 1. {
            self.view.launch_art(ui, full, intro);
        }
        if self.settings != saved_settings {
            ui.ctx().request_repaint();
        }
        if self.settings != saved_settings && self.settings.save(&self.android).is_err() {
            self.notice = "Couldn’t save your settings.".into();
        }
    }
}
