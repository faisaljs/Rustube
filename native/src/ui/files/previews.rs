use super::*;
use std::sync::mpsc::{Receiver, channel};
use std::{
    collections::HashMap,
    sync::mpsc::{SyncSender, sync_channel},
};

struct PreviewRequest {
    file: Saved,
    video: Option<String>,
    artwork: Option<String>,
}

pub(super) struct Previews {
    requests: SyncSender<PreviewRequest>,
    results: Receiver<(String, Option<ColorImage>)>,
    cache: HashMap<String, Option<TextureHandle>>,
}
impl Previews {
    pub(super) fn new(android: Android, ctx: Context) -> Self {
        let (requests, work) = sync_channel::<PreviewRequest>(8);
        let (done, results) = channel();
        let _ = std::thread::Builder::new()
            .name("file-preview".into())
            .spawn(move || {
                for PreviewRequest {
                    file,
                    video,
                    artwork,
                } in work
                {
                    let image = artwork
                        .and_then(|link| covers::read(&android, &link))
                        .or_else(|| {
                            android
                                .thumbnail(&file.uri, Filter::of(&file) == Filter::Video)
                                .ok()
                        })
                        .or_else(|| android.thumbnail(&video?, true).ok());
                    if done.send((file.uri, image)).is_err() {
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
    pub(super) fn update(&mut self, ctx: &Context, history: &[Saved]) {
        while let Ok((uri, image)) = self.results.try_recv() {
            let texture = image.map(|img| ctx.load_texture(&uri, img, TextureOptions::LINEAR));
            self.cache.insert(uri, texture);
        }
        if self.cache.len() > 100 {
            self.cache
                .retain(|url, _| history.iter().any(|s| &s.uri == url));
        }
    }
    pub(super) fn draw(&mut self, ui: &Ui, rect: Rect, file: &Saved, history: &[Saved]) {
        let audio = Filter::of(file) == Filter::Audio;
        let p = ui.painter();
        if !self.cache.contains_key(&file.uri) {
            // Older audio downloads may lack a source link and embedded artwork.
            let video = if audio {
                history
                    .iter()
                    .find(|v| {
                        Filter::of(v) == Filter::Video
                            && match (&v.source, &file.source) {
                                (Some(a), Some(b)) => a.0 == b.0,
                                _ => stem(&file.title) == stem(&v.title),
                            }
                    })
                    .map(|v| v.uri.clone())
            } else {
                None
            };
            // Entries from before source URLs were recorded can reuse a
            // local cover for another encoding of the same title.
            let artwork = file
                .artwork()
                .or_else(|| {
                    history
                        .iter()
                        .find(|other| {
                            stem(&other.title) == stem(&file.title) && other.artwork().is_some()
                        })
                        .and_then(Saved::artwork)
                })
                .map(str::to_owned);
            if self
                .requests
                .try_send(PreviewRequest {
                    file: file.clone(),
                    artwork,
                    video,
                })
                .is_ok()
            {
                self.cache.insert(file.uri.clone(), None);
            }
        }
        let texture = self.cache.get(&file.uri).and_then(Option::as_ref);
        let opacity = transition(
            ui,
            ui.scope_id().with(("cover", &file.uri)),
            texture.is_some(),
            0.24,
        );
        if opacity < 1. {
            art::placeholder(p, rect, &file.title, audio);
        }
        if let Some(texture) = texture {
            let ratio = rect.aspect_ratio() / texture.aspect_ratio();
            let size = vec2(ratio.min(1.), (1. / ratio).min(1.));
            let uv = Rect::from_center_size(pos2(0.5, 0.5), size);
            Image::new((texture.id(), rect.size()))
                .uv(uv)
                .tint(Color32::WHITE.gamma_multiply(opacity))
                .corner_radius(14)
                .paint_at(ui, rect);
        }
        let star = transition(
            ui,
            ui.scope_id().with(("star", &file.uri)),
            file.favorite,
            0.24,
        );
        if star > 0. {
            let scale = star + 0.22 * (star * std::f32::consts::PI).sin();
            let c = rect.left_top() + vec2(16., 16.);
            p.circle_filled(c, 12. * scale, Color32::from_black_alpha(189));
            icon(p, c, 15. * scale, Icon::Starred, PEACH);
        }
    }
}
