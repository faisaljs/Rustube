use super::*;
mod previews;
use previews::Previews;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Filter {
    #[default]
    All,
    Video,
    Audio,
    Favorites,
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
            Self::Audio => (Icon::Music, LILAC, PLUM),
            Self::Favorites => (Icon::Star, PEACH, SELECTED),
            Self::Photo => (Icon::Image, PEACH, SELECTED),
            _ => (Icon::Film, PEACH, SELECTED),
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
    cover: Option<CoverRequest>,
}
struct CoverRequest {
    uri: String,
    link: String,
    worker: Worker<anyhow::Result<Vec<u8>>>,
}
fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(name, _)| name)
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
    pub(super) fn select(&mut self, filter: Filter) {
        self.filter = filter;
        self.search.clear();
        self.sorting = false;
        self.details = None;
        self.error = None;
    }
    fn controls(&mut self, ui: &mut Ui, count: usize, grid: &mut bool) {
        let head = row(ui, 48.);
        let p = ui.painter();
        let name = p.text(
            head.left_center(),
            Align2::LEFT_CENTER,
            "Library",
            bold(30.),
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
        let switch = part(head, head.width() - 100., 48.);
        let sort = part(head, head.width() - 48., 48.);
        p.circle_filled(switch.center(), 21., SURFACE);
        p.circle_filled(sort.center(), 21., SURFACE);
        if symbol(
            ui,
            switch,
            if *grid { "List view" } else { "Grid view" },
            if *grid { Icon::List } else { Icon::Grid },
            LILAC,
        ) {
            *grid = !*grid;
            self.details = None;
        }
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
                PEACH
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
                    if active { PEACH } else { WHITE },
                ) {
                    self.order = order;
                    self.sorting = false;
                }
            }
        }
        ui.add_space(12.);
        let field = row(ui, 52.);
        ui.painter().rect_filled(field, 26, SURFACE);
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

        let options = [
            (Filter::All, "All"),
            (Filter::Video, "Videos"),
            (Filter::Audio, "Audio"),
            (Filter::Favorites, "Favorites"),
        ];
        let w = tabs.width() / options.len() as f32;
        let index = options
            .iter()
            .position(|x| x.0 == self.filter)
            .unwrap_or_default();
        let slide = tween(ui, Id::unique("library-tabs"), index as f32, 0.18);
        let selected = part(tabs, w * slide, w).shrink2(vec2(1., 5.));
        p.rect_filled(selected, 19, SELECTED);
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
                medium(if w < 78. { 12. } else { 14. }),
                if active { PEACH } else { MUTED },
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
    pub(super) fn poll_cover(&mut self) {
        let f = &mut self.view.files;
        let Some(request) = &f.cover else {
            return;
        };
        let result = match request.worker.poll() {
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Ok(Ok(bytes)) => covers::replace(&self.android, &request.link, &bytes),
            _ => Err(anyhow::anyhow!("Cover request failed")),
        };
        let Some(request) = f.cover.take() else {
            return;
        };
        if result.is_ok() {
            if let Some(item) = self.history.iter_mut().find(|i| i.uri == request.uri)
                && item.source.is_none()
            {
                item.cover_link = Some(request.link);
                Self::persist_history(&self.android, &self.history);
            }
            covers::prune(&self.android, &self.history);
            f.previews = None;
        } else if f.details.as_ref() == Some(&request.uri) {
            f.error = Some("Couldn’t load this cover. Check the link or try again later.".into());
            f.reveal = true;
        }
    }
    // Keep the action reachable even when the hidden row was far down the list.
    pub(super) fn feedback(&mut self, ui: &mut Ui, margin: f32) {
        let f = &mut self.view.files;
        let undo_time = Duration::from_secs(8);
        let saved_time = Duration::from_secs(4);
        let remaining = f
            .undo
            .as_ref()
            .and_then(|(_, _, start)| undo_time.checked_sub(start.elapsed()));
        if remaining.is_none() && f.undo.take().is_some() {
            covers::prune(&self.android, &self.history);
        }
        let Some(timeout) = remaining.or_else(|| {
            self.view
                .success
                .and_then(|start| saved_time.checked_sub(start.elapsed()))
        }) else {
            return;
        };
        let remaining = timeout.as_secs_f32();
        let duration = if f.undo.is_some() {
            undo_time
        } else {
            saved_time
        }
        .as_secs_f32();
        let t = if ui.style().animation_time == 0. {
            1.
        } else {
            ease_out(
                ((duration - remaining) / 0.24)
                    .min(remaining / 0.2)
                    .clamp(0., 1.),
            )
        };
        if t < 1. {
            ui.ctx().request_repaint();
        } else {
            ui.ctx()
                .request_repaint_after(if ui.style().animation_time == 0. {
                    timeout
                } else {
                    Duration::from_secs_f32((remaining - 0.19).max(0.))
                });
        }
        Panel::bottom("download-feedback")
            .exact_size(64. * t)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(BG))
            .show(ui, |ui| {
                ui.multiply_opacity(t);
                let bar = ui.max_rect().shrink2(vec2(margin, 0.));
                let r = Rect::from_min_size(bar.min + vec2(12., 8.), vec2(bar.width() - 24., 48.));
                ui.painter()
                    .rect_filled(r.expand2(vec2(12., 4.)), 20, SURFACE);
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
                        PEACH,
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
                        PEACH,
                    );
                    text(
                        ui.painter(),
                        part(r, 32., r.width() - 32.),
                        "Saved to Downloads/Rustube",
                        medium(14.),
                        PEACH,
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
                if r.width() < 300. {
                    "Recent"
                } else {
                    "Recent downloads"
                },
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
                    PEACH,
                )
            {
                self.view.files.select(Filter::All);
                self.view.navigate(Screen::Library);
            }
        }
        let f = &mut self.view.files;
        if !recent {
            f.controls(ui, self.history.len(), &mut self.settings.grid);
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
            .filter(|(_, item)| {
                recent
                    || f.filter == Filter::All
                    || Filter::of(item) == f.filter
                    || (f.filter == Filter::Favorites && item.favorite)
            })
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
                p.rect_filled(r, 22, SURFACE);
                let c = r.left_center() + vec2(36., 0.);
                p.circle_filled(c, 22., PLUM);
                icon(p, c, 22., Icon::Share, LILAC);
                let words = part(r, 72., r.width() - 80.);
                text(
                    p,
                    words.translate(vec2(0., -11.)),
                    if self.settings.keep_history {
                        "Share from YouTube"
                    } else {
                        "History is off"
                    },
                    medium(15.),
                    WHITE,
                );
                text(
                    p,
                    words.translate(vec2(0., 11.)),
                    if self.settings.keep_history {
                        "Videos, Shorts and playlists"
                    } else {
                        "Files save to Downloads/Rustube"
                    },
                    body(13.),
                    MUTED,
                );
                return;
            }
            let r = row(ui, 128.);
            let p = ui.painter();
            let (glyph, fg, bg) = if f.filter == Filter::All {
                (Icon::Folder, PEACH, SELECTED)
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
                Filter::Favorites => "No favorites yet",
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
                } else if f.filter == Filter::Favorites {
                    "Open file options and tap Favorite"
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
        let mut favorite = None;
        let mut reuse = None;
        let width = ui.available_width();
        let grid = !recent && self.settings.grid && width >= 272.;
        let columns = if grid {
            ((width + 12.) / 150.).floor().clamp(2., 4.) as usize
        } else {
            1
        };
        let tile_width = (width + 12.) / columns as f32 - 12.;
        let h = if grid { tile_width * 0.59 + 64. } else { 76. };
        for chunk in list.chunks(columns) {
            let bounds = row(ui, h);
            let mut detail = None;
            for (col, &(index, file)) in chunk.iter().enumerate() {
                let r = part(bounds, col as f32 * (tile_width + 12.), tile_width);
                let expanded = f.details.as_ref() == Some(&file.uri);
                if expanded {
                    detail = Some((index, file));
                }
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let more = Rect::from_center_size(
                    r.right_bottom() - vec2(24., if grid { 32. } else { 38. }),
                    vec2(48., 48.),
                );
                let open = tap(
                    ui,
                    part(r, 0., r.width() - 48.),
                    ("open", &file.uri),
                    &format!("Open {}", file.title),
                    None,
                );
                let extra = grid
                    && tap(
                        ui,
                        Rect::from_min_max(pos2(more.left(), r.top()), pos2(r.right(), more.top())),
                        ("picture", &file.uri),
                        &format!("Open {}", file.title),
                        None,
                    )
                    .clicked();
                let toggle = tap(
                    ui,
                    more,
                    ("more", &file.uri),
                    "File options",
                    Some(expanded),
                );
                let p = ui.painter();
                let pressed =
                    open.is_pointer_button_down_on() || toggle.is_pointer_button_down_on();
                if pressed || expanded || grid {
                    p.rect_filled(
                        r,
                        16,
                        if pressed || expanded {
                            ELEVATED
                        } else {
                            SURFACE
                        },
                    );
                }
                let (pic, label) = if grid {
                    (
                        Rect::from_min_size(r.min, vec2(r.width(), h - 64.)),
                        Rect::from_min_size(
                            r.left_bottom() + vec2(10., -64.),
                            vec2(r.width() - 46., 64.),
                        ),
                    )
                } else {
                    let size = vec2(if r.width() < 305. { 82. } else { 96. }, 60.);
                    (
                        Rect::from_center_size(r.left_center() + vec2(size.x / 2., 0.), size),
                        part(r, size.x + 12., r.width() - size.x - 54.),
                    )
                };
                previews.draw(ui, pic, file, &self.history);
                let title = stem(&file.title);
                text(
                    p,
                    label.translate(vec2(0., -10.)),
                    title,
                    medium(if grid { 14. } else { 16. }),
                    WHITE,
                );
                let ext = file
                    .title
                    .rsplit_once('.')
                    .map_or("", |(_, ext)| ext)
                    .to_ascii_uppercase();
                let (_, tint, _) = Filter::of(file).style();
                let subtitle = format!("{}  ·  {}", ext, bytes(file.bytes));
                text(
                    p,
                    label.translate(vec2(0., 12.)),
                    &subtitle,
                    medium(if grid { 12. } else { 13. }),
                    tint,
                );
                icon(
                    p,
                    more.center() + vec2(if grid { 4. } else { 6. }, 0.),
                    21.,
                    if expanded { Icon::Close } else { Icon::Dots },
                    MUTED,
                );
                if toggle.clicked() {
                    f.reveal = !expanded;
                    f.details = (!expanded).then(|| file.uri.clone());
                    f.error = None;
                }
                if (open.clicked() || extra) && self.android.open(&file.uri, &file.mime).is_err() {
                    f.reveal = true;
                    f.details = Some(file.uri.clone());
                    f.error = Some("Could not open the file. Check Downloads/Rustube.".into());
                }
            }
            if let Some((index, file)) = detail {
                ui.add_space(8.);
                let details = panel().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    label_text(ui, &file.title);
                    ui.add_space(5.);
                    design::label(
                        ui,
                        format!("Downloads/Rustube  ·  {}", bytes(file.bytes)),
                        13.,
                        MUTED,
                    );
                    ui.add_space(12.);
                    let bar = row(ui, 48.);
                    let width = (bar.width() - 8.) / 2.;
                    if button(
                        ui,
                        part(bar, 0., width),
                        "Share",
                        Some(Icon::Share),
                        SELECTED,
                        PEACH,
                    ) && self.android.share_file(&file.uri, &file.mime).is_err()
                    {
                        f.error = Some("Could not share this file.".into());
                    }
                    if button(
                        ui,
                        part(bar, width + 8., width),
                        if file.favorite {
                            "Unfavorite"
                        } else {
                            "Favorite"
                        },
                        Some(if file.favorite {
                            Icon::Starred
                        } else {
                            Icon::Star
                        }),
                        PLUM,
                        LILAC,
                    ) {
                        favorite = Some(index);
                    }
                    ui.add_space(8.);
                    let bar = row(ui, 48.);
                    let mut hide_area = bar;
                    if let Some((link, mode)) = &file.source
                        && self.input.is_empty()
                    {
                        if button(
                            ui,
                            part(bar, 0., width),
                            "Use link",
                            Some(Icon::Link),
                            FIELD,
                            WHITE,
                        ) {
                            reuse = Some((link.clone(), *mode));
                        }
                        hide_area = part(bar, width + 8., width);
                    }
                    if button(ui, hide_area, "Hide from list", None, FIELD, CORAL) {
                        hide = Some(index);
                    }
                    ui.add_space(8.);
                    let bar = row(ui, 48.);
                    let name = if f.cover.is_some() {
                        "Loading cover…"
                    } else if file.source.is_some() {
                        "Get YouTube cover"
                    } else {
                        "Paste YouTube cover link"
                    };
                    if button(ui, bar, name, Some(Icon::Image), FIELD, LILAC) && f.cover.is_none() {
                        let link = file.source.as_ref().map(|s| s.0.clone()).or_else(|| {
                            let text = self.android.paste().ok()?;
                            VideoLinks::parse(&text).links.into_iter().next()
                        });
                        f.error = None;
                        if let Some(link) = link {
                            let source = link.clone();
                            f.cover = Some(CoverRequest {
                                uri: file.uri.clone(),
                                link,
                                worker: Worker::start(ui.ctx(), async move {
                                    covers::from_link(&source).await
                                }),
                            });
                        } else {
                            f.error = Some("Copy a YouTube video link first.".into());
                            f.reveal = true;
                        }
                    }
                    if let Some(message) = &f.error {
                        ui.add_space(8.);
                        design::label(ui, message, 14., CORAL);
                    }
                });
                if f.reveal {
                    ui.scroll_to_rect(bounds.union(details.response.rect), None);
                    f.reveal = false;
                }
            }
            ui.add_space(if grid { 12. } else { 4. });
        }
        if let Some(i) = favorite {
            self.history[i].favorite = !self.history[i].favorite;
            if f.filter == Filter::Favorites && !self.history[i].favorite {
                f.details = None;
            }
            Self::persist_history(&self.android, &self.history);
        }
        if let Some(i) = hide {
            f.undo = Some((i, self.history.remove(i), Instant::now()));
            f.details = None;
            Self::persist_history(&self.android, &self.history);
        }
        if let Some((link, mode)) = reuse {
            f.details = None;
            self.view.show_download();
            self.import_links(&link);
            self.mode = mode;
        }
    }
}
fn label_text(ui: &mut Ui, name: &str) {
    ui.add(Label::new(RichText::new(name).font(medium(15.)).color(WHITE)).wrap());
}
