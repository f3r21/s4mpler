//! The bundled typefaces. eframe's default fonts are off (their licences fail ADR-0008),
//! so these are the only fonts egui has.

use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily};

use crate::tokens::Typeface;

const B612: &[u8] = include_bytes!("../../../design/fonts/B612-Regular.ttf");
const B612_BOLD: &[u8] = include_bytes!("../../../design/fonts/B612-Bold.ttf");
const B612_MONO: &[u8] = include_bytes!("../../../design/fonts/B612Mono-Regular.ttf");
const B612_MONO_BOLD: &[u8] = include_bytes!("../../../design/fonts/B612Mono-Bold.ttf");
/// The fallback for symbols B612 lacks, such as ⌘.
const NOTO_SANS_SYMBOLS_2: &[u8] =
    include_bytes!("../../../design/fonts/NotoSansSymbols2-Regular.ttf");

const SANS_BOLD: &str = "B612 Bold";
const MONO_BOLD: &str = "B612 Mono Bold";
const SYMBOLS: &str = "Noto Sans Symbols 2";

/// The egui family of `typeface` in the given weight.
pub(crate) fn family(typeface: Typeface, bold: bool) -> FontFamily {
    match (typeface, bold) {
        (Typeface::Sans, false) => FontFamily::Proportional,
        (Typeface::Mono, false) => FontFamily::Monospace,
        (Typeface::Sans, true) => FontFamily::Name(SANS_BOLD.into()),
        (Typeface::Mono, true) => FontFamily::Name(MONO_BOLD.into()),
    }
}

/// Makes B612 the proportional font and B612 Mono the monospace font of `ctx`, and
/// adds their bold weights as named families. Every family falls back to Noto Sans
/// Symbols 2 for a symbol B612 lacks, such as ⌘.
pub(crate) fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::empty();
    fonts.font_data.insert(
        SYMBOLS.to_owned(),
        Arc::new(FontData::from_static(NOTO_SANS_SYMBOLS_2)),
    );
    for (name, data, family) in [
        ("B612", B612, family(Typeface::Sans, false)),
        ("B612 Mono", B612_MONO, family(Typeface::Mono, false)),
        (SANS_BOLD, B612_BOLD, family(Typeface::Sans, true)),
        (MONO_BOLD, B612_MONO_BOLD, family(Typeface::Mono, true)),
    ] {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(data)));
        fonts
            .families
            .insert(family, vec![name.to_owned(), SYMBOLS.to_owned()]);
    }
    ctx.set_fonts(fonts);
}
