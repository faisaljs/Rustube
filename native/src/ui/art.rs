//! Vector artwork drawn at the current display density.
use super::*;

// Keep the launch mark centered as Android hands off the splash screen.
// The wordmark and background fade away together before the controls settle.
impl View {
    pub(super) fn mark(&self, p: &Painter, center: Pos2, size: f32) {
        if let Some(logo) = &self.logo {
            p.image(
                logo.id(),
                Rect::from_center_size(center, Vec2::splat(size)),
                Rect::from_min_max(pos2(0.26, 0.26), pos2(0.74, 0.74)),
                Color32::WHITE,
            );
        } else {
            p.text(center, Align2::CENTER_CENTER, "R", bold(size), PEACH);
        }
    }
    pub(super) fn launch_art(&self, ui: &Ui, bounds: Rect, t: f32) {
        let mut p = ui
            .ctx()
            .layer_painter(LayerId::new(Order::Foreground, Id::unique("launch")));
        let settle = ease_out((t / 0.55).min(1.));
        let reveal = ease_out(((t - 0.14) / 0.35).clamp(0., 1.));
        let finish = smooth(((t - 0.65) / 0.35).clamp(0., 1.));
        let center = bounds.center() - vec2(0., 29. * settle + 8. * finish);
        p.set_opacity(1. - finish);
        p.rect_filled(bounds, 0, BG);
        // A single soft pulse, using one vertex fan rather than
        // stacking translucent circles on low-power GPUs.
        let mut halo = Mesh::default();
        let radius = (bounds.width() * 0.6).min(240.);
        let strength = (t * std::f32::consts::PI).sin().max(0.);
        halo.colored_vertex(
            center,
            Color32::from_rgba_unmultiplied(222, 106, 136, (49. * strength) as u8),
        );
        for i in 0..=64 {
            let direction = Vec2::angled(i as f32 * std::f32::consts::TAU / 64.);
            halo.colored_vertex(
                center + direction * radius * (0.5 + 0.5 * settle),
                Color32::TRANSPARENT,
            );
            if i > 0 {
                halo.add_triangle(0, i, i + 1);
            }
        }
        p.add(Shape::mesh(halo));
        self.mark(&p, center, 136. - 50. * settle - 5. * finish);
        let name = center + vec2(0., 74. + 10. * (1. - reveal));
        p.set_opacity(reveal * (1. - finish));
        p.text(name, Align2::CENTER_CENTER, "Rustube", bold(29.), WHITE);
    }
}

