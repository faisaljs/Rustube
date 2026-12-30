//! Debounced, cancelable metadata. No signed stream URLs are persisted.
//! Only the selected link has a worker and a thumbnail texture.
use super::*;
use youtube_extract::{VideoInfo, client, decode};

type ResultData = Result<(VideoInfo, Option<ColorImage>), String>;
#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    Debounce(Instant),
    Fetching(Worker<ResultData>),
    Ready(Box<VideoInfo>, Option<TextureHandle>),
    Error(String),
}
#[derive(Default)]
pub(super) struct Media {
    link: String,
    phase: Phase,
    expanded: bool,
    loaded: Option<Instant>,
}
async fn fetch(link: String, show_cover: bool) -> ResultData {
    let http = client::transfer_client().map_err(|_| "Network unavailable")?;
    let id = client::extract_video_id(&link).map_err(|_| "Invalid video link")?;
    let thumbnail = async {
        if show_cover {
            covers::preview(&http, &id).await
        } else {
            None
        }
    };
    let (info, cover) = tokio::join!(decode::streams(&http, &id), thumbnail);
    let info = info.map_err(|e| match e {
        youtube_extract::ExtractError::Api(reason) => reason,
        _ => "Preview unavailable. You can still try downloading.".to_owned(),
    })?;
    Ok((info, cover))
}
impl Media {
    pub fn update(&mut self, ctx: &Context, link: Option<&str>, covers: bool) {
        let Some(link) = link else {
            if !self.link.is_empty() {
                *self = Self::default();
            }
            return;
        };
        if link != self.link {
            *self = Self {
                link: link.into(),
                phase: Phase::Debounce(Instant::now()),
                ..Default::default()
            };
        }
        match &self.phase {
            Phase::Debounce(at) => {
                if let Some(wait) = Duration::from_millis(260).checked_sub(at.elapsed()) {
                    ctx.request_repaint_after(wait);
                } else {
                    let link = self.link.clone();
                    self.phase = Phase::Fetching(Worker::start(ctx, async move {
                        tokio::time::timeout(Duration::from_secs(16), fetch(link, covers))
                            .await
                            .unwrap_or_else(|_| Err("Preview timed out. Try again.".into()))
                    }));
                }
            }
            Phase::Fetching(worker) => {
                self.phase = match worker.poll() {
                    Err(std::sync::mpsc::TryRecvError::Empty) => return,
                    Ok(Ok((info, image))) => {
                        self.loaded = Some(Instant::now());
                        Phase::Ready(
                            Box::new(info),
                            image.map(|im| {
                                ctx.load_texture("media-cover", im, TextureOptions::LINEAR)
                            }),
                        )
                    }
                    Ok(Err(reason)) => Phase::Error(reason),
                    Err(_) => Phase::Error("Preview interrupted.".into()),
                };
            }
            _ => (),
        }
    }

