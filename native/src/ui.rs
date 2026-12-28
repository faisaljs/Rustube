use super::*;
use eframe::egui::{self, *};
mod design;
mod files;
pub use design::fonts;
use design::*;
use files::{FileList, Filter};
use std::time::Instant;

#[derive(Default)]
pub(super) struct View {
    art: Option<TextureHandle>,
    help: bool,
    #[cfg(feature = "github-updates")]
    updates: updates::Check,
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
        let r = row(ui, if compact { 92. } else { 144. });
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
            let center = pos2(r.right() - r.width() * 0.21, r.top() + r.height() * 0.71);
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
        let y = r.top() + if compact { 55. } else { 72. };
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
    fn about(&mut self, ui: &mut Ui) {
        ui.add_space(12.);
        label(
            ui,
            concat!("Rustube ", env!("CARGO_PKG_VERSION"), " · MIT"),
            14.,
            WHITE,
        );
        label(ui, "Uses FFmpeg and LAME under the LGPL.", 13., MUTED);
        ui.add_space(8.);
        #[cfg(not(feature = "github-updates"))]
        label(ui, "Use F-Droid to check for updates.", 14., MINT);
        #[cfg(feature = "github-updates")]
        {
            use updates::Check;
            let check = &mut self.view.updates;
            check.poll();
            match check {
                Check::Pending(_) => label(ui, "Checking GitHub…", 14., MUTED),
                Check::Ready(version) => {
                    let r = row(ui, 48.);
                    if button(
                        ui,
                        r,
                        &format!("View {version} on GitHub"),
                        None,
                        SELECTED,
                        MINT,
                    ) && self.android.open_release(version).is_err()
                    {
                        *check = Check::Message("Couldn’t open the release. Check your browser.");
                    }
                }
                Check::Idle | Check::Message(_) => {
                    if let Check::Message(status) = check {
                        label(ui, *status, 14., WHITE);
                        ui.add_space(8.);
                    }
                    let r = row(ui, 48.);
                    if button(ui, r, "Check GitHub for updates", None, SELECTED, MINT) {
                        check.start(ui.ctx().clone());
                    }
                }
            }
        }
    }
    fn form(&mut self, ui: &mut Ui) {
        panel().show(ui, |ui| self.form_contents(ui));
    }
    fn form_contents(&mut self, ui: &mut Ui) {
        ui.set_min_width(ui.available_width());
        let title = row(ui, 32.);
        let heading = match self.videos.links.len() {
            0 => "New download".into(),
            1 => "YouTube video".into(),
            count => format!("{count} videos"),
        };
        text(
            ui.painter(),
            part(title, 0., title.width() - 42.),
            &heading,
            bold(20.),
            WHITE,
        );
        if symbol(
            ui,
            Rect::from_center_size(title.right_center() - vec2(10., 0.), vec2(48., 48.)),
            "Help and updates",
            if self.view.help {
                Icon::Close
            } else {
                Icon::Help
            },
            MUTED,
        ) {
            self.view.help = !self.view.help;
        }
        if self.view.help {
            ui.add_space(10.);
            label(
                ui,
                "Share a video or Short from YouTube, or paste up to 50 links. Best saves the highest available resolution. Choose 720p to limit quality or MP3 for audio.",
                14.,
                WHITE,
            );
            ui.add_space(8.);
            label(
                ui,
                "Keep Rustube open while downloading. Interrupted jobs restart from the beginning.",
                14.,
                MUTED,
            );
            self.about(ui);
        }
        ui.add_space(12.);
        let field = row(ui, 54.);
        let empty = self.input.is_empty();
        let action = if empty { 84. } else { 48. };
        let edit = part(field, 38., field.width() - action - 44.);
        let id = ui.scope_id().with("video");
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
                .hint_text(RichText::new("YouTube link").font(body(15.)).color(MUTED))
                .frame(egui::Frame::NONE)
                .font(body(15.))
                .text_color(WHITE)
                .align(Align2::LEFT_CENTER)
                .char_limit(65536),
        );
        if response.changed() {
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
            self.input.clear();
            self.videos = VideoLinks::default();
            self.notice.clear();
        }
        ui.add_space(12.);
        if self.videos.skipped && !self.videos.links.is_empty() {
            label(
                ui,
                "Skipped unsupported links or videos beyond the first 50.",
                14.,
                MUTED,
            );
            ui.add_space(12.);
        }
        let modes = row(ui, 50.);
        let options = [Mode::Best, Mode::Hd, Mode::Audio];
        let w = (modes.width() - 8. * (options.len() - 1) as f32) / options.len() as f32;
        for (i, &mode) in options.iter().enumerate() {
            let r = part(modes, i as f32 * (w + 8.), w);
            let (name, glyph) = match mode {
                Mode::Best => ("Best", Icon::Film),
                Mode::Hd => ("720p", Icon::Film),
                Mode::Audio => ("MP3", Icon::Music),
            };
            let selected = mode == self.mode;
            let res = tap(ui, r, ("format", i), name, Some(selected));
            let p = ui.painter();
            let fg = if selected { MINT } else { MUTED };
            p.rect_filled(
                r,
                13,
                if res.is_pointer_button_down_on() {
                    BORDER
                } else if selected {
                    SELECTED
                } else {
                    FIELD
                },
            );
            p.rect_stroke(
                r,
                13,
                Stroke::new(1., if selected { MINT } else { BORDER }),
                StrokeKind::Inside,
            );
            let show_icon = w >= 85. || selected;
            let font = medium(if w >= 80. { 15. } else { 13. });
            let g = p.layout_no_wrap(name.to_owned(), font, fg);
            let extra = if show_icon { 24. } else { 0. };
            let x = r.center().x - (g.size().x + extra) * 0.5;
            if show_icon {
                icon(
                    p,
                    pos2(x + 8., r.center().y),
                    18.,
                    if selected && w < 110. {
                        Icon::Check
                    } else {
                        glyph
                    },
                    fg,
                );
            }
            p.galley(pos2(x + extra, r.center().y - g.size().y * 0.5), g, fg);
            if res.clicked() {
                self.mode = mode;
                self.notice.clear();
            }
        }
        ui.add_space(16.);
        let cta = row(ui, 54.);
        let name = if self.current.is_some() || self.paused {
            "Add to queue".into()
        } else if self.videos.links.len() > 1 {
            format!("Download {} videos", self.videos.links.len())
        } else {
            "Download".into()
        };
        if button(ui, cta, &name, Some(Icon::Download), MINT, INK) {
            self.view.success = None;
            self.enqueue();
        }
        if !self.notice.is_empty() {
            ui.add_space(12.);
            let r = row(ui, 48.);
            let retry = !self.videos.links.is_empty() && self.current.is_none() && !self.paused;
            let note = part(r, 0., r.width() - if retry { 76. } else { 44. });
            let message = ui
                .painter()
                .layout(self.notice.clone(), body(14.), CORAL, note.width());
            let extra = message.size().y - note.height();
            ui.painter()
                .galley(note.min - vec2(0., extra.min(0.) * 0.5), message, CORAL);
            if retry {
                if button(
                    ui,
                    part(r, r.width() - 70., 70.),
                    "Retry",
                    None,
                    FIELD,
                    WHITE,
                ) {
                    self.enqueue();
                }
            } else if symbol(
                ui,
                part(r, r.width() - 48., 48.),
                "Dismiss",
                Icon::Close,
                CORAL,
            ) {
                self.notice.clear();
            }
            ui.add_space(extra.max(0.));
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
                ui.painter().rect_filled(bar, 3, BORDER);
                if job.fraction > 0. {
                    ui.painter().rect_filled(
                        part(bar, 0., bar.width() * job.fraction.clamp(0., 1.)),
                        3,
                        MINT,
                    );
                }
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
            for (i, (link, mode)) in self.queue.iter().enumerate() {
                let r = row(ui, 58.);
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
impl eframe::App for Rustube {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.update();
        ui.painter().rect_filled(ui.max_rect(), 0, BG);
        ui.visuals_mut().override_text_color = Some(WHITE);
        ui.visuals_mut().selection.bg_fill = SELECTED;
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let full = ui.max_rect();
        let margin = ((full.width() - 530.) / 2.).max(if full.width() < 338. { 12. } else { 18. });
        self.feedback(ui, margin);
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut area = ui.max_rect();
                area.min.x += margin;
                area.max.x -= margin;
                ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
                    ui.set_min_width(ui.available_width());
                    self.header(ui, full, full.height() < 510.);
                    self.form(ui);
                    self.queue(ui);
                    self.files(ui);
                    ui.add_space(52.);
                });
            });
        self.persist_queue();
    }
}
