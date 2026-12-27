use super::*;
use eframe::egui::{self, *};
const BG: Color32 = Color32::from_rgb(9, 14, 21);
const CARD: Color32 = Color32::from_rgb(21, 34, 49);
const FIELD: Color32 = Color32::from_rgb(12, 23, 35);
const TEXT: Color32 = Color32::from_rgb(243, 247, 255);
const MUTED: Color32 = Color32::from_rgb(163, 184, 206);
const MINT: Color32 = Color32::from_rgb(100, 242, 202);
const ACTIVE: Color32 = Color32::from_rgb(20, 66, 67);
fn text(s: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(s).size(size).color(color)
}
fn pill(ui: &mut Ui, label: &str, w: f32, h: f32, fill: Color32, fg: Color32) -> bool {
    ui.add_sized(
        [w, h],
        Button::new(text(label, if h > 46. { 17. } else { 14. }, fg).strong())
            .fill(fill)
            .stroke(Stroke::NONE)
            .corner_radius(13),
    )
    .clicked()
}
fn card() -> egui::Frame {
    egui::Frame::NONE
        .fill(CARD)
        .corner_radius(20)
        .inner_margin(15)
}
impl Rustube {
    fn header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(35., 35.), Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 10, MINT);
            let pt = |x, y| r.min + vec2(x, y);
            p.add(Shape::convex_polygon(
                vec![pt(9., 7.), pt(27., 12.), pt(9., 21.)],
                FIELD,
                Stroke::NONE,
            ));
            p.add(Shape::line(
                vec![pt(10., 24.), pt(17., 28.), pt(25., 21.)],
                Stroke::new(3., FIELD),
            ));
            ui.label(text("Rustube", 25., TEXT).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                egui::Frame::NONE
                    .fill(ACTIVE)
                    .corner_radius(9)
                    .inner_margin(Margin::symmetric(10, 5))
                    .show(ui, |ui| {
                        ui.label(text("Preview", 13., MINT));
                    });
            });
        });
        ui.add_space(11.);
        if self.art.is_none() {
            if let Ok(img) = image::load_from_memory(include_bytes!("../flight.png")) {
                let pixels = img.to_rgba8();
                self.art = Some(ui.ctx().load_texture(
                    "flight",
                    ColorImage::from_rgba_unmultiplied(
                        [pixels.width() as usize, pixels.height() as usize],
                        &pixels,
                    ),
                    TextureOptions::LINEAR,
                ));
            }
        }
        if let Some(image) = &self.art {
            let w = ui.available_width();
            ui.add(Image::new((image.id(), vec2(w, w * 304. / 720.))).corner_radius(20));
        }
    }
    fn form(&mut self, ui: &mut Ui) {
        card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(text("New download", 20., TEXT).strong());
            ui.add_space(5.);
            egui::Frame::NONE
                .fill(FIELD)
                .corner_radius(14)
                .inner_margin(Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let w = ui.available_width() - 78.;
                        ui.add_sized(
                            [w, 40.],
                            TextEdit::singleline(&mut self.input)
                                .hint_text(text("YouTube or media link", 14., MUTED))
                                .font(FontId::proportional(15.))
                                .text_color(TEXT)
                                .frame(egui::Frame::NONE)
                                .align(Align2::LEFT_CENTER)
                                .char_limit(4096),
                        );
                        if self.input.is_empty() {
                            if pill(ui, "Paste", 68., 40., ACTIVE, MINT) {
                                match self.android.paste() {
                                    Ok(s) if !s.is_empty() => {
                                        self.input = link_in(&s);
                                        self.notice.clear();
                                    }
                                    _ => self.notice = "Copy a link first, then tap Paste.".into(),
                                }
                            }
                        } else if pill(ui, "Clear", 68., 40., CARD, MUTED) {
                            self.input.clear();
                            self.notice.clear();
                        }
                    });
                });
            ui.add_space(4.);
            let yt = youtube_extract::client::extract_video_id(&self.input).ok();
            let file = !self.input.is_empty() && yt.is_none();
            if file && self.mode == Mode::Hd {
                self.mode = Mode::Best;
            }
            ui.horizontal(|ui| {
                let n = if file { 2. } else { 3. };
                let w = (ui.available_width() - (n - 1.) * ui.spacing().item_spacing.x) / n;
                for m in [Mode::Best, Mode::Hd, Mode::Audio] {
                    if file && m == Mode::Hd {
                        continue;
                    }
                    let (fill, fg) = if self.mode == m {
                        (ACTIVE, MINT)
                    } else {
                        (FIELD, MUTED)
                    };
                    let label = if file && m == Mode::Best {
                        "Original"
                    } else {
                        m.label()
                    };
                    if pill(ui, label, w, 44., fill, fg) {
                        self.mode = m;
                    }
                }
            });
            ui.add_space(4.);
            if pill(
                ui,
                if self.current.is_some() {
                    "Add to queue"
                } else {
                    "Download"
                },
                ui.available_width(),
                52.,
                MINT,
                FIELD,
            ) {
                self.enqueue();
            }
            if !self.notice.is_empty() {
                ui.label(text(&self.notice, 14., Color32::from_rgb(255, 178, 145)));
                if let Some(id) = yt {
                    if pill(
                        ui,
                        "Open in Rustube 0.3",
                        ui.available_width(),
                        44.,
                        ACTIVE,
                        MINT,
                    ) && self.android.send_to_original(&id).is_err()
                    {
                        self.notice = "Rustube 0.3 is unavailable on this device.".into();
                    }
                }
            }
        });
    }
    fn transfers(&mut self, ui: &mut Ui) {
        if let Some(j) = &self.current {
            ui.ctx().request_repaint_after(Duration::from_millis(150));
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(text(&j.stage, 16., TEXT));
                ui.add(ProgressBar::new(j.fraction).fill(MINT).desired_height(6.));
                ui.horizontal(|ui| {
                    ui.label(text(j.mode.label(), 14., MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if !j.stage.starts_with("Saving")
                            && pill(ui, "Cancel", 78., 40., FIELD, MINT)
                        {
                            j.cancel.store(true, Ordering::Relaxed);
                        }
                    });
                });
            });
        }
        let mut remove = None;
        for (index, (link, mode)) in self.queue.iter().enumerate() {
            ui.horizontal(|ui| {
                if pill(ui, "Remove", 80., 40., CARD, MUTED) {
                    remove = Some(index);
                }
                ui.add(
                    Label::new(text(format!("{} · {link}", mode.label()), 14., TEXT)).truncate(),
                );
            });
        }
        if let Some(i) = remove {
            self.queue.remove(i);
        }
        ui.add_space(9.);
        ui.label(text("Downloads", 21., TEXT).strong());
        ui.label(text("Saved in Downloads/Rustube", 14., MUTED));
        if self.history.is_empty() && self.current.is_none() {
            ui.add_space(9.);
            ui.label(text(
                "Share a video to Rustube or paste its link above.",
                15.,
                MUTED,
            ));
        }
        for saved in &self.history {
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    if pill(ui, "Open", 67., 46., ACTIVE, MINT)
                        && self.android.open(&saved.uri, &saved.mime).is_err()
                    {
                        self.notice =
                            "Could not open this file. Check Downloads or your media player."
                                .into();
                    }
                    ui.vertical(|ui| {
                        ui.add(Label::new(text(&saved.title, 16., TEXT).strong()).truncate());
                        ui.label(text(
                            format!("{:.2} MB", saved.bytes as f32 / 1e6),
                            14.,
                            MUTED,
                        ));
                    });
                });
            });
        }
    }
}
impl eframe::App for Rustube {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.update();
        ui.painter().rect_filled(ui.max_rect(), 0, BG);
        ui.spacing_mut().item_spacing = vec2(7., 8.);
        ui.visuals_mut().override_text_color = Some(TEXT);
        ui.visuals_mut().selection.bg_fill = ACTIVE;
        let margin = ((ui.available_width() - 520.) * 0.5).max(16.) as i8;
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Frame::NONE
                    .inner_margin(Margin::symmetric(margin, 20))
                    .show(ui, |ui| {
                        ui.add_space(18.);
                        self.header(ui);
                        self.form(ui);
                        self.transfers(ui);
                        ui.add_space(60.);
                    });
            });
    }
}
