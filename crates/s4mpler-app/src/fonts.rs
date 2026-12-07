//! The bundled typefaces. eframe's default fonts are off (their licences fail ADR-0008),
//! so these are the only fonts egui has.

use std::sync::Arc;

use eframe::egui::{FontData, FontDefinitions, FontFamily};

const B612: &[u8] = include_bytes!("../../../design/fonts/B612-Regular.ttf");
const B612_MONO: &[u8] = include_bytes!("../../../design/fonts/B612Mono-Regular.ttf");

/// Makes B612 the proportional font and B612 Mono the monospace font of `ctx`.
pub fn install(ctx: &eframe::egui::Context) {
    let mut fonts = FontDefinitions::empty();
    for (name, data, family) in [
        ("B612", B612, FontFamily::Proportional),
        ("B612 Mono", B612_MONO, FontFamily::Monospace),
    ] {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(data)));
        fonts.families.insert(family, vec![name.to_owned()]);
    }
    ctx.set_fonts(fonts);
}
