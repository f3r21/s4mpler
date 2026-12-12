//! The look of s4mpler: the active Kit (ADR-0013), the design tokens, the bundled fonts
//! and every custom widget (ADR-0012). No audio, no Project types.
//!
//! Call [`install`] once on a new egui context. Widgets read their colours from
//! [`active_kit`] every frame, so [`set_kit`] changes the whole look from the next frame.

mod button;
mod choice;
mod fader;
mod fonts;
mod kit;
mod led_toggle;
mod readout;
mod source_item;
mod style;
mod tokens;
mod unit;
mod waveform;
mod widgets;

use std::sync::{Arc, LazyLock};

pub use button::{Button, Glyph};
pub use choice::{Choice, Segmented, Select};
pub use fader::Fader;
pub use kit::{
    CapMaterial, CapProfile, Caps, Display, DisplayStyle, Glow, Kit, KitColors, KitError,
    LightShape, Lights, PadMaterial, PadOverride, PadPalette, PadPosition, PadSet, PadTone, Pulse,
    Shell, Texture, TextureMode, Travel,
};
pub use led_toggle::LedToggle;
pub use readout::{Readout, ReadoutAlign};
pub use source_item::{SourceItem, SourceItemState};
pub use tokens::{
    BUTTON_GLYPH, CHOP_STRIP_ENTRY_MAX_WIDTH, CHOP_STRIP_HEIGHT, FADER_LABEL_WIDTH,
    FADER_READOUT_WIDTH, FADER_THUMB_HEIGHT, FADER_TICK_HEIGHT, OVERVIEW_HEIGHT,
    OVERVIEW_MARKER_HEIGHT, PAD_BAR_HEIGHT, PAD_DROP_DASH, PAD_DROP_GAP, PAD_H_LARGE,
    PAD_WAVEFORM_HEIGHT, Radius, SELECT_GLYPH, SOURCE_LIST_WIDTH, Sizes, Spacing, Tokens,
    TypeStyle, TypeStyles, Typeface, ZOOM_HEIGHT, ZOOM_MIN_HEIGHT, ZOOM_RULER_SPACING,
    ZOOM_TAB_HEIGHT, ZOOM_TAB_WIDTH, ZOOM_TINT, tokens,
};
pub use unit::Unit;
pub use waveform::{
    ChopEdge, ChopMark, ChopStrip, ChopStripEntry, EdgeDrag, Overview, OverviewState, ViewResponse,
    WaveFrame, Waveform, ZOOM_MIN_FRAMES, Zoom, ZoomState, focus_uses_press_keys, scrolled, zoomed,
};
pub use widgets::{KeyCap, KeyLegend, Pad, PadDrop, PadSize, PadState};

/// Where the active Kit lives in the egui context's memory.
fn kit_id() -> egui::Id {
    egui::Id::unique("s4mpler-ui::active-kit")
}

/// Loads the fonts into `ctx` and makes the Instrument Kit its active Kit.
pub fn install(ctx: &egui::Context) {
    fonts::install(ctx);
    ctx.set_theme(egui::Theme::Dark);
    set_kit(ctx, Kit::instrument());
}

/// Makes `kit` the active Kit of `ctx`: every widget and egui's own style use it from the
/// next frame on.
pub fn set_kit(ctx: &egui::Context, kit: Kit) {
    let unpainted = kit.unpainted_variants();
    if !unpainted.is_empty() {
        tracing::info!(
            kit = %kit.id,
            parts = ?unpainted,
            "Kit parts other than Instrument's are painted as Instrument's until M7"
        );
    }
    let kit = Arc::new(kit);
    ctx.all_styles_mut(|style| style::apply(style, &kit, tokens()));
    ctx.data_mut(|data| data.insert_temp(kit_id(), kit));
    ctx.request_repaint();
}

/// The active Kit of `ctx`; the Instrument Kit if [`install`] has not run.
#[must_use]
pub fn active_kit(ctx: &egui::Context) -> Arc<Kit> {
    static INSTRUMENT: LazyLock<Arc<Kit>> = LazyLock::new(|| Arc::new(Kit::instrument()));
    ctx.data(|data| data.get_temp(kit_id()))
        .unwrap_or_else(|| Arc::clone(&INSTRUMENT))
}
