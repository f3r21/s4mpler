//! The LedToggle (`design/components/LedToggle.md`): an on/off switch drawn as a
//! button with a square LED.

use egui::{Align2, Rect, Response, Role, Sense, Ui, Vec2, Widget, WidgetInfo, pos2, vec2};

use crate::active_kit;
use crate::choice::{ButtonLook, paint_focus};
use crate::tokens::tokens;
use crate::widgets::{KeyCap, corner};

/// An on/off switch: a `Button` at rest with a 6 px LED, `signal` when on and `line`
/// when off, then the label (`design/components/LedToggle.md`). Click toggles.
pub struct LedToggle<'a> {
    on: &'a mut bool,
    label: &'a str,
    enabled: bool,
    shortcut: Option<&'a str>,
}

impl<'a> LedToggle<'a> {
    /// A LedToggle labelled `label` (its accessible name, in capitals) that toggles `on`.
    #[must_use]
    pub fn new(on: &'a mut bool, label: &'a str) -> Self {
        Self {
            on,
            label,
            enabled: true,
            shortcut: None,
        }
    }

    /// The LedToggle, enabled or not: a setting that arrives in a later milestone is
    /// shown disabled.
    #[must_use]
    pub fn enabled(self, enabled: bool) -> Self {
        Self { enabled, ..self }
    }

    /// The LedToggle showing its shortcut `key` as a KeyCap at its right. Its accessible
    /// name is the label, then the shortcut, e.g. "METRONOME, M".
    #[must_use]
    pub fn shortcut(self, key: &'a str) -> Self {
        Self {
            shortcut: Some(key),
            ..self
        }
    }
}

impl Widget for LedToggle<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let kit = active_kit(ui.ctx());
        let tokens = tokens();
        let Self {
            on,
            label,
            enabled,
            shortcut,
        } = self;
        let style = tokens.text.label;
        let galley =
            ui.fonts_mut(|fonts| fonts.layout_job(style.job(label, egui::Color32::PLACEHOLDER)));
        let led = tokens.size.led;
        let gap = tokens.space.s2;
        let cap = shortcut.map(|key| KeyCap::new(key).layout(ui, &kit, tokens));
        let cap_width = cap.as_ref().map_or(0.0, |(_, size)| size.x + gap);
        let width = gap + led + gap + galley.size().x + gap + cap_width;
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
            // A Button that never latches.
            let look = ButtonLook::of(&kit, &response, enabled, false);
            look.paint(ui, rect, tokens);
            let painter = ui.painter();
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
            painter.galley(text, galley, look.legend);
            if let Some((galley, size)) = cap {
                let at = Align2::RIGHT_CENTER
                    .anchor_size(pos2(rect.right() - gap, rect.center().y), size);
                KeyCap::paint(ui, at, galley, &kit, tokens);
            }
            paint_focus(ui, rect, &response, &kit, tokens);
        }

        let pressed = *on;
        let name = match shortcut {
            Some(key) => format!("{label}, {key}"),
            None => label.to_owned(),
        };
        response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, pressed, &name));
        response
    }
}
