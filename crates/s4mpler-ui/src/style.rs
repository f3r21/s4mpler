//! The egui style built from the active Kit and the design tokens.

use egui::style::{Selection, TextCursorStyle, WidgetVisuals};
use egui::{CornerRadius, Margin, Shadow, Stroke, Style, TextStyle, Visuals, vec2};

use crate::kit::Kit;
use crate::tokens::Tokens;

/// Sets every colour, size and font of `style` from `kit` and `tokens`, so that egui's own
/// widgets look like the rest of the app.
pub(crate) fn apply(style: &mut Style, kit: &Kit, tokens: &Tokens) {
    let colors = &kit.colors;
    let caps = &kit.caps;
    let stroke = tokens.size.stroke;
    // Corner radii are whole points in egui; `radius-1` is 2 px.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "radius tokens are small whole numbers of points"
    )]
    let corner = CornerRadius::same(tokens.radius.r1.round() as u8);
    let widget = |fill, edge, legend| WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: Stroke::new(stroke, edge),
        corner_radius: corner,
        fg_stroke: Stroke::new(stroke, legend),
        expansion: 0.0,
    };

    let mut visuals = Visuals::dark();
    visuals.override_text_color = None;
    visuals.weak_text_color = Some(colors.text_3);
    visuals.widgets.noninteractive = widget(colors.panel, colors.line, colors.text_2);
    visuals.widgets.inactive = widget(caps.base, caps.edge, caps.legend);
    visuals.widgets.hovered = widget(caps.base, colors.text_3, caps.legend);
    visuals.widgets.active = widget(colors.line, caps.edge, caps.legend);
    visuals.widgets.open = widget(caps.base, caps.edge, caps.legend);
    visuals.selection = Selection {
        bg_fill: colors.line,
        stroke: Stroke::new(stroke, colors.text),
    };
    visuals.ime_composition.active_underline_stroke = Stroke::new(stroke, colors.text);
    visuals.ime_composition.inactive_underline_stroke = Stroke::new(stroke, colors.text_3);
    visuals.hyperlink_color = colors.text;
    visuals.faint_bg_color = colors.raised;
    visuals.extreme_bg_color = colors.readout;
    visuals.text_edit_bg_color = Some(colors.readout);
    visuals.code.bg_color = colors.readout;
    visuals.code.stroke = Stroke::new(stroke, colors.line);
    visuals.code.text_color = Some(colors.text);
    visuals.code.corner_radius = corner;
    visuals.warn_fg_color = colors.signal;
    visuals.error_fg_color = colors.danger;
    visuals.window_corner_radius = corner;
    visuals.window_shadow = Shadow::NONE;
    visuals.window_fill = colors.panel;
    visuals.window_stroke = Stroke::new(stroke, colors.line);
    visuals.menu_corner_radius = corner;
    visuals.panel_fill = colors.ground;
    visuals.popup_shadow = Shadow::NONE;
    visuals.text_cursor = TextCursorStyle {
        stroke: Stroke::new(tokens.size.stroke_strong, colors.text),
        ..TextCursorStyle::default()
    };
    visuals.grid.stripe_fill = Some(colors.panel);
    visuals.table.stripe_fill = Some(colors.panel);
    visuals.table.header_fill = colors.panel;
    visuals.table.hovered_row_fill = Some(colors.raised);
    visuals.table.selected_row_fill = Some(colors.line);
    visuals.table.outer_stroke = Stroke::new(stroke, colors.line);
    visuals.table.header_stroke = Stroke::new(stroke, colors.line);
    visuals.table.row_stroke = Stroke::NONE;
    visuals.table.column_stroke = Stroke::NONE;
    visuals.table.resize_stroke = Some(Stroke::new(stroke, colors.edge));
    style.visuals = visuals;

    let text = &tokens.text;
    style.text_styles = [
        (TextStyle::Small, text.label.font_id()),
        (TextStyle::Body, text.body.font_id()),
        (TextStyle::Button, text.body.font_id()),
        (TextStyle::Monospace, text.value.font_id()),
        (TextStyle::Heading, text.title.font_id()),
    ]
    .into();

    let space = &tokens.space;
    style.spacing.item_spacing = vec2(space.s2, space.s2);
    style.spacing.button_padding = vec2(space.s2, space.s1);
    style.spacing.interact_size.y = tokens.size.control_h;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "spacing tokens are small whole numbers of points"
    )]
    let panel_padding = Margin::same(space.s4 as i8);
    style.spacing.window_margin = panel_padding;
    style.spacing.menu_margin = panel_padding;
}
