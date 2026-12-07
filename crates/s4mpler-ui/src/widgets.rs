//! The custom widgets, one per guideline in `design/components/`.

use std::sync::Arc;

use egui::{
    Align2, CornerRadius, Galley, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
    Widget, WidgetInfo, pos2, vec2,
};

use crate::active_kit;
use crate::kit::{Kit, PadPosition, PadTone};
use crate::tokens::{PAD_BAR_HEIGHT, PAD_DROP_DASH, PAD_DROP_GAP, Tokens, tokens};

/// Corner radius `points`, which the tokens keep to small whole numbers.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "radius tokens are small whole numbers of points"
)]
pub(crate) fn corner(points: f32) -> CornerRadius {
    CornerRadius::same(points.round() as u8)
}

/// A small outlined label for a computer key or shortcut (`design/components/KeyCap.md`).
pub struct KeyCap<'a> {
    key: &'a str,
}

impl<'a> KeyCap<'a> {
    /// A KeyCap showing `key`, the US QWERTY label or a macOS symbol.
    #[must_use]
    pub fn new(key: &'a str) -> Self {
        Self { key }
    }

    fn layout(&self, ui: &Ui, kit: &Kit, tokens: &Tokens) -> (Arc<Galley>, Vec2) {
        let style = tokens.text.key_cap;
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(style.job(self.key, kit.colors.text_3)));
        let width = (galley.size().x + 2.0 * tokens.space.s1).max(style.line_height);
        (galley, vec2(width, style.line_height))
    }

    fn paint(ui: &Ui, rect: Rect, galley: Arc<Galley>, kit: &Kit, tokens: &Tokens) {
        let painter = ui.painter();
        painter.rect_stroke(
            rect,
            corner(tokens.radius.r1),
            Stroke::new(tokens.size.stroke, kit.colors.edge),
            StrokeKind::Inside,
        );
        let text = Align2::CENTER_CENTER
            .anchor_size(rect.center(), galley.size())
            .min;
        painter.galley(text, galley, kit.colors.text_3);
    }
}

impl Widget for KeyCap<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let kit = active_kit(ui.ctx());
        let tokens = tokens();
        let (galley, size) = self.layout(ui, &kit, tokens);
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        if ui.is_rect_visible(rect) {
            Self::paint(ui, rect, galley, &kit, tokens);
        }
        let key = self.key;
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, key));
        response
    }
}

/// What dropping the dragged Pad on this one will do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadDrop {
    /// This Pad is empty: the dragged Chop moves here.
    Move,
    /// This Pad holds a Chop: the two Pads swap.
    Swap,
}

/// Everything a Pad shows. The caller formats the texts; `s4mpler-ui` knows no Project.
#[derive(Clone, Debug, PartialEq)]
pub struct PadState {
    /// The Pad's name, `A1` … `D16`.
    pub name: String,
    /// The label of the Pad's key, e.g. `Q`.
    pub key: String,
    /// The Pad's position in its Bank, which picks its colour.
    pub position: PadPosition,
    /// The Chop's length and active modes, e.g. `3.17 s`; `None` when the Pad is empty.
    pub chop: Option<String>,
    /// The Pad is the selected one.
    pub selected: bool,
    /// A Voice of the Pad is sounding.
    pub sounding: bool,
    /// The Source of the Pad's Chop is missing.
    pub source_missing: bool,
    /// Another Pad is being dragged over this one.
    pub drop: Option<PadDrop>,
}

impl PadState {
    /// An empty, unselected, silent Pad.
    #[must_use]
    pub fn empty(name: &str, key: &str, position: PadPosition) -> Self {
        Self {
            name: name.to_owned(),
            key: key.to_owned(),
            position,
            chop: None,
            selected: false,
            sounding: false,
            source_missing: false,
            drop: None,
        }
    }

    /// The accessible name, e.g. "Pad A4, key 4, Chop 3.17 s".
    fn accessible_name(&self) -> String {
        let mut name = format!("Pad {}, key {}", self.name, self.key);
        if let Some(chop) = &self.chop {
            name.push_str(", Chop ");
            name.push_str(chop);
        }
        if self.source_missing {
            name.push_str(", Source missing");
        }
        name
    }
}

/// One of the 16 playable positions of a Bank (`design/components/Pad.md`), in the
/// compact size of the Chop View. It fills the available width; click selects and plays.
pub struct Pad<'a> {
    state: &'a PadState,
}

