//! Shared type, color and interaction rules for the downloader.
use eframe::egui::{self, *};
pub const BG: Color32 = Color32::from_rgb(21, 18, 24);
pub const SURFACE: Color32 = Color32::from_rgb(40, 35, 45);
pub const ELEVATED: Color32 = Color32::from_rgb(57, 49, 65);
pub const BORDER: Color32 = Color32::from_rgb(78, 68, 86);
pub const FIELD: Color32 = Color32::from_rgb(28, 24, 33);
pub const WHITE: Color32 = Color32::from_rgb(253, 245, 250);
pub const MUTED: Color32 = Color32::from_rgb(196, 182, 202);
pub const PEACH: Color32 = Color32::from_rgb(255, 175, 137);
pub const INK: Color32 = Color32::from_rgb(49, 21, 16);
pub const SELECTED: Color32 = Color32::from_rgb(90, 53, 48);
pub const CORAL: Color32 = Color32::from_rgb(255, 155, 168);
pub const LILAC: Color32 = Color32::from_rgb(209, 174, 255);
pub const SKY: Color32 = Color32::from_rgb(165, 201, 255);
pub const PLUM: Color32 = Color32::from_rgb(77, 55, 103);

pub fn fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let mut fallback = Vec::new();
    for name in [
        "NotoSansDevanagari-VF",
        "NotoSansBengali-VF",
        "NotoSansTamil-VF",
        "NotoSansTelugu-VF",
        "NotoColorEmoji",
    ] {
        if let Ok(bytes) = std::fs::read(format!("/system/fonts/{name}.ttf")) {
            fonts
                .font_data
                .insert(name.into(), FontData::from_owned(bytes).into());
            fallback.push(name.to_owned());
        }
    }
    fallback.extend(fonts.families[&FontFamily::Proportional].iter().cloned());
    let roboto = std::fs::read("/system/fonts/Roboto-Regular.ttf")
        .ok()
        .map(FontData::from_owned);
    for (family, weight, file) in [
        ("Body", 420., "Roboto-Regular"),
        ("Medium", 550., "Roboto-Medium"),
        ("Bold", 725., "Roboto-Bold"),
    ] {
        let mut list = fallback.clone();
        let data = if file == "Roboto-Regular" {
            roboto.clone()
        } else {
            std::fs::read(format!("/system/fonts/{file}.ttf"))
                .ok()
                .map(FontData::from_owned)
                .or_else(|| roboto.clone())
        };
        if let Some(mut data) = data {
            data.tweak.coords = epaint::text::VariationCoords::new([(b"wght", weight)]);
            fonts.font_data.insert(family.into(), data.into());
            list.insert(0, family.into());
        }
        fonts.families.insert(FontFamily::Name(family.into()), list);
    }
    ctx.set_fonts(fonts);
}
pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Body".into()))
}
pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Medium".into()))
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Bold".into()))
}
pub fn label(ui: &mut Ui, s: impl Into<String>, size: f32, color: Color32) {
    ui.label(RichText::new(s).font(body(size)).color(color));
}
pub fn row(ui: &mut Ui, h: f32) -> Rect {
    ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover())
        .0
}
pub fn part(r: Rect, x: f32, w: f32) -> Rect {
    Rect::from_min_size(r.min + vec2(x, 0.), vec2(w, r.height()))
}
pub fn text(p: &Painter, r: Rect, s: &str, font: FontId, color: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(s.to_owned(), font, color);
    job.wrap.max_width = r.width().max(1.);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let g = p.layout_job(job);
    p.galley(r.left_center() - vec2(0., g.size().y * 0.5), g, color);
}
pub fn panel() -> egui::Frame {
    egui::Frame::NONE
        .fill(SURFACE)
        .corner_radius(26)
        .inner_margin(16)
}
pub fn tap(
    ui: &Ui,
    r: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
    selected: Option<bool>,
) -> Response {
    let res = ui.interact(r, ui.scope_id().with(id), Sense::click());
    res.widget_info(|| {
        if let Some(yes) = selected {
            WidgetInfo::selected(Role::Button, true, yes, name)
        } else {
            WidgetInfo::labeled(Role::Button, true, name)
        }
    });
    if res.has_focus() {
        ui.painter()
            .rect_stroke(r.expand(1.), 13, Stroke::new(2., SKY), StrokeKind::Outside);
    }
    res
}
#[derive(Clone, Copy)]
pub enum Icon {
    Home,
    Grid,
    Star,
    Starred,
    Up,
    Queue,
    Link,
    Copy,
    Close,
    Settings,
    Search,
    List,
    Next,
    Chevron,
    Download,
    Film,
    Image,
    Music,
    Check,
    Dots,
    Sort,
    Share,
    Folder,
    Play,
    Pause,
    Trash,
}
pub fn icon(p: &Painter, c: Pos2, s: f32, glyph: Icon, fg: Color32) {
    let scale = s / 24.;
    let pt = |x: f32, y: f32| c + vec2(x - 12., y - 12.) * scale;
    let stroke = Stroke::new((1.9 * scale).max(1.4), fg);
    let line = |coords: &[(f32, f32)]| {
        p.add(Shape::line(
            coords.iter().map(|&(x, y)| pt(x, y)).collect(),
            stroke,
        ));
    };
    let circle = |x, y, r| {
        p.circle_stroke(pt(x, y), r * scale, stroke);
    };
    let dot = |x, y, r| {
        p.circle_filled(pt(x, y), r * scale, fg);
    };
    let rect = |x, y, x2, y2| {
        p.rect_stroke(
            Rect::from_two_pos(pt(x, y), pt(x2, y2)),
            3,
            stroke,
            StrokeKind::Middle,
        );
    };
    match glyph {
        Icon::Home => {
            line(&[
                (3., 10.),
                (12., 2.8),
                (21., 10.),
                (21., 20.),
                (20., 21.),
                (15., 21.),
                (15., 14.),
                (9., 14.),
                (9., 21.),
                (4., 21.),
                (3., 20.),
                (3., 10.),
            ]);
        }
        Icon::Grid => {
            for y in [3., 14.] {
                for x in [3., 14.] {
                    rect(x, y, x + 7., y + 7.);
                }
            }
        }
        Icon::Star | Icon::Starred => {
            let mut path = vec![];
            for i in 0..10 {
                let angle = std::f32::consts::PI * (i as f32 * 0.2 - 0.5);
                let r = if i % 2 == 0 { 10. } else { 5.3 };
                path.push(c + Vec2::angled(angle) * r * scale);
            }
            path.push(path[0]);
            if matches!(glyph, Icon::Starred) {
                p.circle_filled(c, 5.2 * scale, fg);
                for pair in path.windows(2) {
                    p.add(Shape::convex_polygon(
                        vec![c, pair[0], pair[1]],
                        fg,
                        Stroke::NONE,
                    ));
                }
            }
            p.add(Shape::line(path, stroke));
        }
        Icon::Up => {
            line(&[(5., 4.), (19., 4.)]);
            line(&[(6., 14.), (12., 8.), (18., 14.)]);
            line(&[(12., 8.), (12., 21.)]);
        }
        Icon::Queue => {
            line(&[(3., 5.), (20., 5.)]);
            line(&[(3., 11.), (12., 11.)]);
            line(&[(3., 17.), (10., 17.)]);
            line(&[(18., 10.), (18., 21.)]);
            line(&[(14., 17.), (18., 21.), (22., 17.)]);
        }
        Icon::Download => {
            line(&[(12., 2.5), (12., 15.5)]);
            line(&[(6.5, 10.), (12., 15.5), (17.5, 10.)]);
            line(&[
                (3., 15.),
                (3., 19.),
                (4., 20.),
                (20., 20.),
                (21., 19.),
                (21., 15.),
            ]);
        }
        Icon::Link => {
            for flip in [1., -1.] {
                let mut points = vec![c + vec2(0., -5.6) * scale * flip];
                for i in 0..=14 {
                    let a = std::f32::consts::PI * (i as f32 / 14. - 0.75);
                    points.push(c + (vec2(4.7, -4.7) + vec2(a.cos(), a.sin()) * 4.) * scale * flip);
                }
                points.push(c + vec2(5.6, 0.) * scale * flip);
                p.add(Shape::line(points, stroke));
            }
            line(&[(8., 16.), (16., 8.)]);
        }
        Icon::Copy => {
            rect(8., 8., 21., 21.);
            line(&[
                (15., 5.),
                (15., 4.),
                (14., 3.),
                (4., 3.),
                (3., 4.),
                (3., 14.),
                (4., 15.),
                (5., 15.),
            ]);
        }
        Icon::Settings => {
            for (y, x) in [(5., 8.), (12., 16.), (19., 10.)] {
                line(&[(2., y), (x - 2.5, y)]);
                line(&[(x + 2.5, y), (22., y)]);
                circle(x, y, 2.5);
            }
        }
        Icon::Search => {
            circle(10., 10., 7.);
            line(&[(15., 15.), (21., 21.)]);
        }
        Icon::List => {
            for y in [5., 12., 19.] {
                dot(3., y, 1.2);
                line(&[(8., y), (21., y)]);
            }
        }
        Icon::Next => line(&[(9., 5.), (16., 12.), (9., 19.)]),
        Icon::Chevron => line(&[(5., 9.), (12., 16.), (19., 9.)]),
        Icon::Close => {
            line(&[(6., 6.), (18., 18.)]);
            line(&[(6., 18.), (18., 6.)]);
        }
        Icon::Film => {
            rect(2., 4., 22., 20.);
            p.add(Shape::convex_polygon(
                vec![pt(10., 8.), pt(16., 12.), pt(10., 16.)],
                fg,
                Stroke::NONE,
            ));
        }
        Icon::Image => {
            rect(2., 3., 22., 21.);
            circle(8., 9., 1.6);
            line(&[(3., 18.), (9., 13.), (12., 16.), (17., 10.5), (22., 15.5)]);
        }
        Icon::Music => {
            line(&[(8., 17.5), (8., 5.5), (20., 3.), (20., 15.)]);
            line(&[(8., 9.5), (20., 7.)]);
            circle(5.5, 18., 2.5);
            circle(17.5, 15.5, 2.5);
        }
        Icon::Check => line(&[(4., 12.), (10., 18.), (20., 6.)]),
        Icon::Dots => {
            for x in [5., 12., 19.] {
                dot(x, 12., 1.7);
            }
        }
        Icon::Sort => {
            for (y, x) in [(6., 21.), (12., 16.), (18., 11.)] {
                line(&[(3., y), (x, y)]);
            }
        }
        Icon::Share => {
            circle(5., 12., 2.7);
            circle(18., 5., 2.7);
            circle(18., 19., 2.7);
            line(&[(7.5, 10.7), (15.5, 6.3)]);
            line(&[(7.5, 13.3), (15.5, 17.7)]);
        }
        Icon::Folder => line(&[
            (3., 20.),
            (2., 19.),
            (2., 5.),
            (3., 4.),
            (9., 4.),
            (12., 7.),
            (21., 7.),
            (22., 8.),
            (22., 19.),
            (21., 20.),
            (3., 20.),
        ]),
        Icon::Play => line(&[(6., 3.), (20., 12.), (6., 21.), (6., 3.)]),
        Icon::Pause => {
            line(&[(8., 4.), (8., 20.)]);
            line(&[(16., 4.), (16., 20.)]);
        }
        Icon::Trash => {
            line(&[(3., 6.), (21., 6.)]);
            line(&[(9., 3.), (15., 3.)]);
            line(&[(5., 6.), (6., 21.), (18., 21.), (19., 6.)]);
            line(&[(10., 10.), (10., 17.)]);
            line(&[(14., 10.), (14., 17.)]);
        }
    }
}
pub fn button(
    ui: &Ui,
    r: Rect,
    name: &str,
    glyph: Option<Icon>,
    fill: Color32,
    fg: Color32,
) -> bool {
    let res = tap(ui, r, name, name, None);
    let p = ui.painter();
    let main = fill == PEACH || fill == LILAC;
    let pressed = tween(
        ui,
        res.id.with("pressed"),
        res.is_pointer_button_down_on() as u8 as f32,
        0.09,
    );
    let r = r.shrink(1.4 * pressed);
    let font = if main { bold(16.) } else { medium(14.) };
    let galley = p.layout_no_wrap(name.to_owned(), font, fg);
    let extra = if glyph.is_some() {
        if main { 29. } else { 22. }
    } else {
        0.
    };
    let x = r.center().x - (galley.size().x + extra) * 0.5;
    p.rect_filled(
        r,
        if main { 28 } else { 18 },
        fill.gamma_multiply(1. - 0.23 * pressed),
    );
    if let Some(g) = glyph {
        icon(
            p,
            pos2(x + extra * 0.38, r.center().y),
            if main { 21. } else { 17. },
            g,
            fg,
        );
    }
    p.galley(
        pos2(x + extra, r.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );
    res.clicked()
}
pub fn symbol(ui: &Ui, r: Rect, name: &str, glyph: Icon, fg: Color32) -> bool {
    let res = tap(ui, r, name, name, None);
    let pressed = transition(
        ui,
        res.id.with("press"),
        res.is_pointer_button_down_on(),
        0.10,
    );
    if pressed > 0. {
        ui.painter().circle_filled(
            r.center(),
            18. + 4. * pressed,
            BORDER.gamma_multiply(pressed),
        );
    }
    icon(ui.painter(), r.center(), 21. - 2. * pressed, glyph, fg);
    res.clicked()
}
pub fn fade(p: &Painter, r: Rect, start: Color32, end: Color32, vertical: bool) {
    let mut mesh = Mesh::default();
    for (pos, color) in [
        (r.left_top(), start),
        (r.right_top(), if vertical { start } else { end }),
        (r.right_bottom(), end),
        (r.left_bottom(), if vertical { end } else { start }),
    ] {
        mesh.colored_vertex(pos, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(Shape::mesh(mesh));
}

pub fn smooth(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}
pub fn ease_out(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}
pub fn transition(ui: &Ui, id: Id, active: bool, seconds: f32) -> f32 {
    smooth(tween(ui, id, active as u8 as f32, seconds))
}
pub fn tween(ui: &Ui, id: Id, target: f32, seconds: f32) -> f32 {
    ui.ctx().animate_value_with_time(
        id,
        target,
        if ui.style().animation_time == 0. {
            0.
        } else {
            seconds
        },
    )
}

pub fn toggle(ui: &mut Ui, name: &str, detail: &str, value: &mut bool) {
    let width = ui.available_width();
    let subtitle = ui
        .painter()
        .layout(detail.to_owned(), body(13.), MUTED, (width - 62.).max(1.));
    let r = row(ui, (subtitle.size().y + 45.).max(64.));
    let res = tap(ui, r, name, name, Some(*value));
    if res.clicked() {
        *value = !*value;
    }
    let t = transition(ui, res.id.with("switch"), *value, 0.19);
    let p = ui.painter();
    text(
        p,
        Rect::from_min_size(r.min + vec2(0., 8.), vec2(width - 60., 22.)),
        name,
        medium(16.),
        WHITE,
    );
    p.galley(r.min + vec2(0., 33.), subtitle, MUTED);
    let track = Rect::from_center_size(r.right_center() - vec2(25., 0.), vec2(50., 30.));
    p.rect_filled(track, 16, BORDER.lerp_to_gamma(PEACH, t));
    p.circle_filled(
        track.left_center() + vec2(15. + 20. * t, 0.),
        8. + 3. * t,
        if *value { INK } else { WHITE },
    );
}
