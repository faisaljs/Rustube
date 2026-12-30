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
    pub(super) fn of(item: &Saved) -> Self {
        match item.mime.split('/').next() {
            Some("audio") => Self::Audio,
            Some("image") => Self::Photo,
            _ => Self::Video,
        }
    }
    pub(super) fn style(self) -> (Icon, Color32, Color32) {
        match self {
            Self::Audio => (Icon::Music, colors().audio, colors().violet),
            Self::Favorites => (Icon::Star, colors().accent, colors().tint),
            Self::Photo => (Icon::Image, colors().accent, colors().tint),
            _ => (Icon::Film, colors().accent, colors().tint),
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
    rearranged: Option<Instant>,
    closing: Option<String>,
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
        self.rearranged = Some(Instant::now());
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
            bold(26.),
            colors().text,
        );
        let badge =
            Rect::from_center_size(pos2(name.right() + 24., head.center().y), vec2(32., 23.));
        p.rect_filled(badge, 10, colors().surface);
        p.text(
            badge.center(),
            Align2::CENTER_CENTER,
            count.to_string(),
            medium(13.),
            colors().secondary,
        );
        let switch = part(head, head.width() - 100., 48.);
        let sort = part(head, head.width() - 48., 48.);
        p.circle_filled(switch.center(), 21., colors().surface);
        p.circle_filled(sort.center(), 21., colors().surface);
        if symbol(
            ui,
            switch,
            if *grid { "List view" } else { "Grid view" },
            if *grid { Icon::List } else { Icon::Grid },
            colors().audio,
        ) {
            *grid = !*grid;
            self.rearranged = Some(Instant::now());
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
                colors().secondary
            } else {
                colors().accent
            },
        ) {
            self.sorting = !self.sorting;
        }
        let sorting = transition(ui, Id::unique("sorting-row"), self.sorting, 0.18);
        if sorting > 0. {
            let bounds = row(ui, 48. * sorting);
            if sorting > 0.90 {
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
                        if active {
                            colors().tint
                        } else {
                            colors().surface
                        },
                        if active {
                            colors().accent
                        } else {
                            colors().text
                        },
                    ) {
                        self.order = order;
                        self.rearranged = Some(Instant::now());
                        self.sorting = false;
                    }
                }
            }
        }
        ui.add_space(12.);
        let field = row(ui, 52.);
        ui.painter().rect_filled(field, 26, colors().surface);
        icon(
            ui.painter(),
            field.left_center() + vec2(20., 0.),
            20.,
            Icon::Search,
            colors().secondary,
        );
        ui.place(
            part(field, 40., field.width() - 90.),
            TextEdit::singleline(&mut self.search)
                .id(Id::unique("filter-downloads"))
                .hint_text(
                    RichText::new("Search downloads")
                        .font(body(15.))
                        .color(colors().secondary),
                )
                .font(body(15.))
                .text_color(colors().text)
                .align(Align2::LEFT_CENTER)
                .min_size(vec2(0., 48.))
                .char_limit(128)
                .frame(egui::Frame::NONE),
        );
        if !self.search.is_empty()
            && symbol(
                ui,
                part(field, field.width() - 48., 48.),
                "Clear search",
                Icon::Close,
                colors().secondary,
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
        p.rect_filled(selected, 19, colors().tint);
        for (i, (filter, name)) in options.into_iter().enumerate() {
            let r = part(tabs, i as f32 * w, w);
            let active = filter == self.filter;
            let response = tap(ui, r, ("type", i), name, Some(active));
            if response.is_pointer_button_down_on() {
                p.rect_filled(r.shrink(4.), 12, colors().surface);
            }
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                name,
                medium(if w < 78. { 12. } else { 14. }),
                if active {
                    colors().accent
                } else {
                    colors().secondary
                },
            );
            if response.clicked() {
                self.details = None;
                self.error = None;
                self.rearranged = Some(Instant::now());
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
            .exact_size((64. + self.view.footer) * t)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(colors().background))
            .show(ui, |ui| {
                ui.multiply_opacity(t);
                let bar = ui.max_rect().shrink2(vec2(margin, 0.));
                let r = Rect::from_min_size(bar.min + vec2(12., 8.), vec2(bar.width() - 24., 48.));
                ui.painter()
                    .rect_filled(r.expand2(vec2(12., 4.)), 20, colors().surface);
                if f.undo.is_some() {
                    text(
                        ui.painter(),
                        part(r, 0., r.width() - 70.),
                        "Hidden from this list",
                        medium(14.),
                        colors().text,
                    );
                    if button(
                        ui,
                        part(r, r.width() - 68., 68.),
                        "Undo",
                        None,
                        colors().tint,
                        colors().accent,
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
                        colors().accent,
                    );
                    text(
                        ui.painter(),
                        part(r, 32., r.width() - 32.),
                        &format!("Saved to Downloads/{}", self.android.folder),
                        medium(14.),
                        colors().accent,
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
                colors().text,
            );
            if !self.history.is_empty()
                && button(
                    ui,
                    part(r, r.width() - 92., 92.),
                    "View all",
                    Some(Icon::Next),
                    colors().background,
                    colors().accent,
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
                p.rect_filled(r, 22, colors().surface);
                let c = r.left_center() + vec2(36., 0.);
                p.circle_filled(c, 22., colors().violet);
                icon(p, c, 22., Icon::Share, colors().audio);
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
                    colors().text,
                );
                text(
                    p,
                    words.translate(vec2(0., 11.)),
                    if self.settings.keep_history {
                        "Videos, Shorts and playlists"
                    } else {
                        "Find your files in Downloads"
                    },
                    body(13.),
                    colors().secondary,
                );
                return;
            }
            let r = row(ui, 128.);
            let p = ui.painter();
            let (glyph, fg, bg) = if f.filter == Filter::All {
                (Icon::Folder, colors().accent, colors().tint)
            } else {
                f.filter.style()
            };
            let c = r.center() - vec2(0., 23.);
            if f.filter == Filter::All && query.is_empty() {
                art::stack(p, c, 0.82, stagger(ui, self.view.entered, 0));
            } else {
                p.circle_filled(c, 24., bg);
                icon(p, c, 24., glyph, fg);
            }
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
                colors().text,
            );
            p.text(
                r.center() + vec2(0., 42.),
                Align2::CENTER_CENTER,
                if !query.is_empty() {
                    "Try another name or filter"
                } else if f.filter == Filter::Favorites {
                    "Open file options and tap Favorite"
                } else {
                    "Find your files in Downloads"
                },
                body(13.),
                colors().secondary,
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
        let rows = list.len().div_ceil(columns);
        let stride = h + if grid { 12. } else { 4. };
        // Normal rows have a fixed height. An expanded item adds variable
        // content; continue culling its siblings by clip rect in that case.
        let visible = if f.details.is_none() && f.closing.is_none() {
            visible_rows(ui, rows, stride)
        } else {
            0..rows
        };
        ui.add_space(visible.start as f32 * stride);
        let enter = if recent {
            self.view.entered
        } else {
            f.rearranged.max(self.view.entered)
        };
        for (row_index, chunk) in list
            .chunks(columns)
            .enumerate()
            .take(visible.end)
            .skip(visible.start)
        {
            let bounds = row(ui, h);
            let mut detail = None;
            for (col, &(index, file)) in chunk.iter().enumerate() {
                let t = stagger(ui, enter, (row_index - visible.start) * columns + col);
                let r = part(bounds, col as f32 * (tile_width + 12.), tile_width)
                    .translate(vec2(0., (1. - t) * 9.));
                let expanded = f.details.as_ref() == Some(&file.uri);
                let shown = transition(ui, Id::unique(("file-preview", &file.uri)), expanded, 0.35);
                let size = vec2(if r.width() < 305. { 82. } else { 96. }, 60.);
                let pic = if grid {
                    Rect::from_min_size(r.min, vec2(r.width(), h - 64.))
                } else {
                    Rect::from_center_size(r.left_center() + vec2(size.x / 2., 0.), size)
                };
                if expanded || f.closing.as_ref() == Some(&file.uri) {
                    if !expanded && shown == 0. {
                        f.closing = None;
                    } else {
                        detail = Some((index, file, pic, shown, expanded));
                    }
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
                            colors().raised
                        } else {
                            colors().surface
                        },
                    );
                }
                let label = if grid {
                    Rect::from_min_size(
                        r.left_bottom() + vec2(10., -64.),
                        vec2(r.width() - 46., 64.),
                    )
                } else {
                    part(r, size.x + 12., r.width() - size.x - 54.)
                };
                if shown > 0. {
                    // Leave a play target while the artwork moves into the preview.
                    p.rect_filled(pic, 14, colors().field);
                    icon(
                        p,
                        pic.center(),
                        26.,
                        Icon::Play,
                        colors().accent.gamma_multiply(shown),
                    );
                } else {
                    previews.draw(ui, pic, file, &self.history);
                }
                let title = stem(&file.title);
                text(
                    p,
                    label.translate(vec2(0., -10.)),
                    title,
                    medium(if grid { 14. } else { 16. }),
                    colors().text,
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
                    colors().secondary,
                );
                if toggle.clicked() {
                    f.reveal = !expanded;
                    f.closing = expanded.then(|| file.uri.clone());
                    f.details = (!expanded).then(|| file.uri.clone());
                    f.error = None;
                }
                if (open.clicked() || extra) && self.android.open(&file.uri, &file.mime).is_err() {
                    f.reveal = true;
                    f.details = Some(file.uri.clone());
                    f.error = Some(format!(
                        "Could not open the file. Check Downloads/{}.",
                        self.android.folder
                    ));
                }
            }
            if let Some((index, file, source, shown, expanded)) = detail {
                ui.add_space(8. * shown);
                let mut area = ui.available_rect_before_wrap();
                let mut child = ui.new_child(UiBuilder::new().max_rect(area));
                let key = Id::unique(("details-height", &file.uri));
                let height = ui.data(|d| d.get_temp::<f32>(key)).unwrap_or(390.);
                if shown < 1. {
                    area.max.y = area.top() + height * shown;
                    child.set_clip_rect(child.clip_rect().intersect(area));
                    child.disable();
                }
                let mut hero = None;
                let details = panel().show(&mut child, |ui| {
                    ui.set_min_width(ui.available_width());
                    let image = row(ui, (ui.available_width() * 0.5625).min(232.));
                    hero = Some(image);
                    if tap(ui, image, ("collapse", &file.uri), "Close preview", None).clicked() {
                        f.closing = f.details.take();
                    }
                    ui.add_space(12.);
                    ui.multiply_opacity(shown);
                    label_text(ui, &file.title);
                    ui.add_space(5.);
                    design::label(
                        ui,
                        format!(
                            "Downloads/{}  ·  {}",
                            self.android.folder,
                            bytes(file.bytes)
                        ),
                        13.,
                        colors().secondary,
                    );
                    ui.add_space(12.);
                    let bar = row(ui, 48.);
                    let width = (bar.width() - 8.) / 2.;
                    if button(
                        ui,
                        part(bar, 0., width),
                        "Share",
                        Some(Icon::Share),
                        colors().tint,
                        colors().accent,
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
                        colors().violet,
                        colors().audio,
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
                            colors().field,
                            colors().text,
                        ) {
                            reuse = Some((link.clone(), *mode));
                        }
                        hide_area = part(bar, width + 8., width);
                    }
                    if button(
                        ui,
                        hide_area,
                        "Hide from list",
                        None,
                        colors().field,
                        colors().error,
                    ) {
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
                    if button(
                        ui,
                        bar,
                        name,
                        Some(Icon::Image),
                        colors().field,
                        colors().audio,
                    ) && f.cover.is_none()
                    {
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
                        design::label(ui, message, 14., colors().error);
                    }
                });
                let measured = details.response.rect.height();
                ui.data_mut(|d| d.insert_temp(key, measured));
                ui.add_space(measured * shown);
                if let Some(to) = hero {
                    let image = container(source, to, shown);
                    if ui.is_rect_visible(image) {
                        previews.draw(ui, image, file, &self.history);
                    }
                }
                if f.reveal && expanded && shown >= 0.999 {
                    ui.scroll_to_rect(
                        details.response.rect.expand2(vec2(0., 16.)),
                        Some(Align::Min),
                    );
                    f.reveal = false;
                }
            }
            ui.add_space(if grid { 12. } else { 4. });
        }
        ui.add_space((rows - visible.end) as f32 * stride);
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
    ui.add(Label::new(RichText::new(name).font(medium(15.)).color(colors().text)).wrap());
}
