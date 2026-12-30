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
        const NIGHT: Palette = Palette { $($key: rgb($dark),)+ };
        const DAY: Palette = Palette { $($key: rgb($light),)+ };
        impl Palette {
            fn mix(self, to: Self, t:f32) -> Self {
                Self { $($key: self.$key.lerp_to_gamma(to.$key,t),)+ }
            }
        }
    }
}
palette! {
    background: 0x080f1c, 0xf0f4fa;
    surface: 0x121f32, 0xffffff;
    raised: 0x1c3049, 0xe5edf8;
    line: 0x334a64, 0xc6d4e7;
    field: 0x0b1627, 0xeef3fa;
    text: 0xf0f6ff, 0x0b1c35;
    secondary: 0xadc0d9, 0x465e78;
    accent: 0x8cd8ff, 0x005ba5;
    on_accent: 0x032340, 0xffffff;
    tint: 0x163e60, 0xd8ebff;
    error: 0xffa6ad, 0xab243c;
    audio: 0xc4b6ff, 0x5843a8;
    violet: 0x302d53, 0xece7ff;
    sky: 0x87e4da, 0x00695e;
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
fn target(mode: Theme) -> Palette {
    match mode {
        Theme::Light => DAY,
        Theme::Oled => Palette {
            background: Color32::BLACK,
            surface: rgb(0x0d1118),
            field: rgb(0x05070c),
            raised: rgb(0x191f2a),
            line: rgb(0x323e50),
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
