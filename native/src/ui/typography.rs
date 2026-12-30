use eframe::egui::*;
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
    let flex = std::fs::read("/system/fonts/RobotoFlex-Regular.ttf")
        .ok()
        .map(FontData::from_owned);
    let roboto = std::fs::read("/system/fonts/Roboto-Regular.ttf")
        .ok()
        .map(FontData::from_owned);
    for (family, weight, file) in [
        ("Body", 420., "Roboto-Regular"),
        ("Medium", 550., "Roboto-Medium"),
        ("Bold", 725., "Roboto-Bold"),
    ] {
        let mut list = fallback.clone();
        let data = if flex.is_some() {
            flex.clone()
        } else if file == "Roboto-Regular" {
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
