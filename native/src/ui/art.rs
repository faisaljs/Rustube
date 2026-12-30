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
            p.text(
                center,
                Align2::CENTER_CENTER,
                "R",
                bold(size),
                colors().accent,
            );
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
        p.rect_filled(bounds, 0, colors().background);
        // A single soft pulse, using one vertex fan rather than
        // stacking translucent circles on low-power GPUs.
        let mut halo = Mesh::default();
        let radius = (bounds.width() * 0.6).min(240.);
        let strength = (t * std::f32::consts::PI).sin().max(0.);
        halo.colored_vertex(center, colors().accent.gamma_multiply(0.14 * strength));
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
        let scale = keyframes(t, &[(0., 0.84), (0.35, 1.04), (0.60, 1.), (1., 0.9)]);
        let join = (1. - settle) * 48.;
        if join > 0.1 {
            bridge(
                &p,
                center - vec2(join, 0.),
                center + vec2(join, 0.),
                24.,
                colors().accent.gamma_multiply(0.23 * (1. - settle)),
            );
        }
        self.mark(&p, center, (113. - 30. * settle) * scale);
        let name = center + vec2(0., 74. + 10. * (1. - reveal));
        p.set_opacity(reveal * (1. - finish));
        p.text(
            name,
            Align2::CENTER_CENTER,
            "Rustube",
            bold(29.),
            colors().text,
        );
    }
}

pub(super) fn placeholder(p: &Painter, rect: Rect, title: &str, audio: bool) {
    let seed = title
        .bytes()
        .fold(0_u32, |n, b| n.wrapping_mul(31).wrapping_add(b.into()));
    let (back, front) = [
        (colors().violet, colors().audio),
        (colors().tint, colors().accent),
        (Color32::from_rgb(42, 58, 95), theme::NIGHT.sky),
        (Color32::from_rgb(95, 49, 78), theme::NIGHT.error),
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

// Two round lobes with a neck that thins as they move apart.
pub(super) fn bridge(p: &Painter, a: Pos2, b: Pos2, radius: f32, color: Color32) {
    let delta = b - a;
    let axis = delta.normalized().rot90();
    p.circle_filled(a, radius, color);
    p.circle_filled(b, radius, color);
    let ratio = (delta.length() / (radius * 4.)).min(1.);
    if ratio >= 1. || delta.length() < 0.01 {
        return;
    }
    let mut m = Mesh::default();
    for j in 0..=16 {
        let t = j as f32 / 16.;
        let v = radius * (1. - ratio * ratio * (std::f32::consts::PI * t).sin());
        let at = a.lerp(b, t);
        m.colored_vertex(at + axis * v, color);
        m.colored_vertex(at - axis * v, color);
        if j > 0 {
            let k = j * 2;
            m.add_triangle(k - 2, k - 1, k);
            m.add_triangle(k - 1, k, k + 1);
        }
    }
    p.add(Shape::mesh(m));
}

// Folded media cards. All layers are drawn in points and transform together.
pub(super) fn stack(p: &Painter, origin: Pos2, scale: f32, t: f32) {
    let c = colors();
    let at = |x, y| origin + vec2(x, y) * scale;
    for (x, y, r) in [
        (-47., -28., 2.8),
        (37., 32., 2.4),
        (39., -38., 1.8),
        (-38., 31., 1.5),
    ] {
        let pos = at(x, y);
        for axis in [Vec2::X, Vec2::Y] {
            p.line_segment(
                [pos - axis * r * scale, pos + axis * r * scale],
                Stroke::new(1.3, c.accent),
            );
        }
    }
    for (i, (color, end, x, y, angle)) in [
        (0xd1aeff, 0x8232a6, -4., -11., -0.28),
        (0xff9ba8, 0xff537d, 5., -4., 0.18),
        (0xffd491, 0xff966a, 0., 9., -0.11),
    ]
    .into_iter()
    .enumerate()
    {
        let turn = emath::Rot2::from_angle(angle * t);
        let center = at(x * t, y * t);
        let xy = |v: Vec2| center + turn * v * scale;
        let mut mesh = Mesh::default();
        let rgb = |n: u32| Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8);
        mesh.colored_vertex(center, rgb(color).lerp_to_gamma(rgb(end), 0.5));
        let mut edge = Vec::with_capacity(29);
        for corner in 0..4 {
            let sign = Vec2::angled((corner as f32 + 0.5) * std::f32::consts::FRAC_PI_2);
            let v = vec2(sign.x.signum() * 25., sign.y.signum() * 13.);
            for j in 0..=6 {
                let point =
                    v + Vec2::angled((corner as f32 + j as f32 / 6.) * std::f32::consts::FRAC_PI_2)
                        * 11.;
                let pos = xy(point);
                edge.push(pos);
                let mix = (0.5 + point.y / 65. + point.x / 260.).clamp(0., 1.);
                mesh.colored_vertex(pos, rgb(color).lerp_to_gamma(rgb(end), mix));
                let n = edge.len() as u32;
                if n > 1 {
                    mesh.add_triangle(0, n - 1, n);
                }
            }
        }
        mesh.add_triangle(0, 28, 1);
        p.add(Shape::mesh(mesh));
        p.add(Shape::closed_line(
            edge,
            Stroke::new(1., Color32::from_white_alpha(90)),
        ));
        if i == 2 {
            p.add(Shape::convex_polygon(
                vec![xy(vec2(-6., -10.)), xy(vec2(11., 0.)), xy(vec2(-6., 10.))],
                theme::NIGHT.on_accent,
                Stroke::NONE,
            ));
        }
    }
}
