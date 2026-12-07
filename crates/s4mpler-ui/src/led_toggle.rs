//! The LedToggle (`design/components/LedToggle.md`): an on/off switch drawn as a
//! button with a square LED.

use egui::{
    Align2, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, Widget, WidgetInfo, pos2,
    vec2,
};

use crate::active_kit;
use crate::tokens::tokens;
use crate::widgets::corner;

/// An on/off switch: a `Button` at rest with a 6 px LED, `signal` when on and `line`
/// when off, then the label (`design/components/LedToggle.md`). Click toggles.
pub struct LedToggle<'a> {
    on: &'a mut bool,
    label: &'a str,
    enabled: bool,
}

impl<'a> LedToggle<'a> {
    /// A LedToggle labelled `label` (its accessible name, in capitals) that toggles `on`.
    #[must_use]
    pub fn new(on: &'a mut bool, label: &'a str) -> Self {
        Self {
            on,
            label,
            enabled: true,
        }
    }

    /// The LedToggle, enabled or not: a setting that arrives in a later milestone is
    /// shown disabled.
    #[must_use]
    pub fn enabled(self, enabled: bool) -> Self {
        Self { enabled, ..self }
    }
}

impl Widget for LedToggle<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let kit = active_kit(ui.ctx());
        let tokens = tokens();
        let colors = &kit.colors;
        let caps = &kit.caps;
        let Self { on, label, enabled } = self;
        let style = tokens.text.label;
        let galley = ui.fonts_mut(|fonts| {
            fonts.layout_job(style.job(label, egui::Color32::PLACEHOLDER))
        });
        let led = tokens.size.led;
        let width = tokens.space.s2 + led + tokens.space.s2 + galley.size().x + tokens.space.s2;
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, mut response) =
            ui.allocate_exact_size(vec2(width, tokens.size.control_h), sense);
        if enabled && response.clicked() {
            *on = !*on;
            response.mark_changed();
        }

        if ui.is_rect_visible(rect) {
            // A Button that never latches: rest, hover, pressed or disabled.
            let (fill, border, legend) = if !enabled {
                (caps.base, caps.edge, colors.edge)
            } else if response.is_pointer_button_down_on() {
                (colors.line, caps.edge, caps.legend)
            } else if response.hovered() {
                (caps.base, colors.text_3, caps.legend)
            } else {
                (caps.base, caps.edge, caps.legend)
            };
            let painter = ui.painter();
            painter.rect(
                rect,
                corner(tokens.radius.r1),
                fill,
                Stroke::new(tokens.size.stroke, border),
                StrokeKind::Inside,
            );
            let led_rect = Rect::from_center_size(
                pos2(rect.left() + tokens.space.s2 + led / 2.0, rect.center().y),
                Vec2::splat(led),
            );
            let light = if *on { kit.lights.on } else { kit.lights.off };
            painter.rect_filled(led_rect, corner(tokens.radius.r0), light);
            let text = Align2::LEFT_CENTER
                .anchor_size(
                    pos2(led_rect.right() + tokens.space.s2, rect.center().y),
                    galley.size(),
                )
                .min;
            painter.galley(text, galley, legend);
            if response.has_focus() {
                let width = tokens.size.stroke_strong;
                painter.rect_stroke(
                    rect.expand(width),
                    corner(tokens.radius.r1),
                    Stroke::new(width, colors.text),
                    StrokeKind::Outside,
                );
            }
        }

        let pressed = *on;
        response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, pressed, label));
        response
    }
}
