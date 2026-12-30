//! Semantic colors resolved once per UI frame, including intermediate theme colors.
use crate::settings::Theme;
use eframe::egui::{Color32, Ui};
use std::cell::Cell;

const fn rgb(n: u32) -> Color32 {
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}
macro_rules! palette {
    ($($key:ident: $dark:literal, $light:literal;)+) => {
        #[derive(Clone, Copy)]
        pub struct Palette { $(pub $key: Color32,)+ }
        pub(super) const NIGHT: Palette = Palette { $($key: rgb($dark),)+ };
        const DAY: Palette = Palette { $($key: rgb($light),)+ };
        impl Palette {
            fn mix(self, to: Self, t:f32) -> Self {
                Self { $($key: self.$key.lerp_to_gamma(to.$key,t),)+ }
            }
        }
    }
}
palette! {
    background: 0x151218, 0xfaf5f8;
    surface: 0x28232d, 0xffffff;
    raised: 0x393141, 0xeee5ef;
    line: 0x4e4456, 0xd8c9da;
    field: 0x1c1821, 0xf5eef4;
    text: 0xfdf5fa, 0x271d2c;
    secondary: 0xc4b6ca, 0x655669;
    accent: 0xffaf89, 0x943c1c;
    on_accent: 0x311510, 0xffffff;
    tint: 0x5a3530, 0xffe3d6;
    error: 0xff9ba8, 0xab243c;
    audio: 0xd1aeff, 0x683892;
    violet: 0x4d3767, 0xf0e3ff;
    sky: 0xa5c9ff, 0x305b93;
}
// Painting and layout happen on egui's single event thread. Workers never
// consult the palette, and separate event threads cannot affect each other.
thread_local! {
    // Clippy 1.100 also lints Android's generated TLS accessor despite the const block.
    #[allow(clippy::missing_const_for_thread_local)]
    static FRAME: Cell<Palette> = const { Cell::new(NIGHT) };
}
pub fn colors() -> Palette {
    FRAME.get()
}

pub fn resolve(theme: Theme, night: bool) -> Theme {
    match theme {
        Theme::System if night => Theme::Midnight,
        Theme::System => Theme::Light,
        mode => mode,
    }
}
pub(super) fn target(mode: Theme) -> Palette {
    match mode {
        Theme::Light => DAY,
        Theme::Oled => Palette {
            background: Color32::BLACK,
            surface: rgb(0x161218),
            field: rgb(0x09070b),
            raised: rgb(0x29222f),
            line: rgb(0x45394d),
            ..NIGHT
        },
        _ => NIGHT,
    }
}
pub struct ThemeFade {
    from: Palette,
    mode: Theme,
    start: f64,
}
impl ThemeFade {
    pub fn apply(state: &mut Option<Self>, ui: &mut Ui, mode: Theme) {
        let now = ui.input(|i| i.time);
        let f = state.get_or_insert(Self {
            from: target(mode),
            mode,
            start: now - 1.,
        });
        if mode != f.mode {
            *f = Self {
                from: colors(),
                mode,
                start: now,
            };
        }
        let t = if ui.style().animation_time > 0. {
            ((now - f.start) as f32 / 0.4).clamp(0., 1.)
        } else {
            1.
        };
        if t < 1. {
            ui.ctx().request_repaint();
        }
        let mut palette = f.from.mix(target(mode), super::motion::smooth(t));
        // Avoid grey-on-grey text at the midpoint of a polarity change.
        if t < 1. && f.from.text.r().abs_diff(target(mode).text.r()) > 100 {
            let polarity = if palette.surface.r() < 120 {
                NIGHT
            } else {
                DAY
            };
            palette.text = polarity.text;
            palette.secondary = polarity.text;
            palette.on_accent = polarity.on_accent;
            palette.accent = polarity.accent;
            palette.audio = polarity.audio;
        }
        FRAME.set(palette);
        ui.visuals_mut().override_text_color = Some(palette.text);
        ui.visuals_mut().selection.bg_fill = palette.tint;
        ui.visuals_mut().text_cursor.stroke.color = palette.accent;
    }
}
