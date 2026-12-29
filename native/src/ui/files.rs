use super::*;
use std::{
    collections::HashMap,
    sync::mpsc::{SyncSender, sync_channel},
};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Filter {
    #[default]
    All,
    Video,
    Audio,
    // Earlier builds could save photos. Keep them visible under All.
    Photo,
}
impl Filter {
    fn of(item: &Saved) -> Self {
        match item.mime.split('/').next() {
            Some("audio") => Self::Audio,
            Some("image") => Self::Photo,
            _ => Self::Video,
        }
    }
    fn style(self) -> (Icon, Color32, Color32) {
        match self {
            Self::Audio => (Icon::Music, LILAC, Color32::from_rgb(45, 38, 71)),
            Self::Photo => (Icon::Image, MINT, SELECTED),
            _ => (Icon::Film, SKY, Color32::from_rgb(26, 46, 72)),
        }
    }
}
#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum Order {
    #[default]
    Newest,
    Name,
    Size,
}
#[derive(Default)]
pub(super) struct FileList {
    pub(super) filter: Filter,
    order: Order,
    sorting: bool,
    search: String,
    details: Option<String>,
    reveal: bool,
    error: Option<String>,
    undo: Option<(usize, Saved, Instant)>,
    previews: Option<Previews>,
}
struct Previews {
    requests: SyncSender<String>,
    results: Receiver<(String, Option<ColorImage>)>,
    cache: HashMap<String, Option<TextureHandle>>,
}
impl Previews {
    fn new(android: Android, ctx: Context) -> Self {
        let (requests, work) = sync_channel::<String>(8);
        let (done, results) = channel();
        let _ = std::thread::Builder::new()
            .name("file-preview".into())
            .spawn(move || {
                for uri in work {
                    let image = android.thumbnail(&uri).ok();
                    if done.send((uri, image)).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            });
        Self {
            requests,
            results,
            cache: HashMap::new(),
        }
    }
    fn update(&mut self, ctx: &Context, history: &[Saved]) {
        while let Ok((uri, image)) = self.results.try_recv() {
            let texture = image.map(|img| ctx.load_texture(&uri, img, TextureOptions::LINEAR));
            self.cache.insert(uri, texture);
        }
        if self.cache.len() > 100 {
            self.cache
                .retain(|url, _| history.iter().any(|s| &s.uri == url));
        }
    }
    fn draw(&mut self, ui: &Ui, rect: Rect, file: &Saved) {
        let category = Filter::of(file);
        let (glyph, tint, base) = category.style();
        let p = ui.painter();
        if category != Filter::Audio
            && !self.cache.contains_key(&file.uri)
            && self.requests.try_send(file.uri.clone()).is_ok()
        {
            self.cache.insert(file.uri.clone(), None);
        }
        if let Some(Some(texture)) = self.cache.get(&file.uri) {
            let ratio = rect.aspect_ratio() / texture.aspect_ratio();
            let size = vec2(ratio.min(1.), (1. / ratio).min(1.));
            let uv = Rect::from_center_size(pos2(0.5, 0.5), size);
            Image::new((texture.id(), rect.size()))
                .uv(uv)
                .corner_radius(12)
                .paint_at(ui, rect);
            if category == Filter::Video {
                let c = rect.center();
                p.circle_filled(c, 10., Color32::from_black_alpha(153));
                p.add(Shape::convex_polygon(
                    vec![c + vec2(-2.6, -4.5), c + vec2(5., 0.), c + vec2(-2.6, 4.5)],
                    WHITE,
                    Stroke::NONE,
                ));
            }
        } else {
            p.rect_filled(rect, 12, base);
            icon(p, rect.center(), 24., glyph, tint);
        }
    }
}
fn bytes(n: u64) -> String {
    if n >= 1_000_000_000 {
        format!("{:.2} GB", n as f64 / 1e9)
    } else if n >= 1_000_000 {
        format!("{:.1} MB", n as f64 / 1e6)
    } else if n >= 1000 {
        format!("{} KB", n / 1000)
    } else {
        format!("{n} B")
    }
}
impl FileList {
    fn controls(&mut self, ui: &mut Ui, count: usize) {
        let head = row(ui, 48.);
        let p = ui.painter();
        let name = p.text(
            head.left_center(),
            Align2::LEFT_CENTER,
            "Library",
            bold(28.),
            WHITE,
        );
        let badge =
            Rect::from_center_size(pos2(name.right() + 24., head.center().y), vec2(32., 23.));
        p.rect_filled(badge, 10, SURFACE);
        p.text(
            badge.center(),
            Align2::CENTER_CENTER,
            count.to_string(),
            medium(13.),
            MUTED,
        );
        let sort = part(head, head.width() - 48., 48.);
        if symbol(
            ui,
            sort,
            "Sort downloads",
            if self.sorting {
                Icon::Close
            } else {
                Icon::Sort
            },
            if self.order == Order::Newest {
                MUTED
            } else {
                MINT
            },
        ) {
            self.sorting = !self.sorting;
        }
        if self.sorting {
            let bounds = row(ui, 48.);
            let w = bounds.width() / 3.;
            for (i, (order, name)) in [
                (Order::Newest, "Newest"),
                (Order::Name, "Name"),
                (Order::Size, "Largest"),
            ]
            .into_iter()
            .enumerate()
            {
                let active = order == self.order;
                let r = part(bounds, i as f32 * w, w).shrink2(vec2(3., 0.));
                if button(
                    ui,
                    r,
                    name,
                    None,
                    if active { SELECTED } else { SURFACE },
                    if active { MINT } else { WHITE },
                ) {
                    self.order = order;
                    self.sorting = false;
                }
            }
        }
        ui.add_space(12.);
        let field = row(ui, 52.);
        ui.painter().rect_filled(field, 14, SURFACE);
        icon(
            ui.painter(),
            field.left_center() + vec2(20., 0.),
            20.,
            Icon::Search,
            MUTED,
        );
        ui.place(
            part(field, 40., field.width() - 90.),
            TextEdit::singleline(&mut self.search)
                .id(Id::unique("filter-downloads"))
                .hint_text(
                    RichText::new("Search downloads")
                        .font(body(15.))
                        .color(MUTED),
                )
                .font(body(15.))
                .text_color(WHITE)
                .align(Align2::LEFT_CENTER)
                .char_limit(128)
                .frame(egui::Frame::NONE),
        );
        if !self.search.is_empty()
            && symbol(
                ui,
                part(field, field.width() - 48., 48.),
                "Clear search",
                Icon::Close,
                MUTED,
            )
        {
            self.search.clear();
        }
        ui.add_space(6.);
        let tabs = row(ui, 48.);
        let p = ui.painter();
        p.hline(tabs.x_range(), tabs.bottom(), Stroke::new(1., BORDER));
        let options = [
            (Filter::All, "All"),
            (Filter::Video, "Videos"),
            (Filter::Audio, "Audio"),
        ];
        let w = tabs.width() / options.len() as f32;
        let index = options
            .iter()
            .position(|x| x.0 == self.filter)
            .unwrap_or_default();
        let slide = tween(ui, Id::unique("library-tabs"), index as f32, 0.18);
        p.rect_filled(
            Rect::from_center_size(
                tabs.left_bottom() + vec2(w * (0.5 + slide), 0.),
                vec2(54., 3.),
            ),
            2,
            MINT,
        );
        for (i, (filter, name)) in options.into_iter().enumerate() {
            let r = part(tabs, i as f32 * w, w);
            let active = filter == self.filter;
            let response = tap(ui, r, ("type", i), name, Some(active));
            if response.is_pointer_button_down_on() {
                p.rect_filled(r.shrink(4.), 12, SURFACE);
            }
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                name,
                medium(14.),
                if active { MINT } else { MUTED },
            );
            if response.clicked() {
                self.details = None;
                self.error = None;
                self.filter = filter;
            }
        }
        ui.add_space(5.);
    }
}
impl Rustube {
    // Keep the action reachable even when the hidden row was far down the list.
    pub(super) fn feedback(&mut self, ui: &mut Ui, margin: f32) {
        let f = &mut self.view.files;
        let undo_time = Duration::from_secs(8);
        let saved_time = Duration::from_secs(4);
        let remaining = f
            .undo
            .as_ref()
            .and_then(|(_, _, start)| undo_time.checked_sub(start.elapsed()));
        if remaining.is_none() {
            f.undo = None;
        }
        let Some(timeout) = remaining.or_else(|| {
            self.view
                .success
                .and_then(|start| saved_time.checked_sub(start.elapsed()))
        }) else {
            return;
        };
        ui.ctx().request_repaint_after(timeout);
        Panel::bottom("download-feedback")
            .exact_size(76.)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(SURFACE))
            .show(ui, |ui| {
                ui.add_space(6.);
                let r = row(ui, 48.).shrink2(vec2(margin, 0.));
                if f.undo.is_some() {
                    text(
                        ui.painter(),
                        part(r, 0., r.width() - 70.),
                        "Hidden from this list",
                        medium(14.),
                        WHITE,
                    );
                    if button(
                        ui,
                        part(r, r.width() - 68., 68.),
                        "Undo",
                        None,
                        SELECTED,
                        MINT,
                    ) && let Some((index, item, _)) = f.undo.take()
                    {
                        self.history.insert(index.min(self.history.len()), item);
                        self.history.truncate(100);
                        Self::persist_history(&self.android, &self.history);
                    }
                } else {
                    icon(
                        ui.painter(),
                        r.left_center() + vec2(12., 0.),
                        18.,
                        Icon::Check,
                        MINT,
                    );
                    text(
                        ui.painter(),
                        part(r, 32., r.width() - 32.),
                        "Saved to Downloads/Rustube",
                        medium(14.),
                        MINT,
                    );
                }
            });
    }

    pub(super) fn files(&mut self, ui: &mut Ui, recent: bool) {
        ui.add_space(16.);
        if recent {
            let r = row(ui, 48.);
            text(
                ui.painter(),
                part(r, 0., r.width() - 92.),
                "Recent",
                bold(20.),
                WHITE,
            );
            if !self.history.is_empty()
                && button(
                    ui,
                    part(r, r.width() - 92., 92.),
                    "View all",
                    Some(Icon::Next),
                    BG,
                    MINT,
                )
            {
                self.view.navigate(Screen::Library);
            }
        }
        let f = &mut self.view.files;
        if !recent {
            f.controls(ui, self.history.len());
        }
        let query = if recent {
            String::new()
        } else {
            f.search.trim().to_lowercase()
        };
        let mut list: Vec<_> = self
            .history
            .iter()
            .enumerate()
            .filter(|(_, item)| recent || f.filter == Filter::All || Filter::of(item) == f.filter)
            .filter(|(_, item)| query.is_empty() || item.title.to_lowercase().contains(&query))
            .take(if recent { 3 } else { 100 })
            .collect();
        match if recent { Order::Newest } else { f.order } {
            Order::Newest => (),
            Order::Name => list.sort_by_cached_key(|(_, item)| item.title.to_lowercase()),
            Order::Size => list.sort_by_key(|(_, item)| std::cmp::Reverse(item.bytes)),
        }
        if list.is_empty() {
            if recent {
                let r = row(ui, 86.);
                let p = ui.painter();
                p.rect_stroke(r, 17, Stroke::new(1., BORDER), StrokeKind::Inside);
                let c = r.left_center() + vec2(36., 0.);
                p.circle_filled(c, 22., SELECTED);
                icon(p, c, 22., Icon::Folder, MINT);
                let words = part(r, 72., r.width() - 80.);
                text(
                    p,
                    words.translate(vec2(0., -11.)),
                    if self.settings.keep_history {
                        "No downloads yet"
                    } else {
                        "History is off"
                    },
                    medium(15.),
                    WHITE,
                );
                text(
                    p,
                    words.translate(vec2(0., 11.)),
                    "Downloads/Rustube",
                    body(13.),
                    MUTED,
                );
                return;
            }
            let r = row(ui, 128.);
            let p = ui.painter();
            let (glyph, fg, bg) = if f.filter == Filter::All {
                (Icon::Folder, MINT, SELECTED)
            } else {
                f.filter.style()
            };
            let c = r.center() - vec2(0., 23.);
            p.circle_filled(c, 24., bg);
            icon(p, c, 24., glyph, fg);
            let empty = match f.filter {
                Filter::All => "No downloads yet",
                Filter::Video => "No videos yet",
                Filter::Audio => "No audio yet",
                Filter::Photo => "No photos yet",
            };
            p.text(
                r.center() + vec2(0., 18.),
                Align2::CENTER_CENTER,
                if !query.is_empty() {
                    "No matching files"
                } else {
                    empty
                },
                medium(16.),
                WHITE,
            );
            p.text(
                r.center() + vec2(0., 42.),
                Align2::CENTER_CENTER,
                if !query.is_empty() {
                    "Try another name or filter"
                } else {
                    "Files save to Downloads/Rustube"
                },
                body(13.),
                MUTED,
            );
            return;
        }
        let previews = f
            .previews
            .get_or_insert_with(|| Previews::new(self.android.clone(), ui.ctx().clone()));
        previews.update(ui.ctx(), &self.history);
        let mut hide = None;
        for (index, file) in list {
            let r = row(ui, 76.);
            let expanded = f.details.as_ref() == Some(&file.uri);
            if !ui.is_rect_visible(r) && !expanded {
                continue;
            }
            let open = tap(
                ui,
                part(r, 0., r.width() - 48.),
                ("open", &file.uri),
                &format!("Open {}", file.title),
                None,
            );
            let more = part(r, r.width() - 48., 48.);
            let toggle = tap(
                ui,
                more,
                ("more", &file.uri),
                "File options",
                Some(expanded),
            );
            let p = ui.painter();
            if open.is_pointer_button_down_on() || toggle.is_pointer_button_down_on() {
                p.rect_filled(r, 13, SURFACE);
            }
            let pic = Rect::from_center_size(r.left_center() + vec2(33., 0.), vec2(66., 52.));
            previews.draw(ui, pic, file);
            let (name, ext) = file.title.rsplit_once('.').unwrap_or((&file.title, ""));
            let label = part(r, 79., r.width() - 125.);
            text(
                p,
                label.translate(vec2(0., -11.)),
                name,
                medium(15.5),
                WHITE,
            );
            let format = ext.to_ascii_uppercase();
            let (_, tint, _) = Filter::of(file).style();
            let subtitle = label.left_center() + vec2(0., 12.);
            let tag = p.text(subtitle, Align2::LEFT_CENTER, format, medium(12.), tint);
            p.circle_filled(tag.right_center() + vec2(9., 0.), 1.6, MUTED);
            p.text(
                tag.right_center() + vec2(18., 0.),
                Align2::LEFT_CENTER,
                bytes(file.bytes),
                body(13.),
                MUTED,
            );
            icon(
                p,
                more.center() + vec2(8., 0.),
                21.,
                if expanded { Icon::Close } else { Icon::Dots },
                MUTED,
            );
            if toggle.clicked() {
                f.reveal = !expanded;
                f.details = if expanded {
                    None
                } else {
                    Some(file.uri.clone())
                };
                f.error = None;
            }
            if open.clicked() && self.android.open(&file.uri, &file.mime).is_err() {
                f.reveal = true;
                f.details = Some(file.uri.clone());
                f.error = Some("Could not open the file. Check Downloads/Rustube.".into());
            }
            if expanded {
                let details = panel().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    label_text(ui, &file.title);
                    ui.add_space(5.);
                    design::label(ui, "Downloads/Rustube", 13., MUTED);
                    ui.add_space(12.);
                    let bar = row(ui, 48.);
                    let width = (bar.width() - 8.) / 2.;
                    if button(
                        ui,
                        part(bar, 0., width),
                        "Share",
                        Some(Icon::Share),
                        SELECTED,
                        MINT,
                    ) && self.android.share_file(&file.uri, &file.mime).is_err()
                    {
                        f.error = Some("Could not share this file.".into());
                    }
                    if button(
                        ui,
                        part(bar, width + 8., width),
                        "Hide from list",
                        None,
                        FIELD,
                        WHITE,
                    ) {
                        hide = Some(index);
                    }
                    if let Some(message) = &f.error {
                        ui.add_space(8.);
                        design::label(ui, message, 14., CORAL);
                    }
                });
                if f.reveal {
                    ui.scroll_to_rect(r.union(details.response.rect), None);
                    f.reveal = false;
                }
            } else {
                p.hline(
                    pic.right() + 13. ..=r.right(),
                    r.bottom(),
                    Stroke::new(1., BORDER),
                );
            }
        }
        if let Some(i) = hide {
            f.undo = Some((i, self.history.remove(i), Instant::now()));
            f.details = None;
            Self::persist_history(&self.android, &self.history);
        }
    }
}
fn label_text(ui: &mut Ui, name: &str) {
    ui.add(Label::new(RichText::new(name).font(medium(15.)).color(WHITE)).wrap());
}