// A setting sun and layered ridges above the link field. Both edges fade
// into the composer so the illustration also fits narrow windows.
pub(super) fn horizon(p: &Painter, area: Rect, rise: f32, audio: f32) {
    if area.width() < 66. {
        return;
    }
    let scale = (area.width() / 146.).min(1.);
    let width = 146. * scale;
    let r = Rect::from_min_size(area.right_bottom() - vec2(width, 65.), vec2(width, 65.));
    let p = p.with_clip_rect(p.clip_rect().intersect(r));
    let pos = |x: f32, y: f32| r.left_bottom() + vec2(x * scale, -y);
    let sun = pos(
        89. - 14. * audio,
        19. + rise * 15. - 6. * (audio * std::f32::consts::PI).sin(),
    );
    for (radius, tint) in [
        (53., Color32::from_rgb(54, 40, 59)),
        (43., Color32::from_rgb(75, 46, 67)),
        (32., Color32::from_rgb(112, 56, 72)),
    ] {
        let dusk = Color32::from_rgb(65, 46, 105).lerp_to_gamma(SURFACE, (radius - 32.) / 29.);
        p.circle_filled(sun, radius * scale, tint.lerp_to_gamma(dusk, audio));
    }
    p.circle_filled(sun, 23. * scale, PEACH.lerp_to_gamma(LILAC, audio));
    for (i, color) in [
        Color32::from_rgb(255, 145, 126),
        Color32::from_rgb(255, 120, 129),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 4. + i as f32 * 5.;
        let w = (22_f32.powi(2) - y * y).sqrt();
        p.line_segment(
            [sun + vec2(-w, y) * scale, sun + vec2(w, y) * scale],
            Stroke::new(3. * scale, color.gamma_multiply(1. - audio)),
        );
    }
    // The sunset turns into a record with a spindle as Audio is selected.
    if audio > 0. {
        for radius in [16., 19.] {
            p.circle_stroke(
                sun,
                radius * scale,
                Stroke::new(1.25, PLUM.gamma_multiply(audio * 0.6)),
            );
        }
        p.circle_filled(sun, 10. * scale * audio, PLUM);
        p.circle_filled(sun, 2.5 * scale * audio, LILAC);
    }
    for (points, color) in [
        (
            &[
                (0., 12.),
                (35., 32.),
                (57., 21.),
                (76., 29.),
                (97., 18.),
                (134., 40.),
                (146., 28.),
            ][..],
            Color32::from_rgb(171, 121, 194),
        ),
        (
            &[
                (0., 28.),
                (34., 14.),
                (63., 28.),
                (84., 16.),
                (100., 22.),
                (119., 27.),
                (146., 16.),
            ][..],
            Color32::from_rgb(113, 78, 145),
        ),
        (
            &[
                (0., 20.),
                (41., 26.),
                (71., 14.),
                (98., 10.),
                (122., 19.),
                (146., 27.),
            ][..],
            Color32::from_rgb(76, 53, 100),
        ),
    ] {
        let mut ridge = Mesh::default();
        let tint = color.lerp_to_gamma(Color32::from_rgb(72, 82, 157), audio * 0.42);
        for (n, &(x, y)) in points.iter().enumerate() {
            let i = n as u32 * 2;
            ridge.colored_vertex(pos(x, y), tint);
            ridge.colored_vertex(pos(x, 0.), tint);
            if i > 0 {
                ridge.add_triangle(i - 2, i - 1, i);
                ridge.add_triangle(i - 1, i, i + 1);
            }
        }
        p.add(Shape::mesh(ridge));
    }
    if audio > 0. {
        for (i, height) in [4., 10., 19., 8., 14., 25., 18., 9., 4.]
            .into_iter()
            .enumerate()
        {
            let c = pos(92. + 5. * i as f32, 32.);
            let h = height * audio * scale;
            p.rect_filled(
                Rect::from_center_size(c, vec2(2.5 * scale, h)),
                2,
                LILAC.gamma_multiply(audio),
            );
        }
    }
    for (x, y, s) in [
        (34., 45., 3.),
        (124., 49., 3.5),
        (55., 53., 1.4),
        (48., 33., 1.6),
        (134., 42., 1.),
    ] {
        let c = pos(x, y);
        for axis in [Vec2::X, Vec2::Y] {
            p.line_segment([c - axis * s, c + axis * s], Stroke::new(1.3, WHITE));
        }
    }
    fade(
        &p,
        part(r, 0., width * 0.27),
        SURFACE,
        Color32::TRANSPARENT,
        false,
    );
    fade(
        &p,
        part(r, width * 0.87, width * 0.13),
        Color32::TRANSPARENT,
        SURFACE,
        false,
    );
    fade(
        &p,
        Rect::from_min_size(r.min, vec2(width, 13.)),
        SURFACE,
        Color32::TRANSPARENT,
        true,
    );
    fade(
        &p,
        Rect::from_min_size(r.left_bottom() - vec2(0., 16.), vec2(width, 16.)),
        Color32::TRANSPARENT,
        SURFACE,
        true,
    );
}

pub(super) fn placeholder(p: &Painter, rect: Rect, title: &str, audio: bool) {
    let seed = title
        .bytes()
        .fold(0_u32, |n, b| n.wrapping_mul(31).wrapping_add(b.into()));
    let (back, front) = [
        (PLUM, LILAC),
        (SELECTED, PEACH),
        (Color32::from_rgb(42, 58, 95), SKY),
        (Color32::from_rgb(95, 49, 78), CORAL),
    ][seed as usize % 4];
    p.rect_filled(rect, 14, back);
    let size = rect.height();
    let c = rect.center();
    for i in 0..21 {
        let x = (i as f32 - 10.) * rect.width() / 25.;
        if x.abs() < size * 0.35 {
            continue;
        }
        let height = (0.09 + 0.22 * ((i as f32 * 0.7 + (seed % 32) as f32).sin()).abs()) * size;
        p.rect_filled(
            Rect::from_center_size(c + vec2(x, 0.), vec2(rect.width() / 46., height * 2.)),
            3,
            front.gamma_multiply(0.55),
        );
    }
    p.circle_filled(c, size * 0.32, back);
    icon(
        p,
        c,
        size * 0.36,
        if audio { Icon::Music } else { Icon::Film },
        front,
    );
}