impl<'a> Pad<'a> {
    /// A Pad showing `state`.
    #[must_use]
    pub fn new(state: &'a PadState) -> Self {
        Self { state }
    }

    fn paint(&self, ui: &Ui, rect: Rect, kit: &Kit, tokens: &Tokens) {
        let state = self.state;
        let colors = &kit.colors;
        let size = &tokens.size;
        let text = &tokens.text;
        let painter = ui.painter();
        let radius = corner(tokens.radius.r1);
        let pad_color = kit.pad_color(state.position, PadTone::Bright);
        let filled = state.chop.is_some();
        let (name_color, bar_color, detail_color) = if state.source_missing {
            (colors.danger, colors.danger, colors.danger)
        } else if filled {
            (pad_color, pad_color, colors.text)
        } else {
            (colors.text_4, colors.line, colors.text_4)
        };

        painter.rect(
            rect,
            radius,
            kit.pads.base,
            Stroke::new(size.stroke, kit.pads.edge),
            StrokeKind::Inside,
        );
        if state.selected {
            painter.rect_stroke(
                rect,
                radius,
                Stroke::new(size.stroke_strong, colors.text),
                StrokeKind::Inside,
            );
        }
        if state.drop.is_some() {
            let edge = rect.shrink(size.stroke_strong / 2.0);
            let corners = [
                edge.left_top(),
                edge.right_top(),
                edge.right_bottom(),
                edge.left_bottom(),
                edge.left_top(),
            ];
            painter.extend(Shape::dashed_line(
                &corners,
                Stroke::new(size.stroke_strong, colors.text_3),
                PAD_DROP_DASH,
                PAD_DROP_GAP,
            ));
        }

        let inner = rect.shrink(tokens.space.s2);

        // Top row: name on the left; LED, then KeyCap, on the right.
        let name = ui.fonts_mut(|f| f.layout_job(text.body.job(&state.name, name_color)));
        let (cap_galley, cap_size) = KeyCap::new(&state.key).layout(ui, kit, tokens);
        let row_height = cap_size.y.max(name.size().y);
        let row = Rect::from_min_size(inner.min, vec2(inner.width(), row_height));
        painter.galley(
            Align2::LEFT_CENTER
                .anchor_size(row.left_center(), name.size())
                .min,
            name,
            name_color,
        );
        let cap = Align2::RIGHT_CENTER.align_size_within_rect(cap_size, row);
        KeyCap::paint(ui, cap, cap_galley, kit, tokens);
        let led = Rect::from_center_size(
            pos2(
                cap.left() - tokens.space.s2 - size.led / 2.0,
                row.center().y,
            ),
            Vec2::splat(size.led),
        );
        let led_color = if state.sounding {
            kit.lights.on
        } else {
            kit.lights.off
        };
        painter.rect_filled(led, corner(tokens.radius.r0), led_color);

        // The bar in the Pad colour.
        let bar = Rect::from_min_size(
            pos2(inner.left(), row.bottom() + tokens.space.s1),
            vec2(inner.width(), PAD_BAR_HEIGHT),
        );
        painter.rect_filled(bar, corner(tokens.radius.r0), bar_color);

        // Bottom: what a drop will do, or the Chop, or "Empty".
        let detail = match (state.drop, &state.chop) {
            (Some(PadDrop::Move), _) => text.body.job("Drop: move", colors.text_3),
            (Some(PadDrop::Swap), _) => text.body.job("Drop: swap", colors.text_3),
            (None, Some(chop)) => text.value.job(chop, detail_color),
            (None, None) => text.body.job("Empty", detail_color),
        };
        let detail = ui.fonts_mut(|f| f.layout_job(detail));
        painter.galley(
            Align2::LEFT_BOTTOM
                .anchor_size(inner.left_bottom(), detail.size())
                .min,
            detail,
            colors.text,
        );
    }
}

impl Widget for Pad<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let kit = active_kit(ui.ctx());
        let tokens = tokens();
        let size = vec2(ui.available_width(), tokens.size.pad_h);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        if ui.is_rect_visible(rect) {
            self.paint(ui, rect, &kit, tokens);
        }
        let state = self.state;
        response.widget_info(|| {
            WidgetInfo::selected(Role::Button, true, state.selected, state.accessible_name())
        });
        response
    }
}