    pub fn show(&mut self, ui: &mut Ui, mode: Mode) {
        let c = colors();
        ui.add_space(14.);
        match &self.phase {
            Phase::Idle => (),
            Phase::Error(message) => {
                label(ui, message, 14., c.secondary);
                let r = row(ui, 48.);
                if button(ui, r, "Retry preview", None, c.field, c.accent) {
                    self.phase = Phase::Debounce(Instant::now());
                }
            }
            Phase::Debounce(_) | Phase::Fetching(_) => {
                let r = row(ui, 78.);
                shimmer(ui, part(r, 0., 94.).shrink2(vec2(0., 6.)));
                for (y, f) in [(10., 1.), (34., 0.8), (57., 0.55)] {
                    shimmer(
                        ui,
                        Rect::from_min_size(
                            r.min + vec2(106., y),
                            vec2((r.width() - 106.) * f, 12.),
                        ),
                    );
                }
            }
            Phase::Ready(info, image) => {
                let t = transition(
                    ui,
                    Id::unique(("expand-media", &self.link)),
                    self.expanded,
                    0.36,
                );
                let w = ui.available_width();
                let r = row(ui, lerp(78. ..=w * 9. / 16. + 72., t));
                let res = tap(
                    ui,
                    r,
                    "media-preview",
                    "Show video details",
                    Some(self.expanded),
                );
                if res.clicked() {
                    self.expanded = !self.expanded;
                }
                let small = Rect::from_min_size(r.min + vec2(0., 5.), vec2(96., 68.));
                let large = Rect::from_min_size(r.min, vec2(w, w * 9. / 16.));
                let pic = container(small, large, t);
                let reveal = stagger(ui, self.loaded, 0);
                if let Some(image) = image {
                    photo(ui, pic, image, reveal);
                } else {
                    art::placeholder(ui.painter(), pic, &info.title, false);
                }
                let p = ui.painter();
                let info_rect = container(
                    Rect::from_min_max(r.min + vec2(108., 0.), r.min + vec2(w - 16., 78.)),
                    Rect::from_min_size(r.min + vec2(0., large.height() + 8.), vec2(w - 24., 64.)),
                    t,
                );
                let opacity = (2. * t - 1.).abs() * reveal;
                let p = p.with_clip_rect(info_rect.intersect(p.clip_rect()));
                let mut job = egui::text::LayoutJob::simple(
                    info.title.clone(),
                    medium(15.),
                    c.text.gamma_multiply(opacity),
                    info_rect.width().max(1.),
                );
                job.wrap.max_rows = 2;
                let title = p.layout_job(job);
                let lines = title.size().y;
                p.galley(info_rect.min + vec2(0., 3.), title, c.text);
                text(
                    &p,
                    info_rect.translate(vec2(0., (lines + 15. - info_rect.height() * 0.5).min(9.))),
                    &info.author,
                    body(13.),
                    c.secondary.gamma_multiply(opacity),
                );
                let duration = info
                    .duration_seconds
                    .map(|s| format!("{}:{:02}", s / 60, s % 60))
                    .unwrap_or_default();
                if !duration.is_empty() {
                    let badge =
                        Rect::from_min_size(pic.right_bottom() - vec2(53., 24.), vec2(48., 19.));
                    ui.painter()
                        .rect_filled(badge, 7, Color32::from_black_alpha(192));
                    ui.painter().text(
                        badge.center(),
                        Align2::CENTER_CENTER,
                        duration,
                        medium(12.),
                        Color32::WHITE,
                    );
                }
                let center = pos2(r.right() - 8., info_rect.center().y);
                let rot = emath::Rot2::from_angle(t * std::f32::consts::PI);
                ui.painter().add(Shape::line(
                    [vec2(-5., -2.), vec2(0., 3.), vec2(5., -2.)]
                        .into_iter()
                        .map(|d| center + rot * d)
                        .collect(),
                    Stroke::new(1.6, c.secondary),
                ));
                if t > 0.01
                    && let Ok(selection) = mode.select(info)
                {
                    let area = row(ui, 23. * t);
                    let size = if selection.total > 0 {
                        format!("{:.1} MB to fetch", selection.total as f64 / 1e6)
                    } else {
                        "Size unavailable".into()
                    };
                    text(
                        ui.painter(),
                        area,
                        &format!("{}  ·  {size}", selection.quality),
                        medium(13.),
                        c.accent.gamma_multiply(t),
                    );
                }
            }
        }
    }
    pub fn estimate(&self, mode: Mode) -> Option<String> {
        let Phase::Ready(info, _) = &self.phase else {
            return None;
        };
        let selection = mode.select(info).ok()?;
        (selection.total > 0 && mode != Mode::Audio)
            .then(|| format!("~{:.1} MB", selection.total as f64 / 1e6))
    }
}

pub(super) fn photo(ui: &Ui, rect: Rect, texture: &TextureHandle, opacity: f32) {
    let ratio = rect.aspect_ratio() / texture.aspect_ratio();
    let uv = Rect::from_center_size(pos2(0.5, 0.5), vec2(ratio.min(1.), (1. / ratio).min(1.)));
    Image::new((texture.id(), rect.size()))
        .uv(uv)
        .tint(Color32::WHITE.gamma_multiply(opacity))
        .corner_radius(14)
        .paint_at(ui, rect);
}
