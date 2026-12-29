use super::*;
use eframe::egui::{self, *};
mod design;
mod files;
mod playlist;
mod screens;
pub use design::fonts;
use design::*;
use files::{FileList, Filter};
use screens::{Screen, formats};
use std::time::Instant;

#[derive(Default)]
pub(super) struct View {
    art: Option<TextureHandle>,
    screen: Screen,
    entered: Option<Instant>,
    scroll_top: bool,
    confirm_history: bool,
    expanded: bool,
    confirm_clear: bool,
    files: FileList,
    success: Option<Instant>,
}
impl View {
    pub(super) fn saved(&mut self) {
        self.success = Some(Instant::now());
        self.files.filter = Filter::All;
    }
}
impl Rustube {
    fn header(&mut self, ui: &mut Ui, full: Rect, compact: bool) {
        let r = row(ui, if compact { 68. } else { 104. });
        let p = ui.painter();
        if self.view.art.is_none()
            && let Ok(img) = image::load_from_memory(include_bytes!("../flight.png"))
        {
            let rgba = img.to_rgba8();
            self.view.art = Some(ui.ctx().load_texture(
                "flight",
                ColorImage::from_rgba_unmultiplied(
                    [rgba.width() as usize, rgba.height() as usize],
                    &rgba,
                ),
                TextureOptions::LINEAR,
            ));
        }
        let canvas = Rect::from_min_max(
            pos2(full.left(), r.top()),
            pos2(full.right(), r.bottom() + 55.),
        );
        if let Some(tex) = &self.view.art {
            let w = if compact {
                280.
            } else {
                (full.width() * 1.13).clamp(335., 550.)
            };
            let center = pos2(r.right() - r.width() * 0.21, r.top() + r.height() * 0.72);
            let image = Rect::from_center_size(center, vec2(w, w * 304. / 720.));
            let paint = p.with_clip_rect(canvas.intersect(ui.clip_rect()));
            paint.image(
                tex.id(),
                image,
                Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                WHITE,
            );
            let left = image.left().max(canvas.left());
            let edge = center.x - 0.06 * w;
            fade(
                &paint,
                Rect::from_min_max(pos2(left, canvas.top()), pos2(edge, canvas.bottom())),
                BG,
                Color32::TRANSPARENT,
                false,
            );
            fade(
                &paint,
                Rect::from_min_max(
                    pos2(left, image.top()),
                    pos2(image.right(), image.top() + 0.22 * image.height()),
                ),
                BG,
                Color32::TRANSPARENT,
                true,
            );
            fade(
                &paint,
                Rect::from_min_max(pos2(left, image.center().y), image.max),
                Color32::TRANSPARENT,
                BG,
                true,
            );
            if image.right() < canvas.right() {
                fade(
                    &paint,
                    Rect::from_min_max(
                        pos2(image.right() - 75., canvas.top()),
                        pos2(image.right(), canvas.bottom()),
                    ),
                    Color32::TRANSPARENT,
                    BG,
                    false,
                );
            }
        }
        let y = r.top() + if compact { 32. } else { 42. };
        let mark = Rect::from_center_size(pos2(r.left() + 17., y), vec2(34., 34.));
        p.rect_filled(mark, 10, MINT);
        let pt = |x, y| mark.min + vec2(x, y);
        p.add(Shape::convex_polygon(
            vec![pt(9., 7.), pt(27., 12.), pt(9., 21.)],
            INK,
            Stroke::NONE,
        ));
        p.add(Shape::line(
            vec![pt(10., 24.), pt(17., 28.), pt(25., 21.)],
            Stroke::new(3., INK),
        ));
        p.text(
            pos2(mark.right() + 10., y),
            Align2::LEFT_CENTER,
            "Rustube",
            bold(27.),
            WHITE,
        );
        if !compact {
            p.text(
                pos2(r.left() + 1., y + 34.),
                Align2::LEFT_CENTER,
                "YouTube downloader",
                medium(14.),
                Color32::from_rgb(190, 211, 223),
            );
        }
    }
    fn form(&mut self, ui: &mut Ui) {
        panel().show(ui, |ui| self.form_contents(ui));
    }
    fn form_contents(&mut self, ui: &mut Ui) {
        ui.set_min_width(ui.available_width());
        let title = row(ui, 32.);
        let heading = if self.videos.explicit_playlist || !matches!(self.preview, Preview::Idle) {
            "YouTube playlist".into()
        } else {
            match self.videos.links.len() {
                0 => "New download".into(),
                1 => "YouTube video".into(),
                count => format!("{count} videos"),
            }
        };
        text(ui.painter(), title, &heading, bold(20.), WHITE);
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
        ui.add_space(16.);
        let cta = row(ui, 54.);
        let preview = self.videos.explicit_playlist && matches!(self.preview, Preview::Idle);
        let loading = matches!(self.preview, Preview::Loading(_));
        let n = match self.preview {
            Preview::Ready(_, ref selected) => selected.iter().filter(|on| **on).count(),
            _ => self.videos.links.len(),
        };
        let disabled = loading || (matches!(self.preview, Preview::Ready(..)) && n == 0);
        let name = if preview {
            "Preview playlist".into()
        } else if loading {
            "Loading…".into()
        } else if disabled {
            "Select videos".into()
        } else if self.current.is_some() || self.paused {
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
            ui.painter().rect_filled(cta, 15, BORDER);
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
            MINT,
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
        ui.add_space(12.);
        let field = row(ui, 54.);
        let empty = self.input.is_empty();
        let action = if empty { 84. } else { 48. };
        let edit = part(field, 38., field.width() - action - 44.);
        let id = Id::unique("link-input");
        let focused = ui.memory(|m| m.has_focus(id));
        let p = ui.painter();
        p.rect_filled(field, 14, FIELD);
        p.rect_stroke(
            field,
            14,
            Stroke::new(1., if focused { MINT } else { BORDER }),
            StrokeKind::Inside,
        );
        icon(
            p,
            field.left_center() + vec2(20., 0.),
            20.,
            Icon::Link,
            MUTED,
        );
        let response = ui.place(
            edit,
            TextEdit::singleline(&mut self.input)
                .id(id)
                .hint_text(
                    RichText::new("Video or playlist")
                        .font(body(15.))
                        .color(MUTED),
                )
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
            let area = end.shrink2(vec2(5., 7.));
            p.rect_filled(
                area,
                10,
                if paste.is_pointer_button_down_on() {
                    BORDER
                } else {
                    SELECTED
                },
            );
            icon(p, area.left_center() + vec2(15., 0.), 16., Icon::Copy, MINT);
            p.text(
                area.left_center() + vec2(28., 0.),
                Align2::LEFT_CENTER,
                "Paste",
                medium(14.),
                MINT,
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
    fn queue(&mut self, ui: &mut Ui) {
        if self.current.is_none() && self.queue.is_empty() {
            self.view.confirm_clear = false;
            return;
        }
        ui.add_space(14.);
        panel().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if let Some(job) = &self.current {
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
                        MINT,
                    );
                }
                if !saving
                    && symbol(
                        ui,
                        part(r, r.width() - 48., 48.),
                        "Cancel download",
                        Icon::Close,
                        MUTED,
                    )
                {
                    job.cancel.store(true, Ordering::Relaxed);
                    self.queue_changed = true;
                }
                let bar = row(ui, 6.);
                progress(ui, bar, job.fraction, Id::unique(("progress", &job.link)));
                ui.add_space(10.);
                label(ui, &job.stage, 14., MUTED);
            }
            if self.queue.is_empty() {
                self.view.confirm_clear = false;
                return;
            }
            if self.current.is_some() {
                ui.add_space(16.);
            }
            let r = row(ui, 48.);
            text(
                ui.painter(),
                part(r, 0., r.width() - 152.),
                &format!("{} waiting", self.queue.len()),
                medium(15.),
                WHITE,
            );
            if button(
                ui,
                part(r, r.width() - 151., 103.),
                if self.paused { "Start" } else { "Hold" },
                Some(if self.paused { Icon::Play } else { Icon::Pause }),
                SELECTED,
                MINT,
            ) {
                self.paused = !self.paused;
                self.queue_changed = true;
                self.start();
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
                    self.queue.clear();
                    self.paused = false;
                    self.queue_changed = true;
                    self.view.confirm_clear = false;
                }
            }
            if self.paused {
                ui.add_space(6.);
                label(
                    ui,
                    "On hold. Interrupted files restart from the beginning.",
                    14.,
                    MUTED,
                );
            }
            let mut remove = None;
            let limit = if self.view.expanded { usize::MAX } else { 3 };
            for (i, (link, mode)) in self.queue.iter().take(limit).enumerate() {
                let r = row(ui, 58.);
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let width = r.width() - 48.;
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
                            part(r, width, 48.),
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
            if self.queue.len() > 3 {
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
            if let Some(i) = remove {
                self.queue.remove(i);
                self.queue_changed = true;
                if self.queue.is_empty() {
                    self.paused = false;
                    self.view.confirm_clear = false;
                }
            }
        });
    }
}
fn progress(ui: &Ui, bar: Rect, fraction: f32, id: Id) {
    let p = ui.painter();
    p.rect_filled(bar, 3, BORDER);
    if fraction > 0. {
        let value = tween(ui, id, fraction.clamp(0., 1.), 0.17);
        p.rect_filled(part(bar, 0., bar.width() * value), 3, MINT);
    } else if ui.style().animation_time > 0. && ui.is_rect_visible(bar) {
        let t = ui.input(|i| i.time as f32);
        let position = 0.5 - 0.5 * (t * 4.).cos();
        p.rect_filled(
            part(bar, position * bar.width() * 0.72, bar.width() * 0.28),
            3,
            MINT,
        );
        ui.ctx().request_repaint();
    }
}

impl eframe::App for Rustube {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.receive_share();
        self.poll_playlist();
        self.update();
        if self.current.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(140));
        }
        let saved_settings = self.settings.clone();
        #[cfg(feature = "github-updates")]
        self.updater.tick(
            ui.ctx(),
            &self.android,
            self.settings.auto_update,
            self.current.is_none()
                && self.input.is_empty()
                && self.queue.is_empty()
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
        let margin = ((full.width() - 530.) / 2.).max(if full.width() < 338. { 12. } else { 18. });
        let compact = full.height() < 510.;
        if !compact || !ui.ctx().egui_wants_keyboard_input() {
            self.view.navigation(
                ui,
                margin,
                self.queue.len() + usize::from(self.current.is_some()),
            );
        }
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
            ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
                ui.set_min_width(ui.available_width());
                if let Some(start) = self.view.entered
                    && motion
                {
                    let t = (start.elapsed().as_secs_f32() / 0.20).min(1.);
                    let remaining = (1. - t).powi(3);
                    ui.multiply_opacity(1. - 0.6 * remaining);
                    ui.add_space(10. * remaining);
                    if t < 1. {
                        ui.ctx().request_repaint();
                    } else {
                        self.view.entered = None;
                    }
                }
                match screen {
                    Screen::Download => {
                        self.header(
                            ui,
                            full,
                            compact || matches!(self.preview, Preview::Ready(..)),
                        );
                        #[cfg(feature = "github-updates")]
                        self.update_banner(ui);
                        self.form(ui);
                        self.queue(ui);
                        self.files(ui, true);
                    }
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
        self.persist_queue();
        if self.settings != saved_settings && self.settings.save(&self.android).is_err() {
            self.notice = "Couldn’t save your settings.".into();
        }
    }
}
