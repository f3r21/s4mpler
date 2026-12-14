//! The custom widgets, one per guideline in `design/components/`.

use std::sync::Arc;

use egui::{
    Align2, Color32, CornerRadius, Galley, Painter, Rect, Response, Role, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2, Widget, WidgetInfo, pos2, vec2,
};

use crate::active_kit;
use crate::choice::paint_focus;
use crate::kit::{Kit, PadPosition, PadTone};
use crate::tokens::{Tokens, tokens};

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

    pub(crate) fn layout(&self, ui: &Ui, kit: &Kit, tokens: &Tokens) -> (Arc<Galley>, Vec2) {
        let style = tokens.text.key_cap;
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(style.job(self.key, kit.colors.text_3)));
        let width = (galley.size().x + 2.0 * tokens.space.s1).max(style.line_height);
        (galley, vec2(width, style.line_height))
    }

    pub(crate) fn paint(ui: &Ui, rect: Rect, galley: Arc<Galley>, kit: &Kit, tokens: &Tokens) {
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

/// A row of keys, each a [`KeyCap`] followed by what it does in capitals
/// (`design/components/KeyLegend.md`).
pub struct KeyLegend<'a> {
    keys: &'a [(&'a str, &'a str)],
}

impl<'a> KeyLegend<'a> {
    /// A legend of `keys`: each the key's cap and what it does, e.g. `("T", "TAP")`.
    #[must_use]
    pub fn new(keys: &'a [(&'a str, &'a str)]) -> Self {
        Self { keys }
    }
}

impl Widget for KeyLegend<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let kit = active_kit(ui.ctx());
        let tokens = tokens();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = tokens.space.s4;
            for &(key, action) in self.keys {
                let cap = KeyCap::new(key);
                let (cap_galley, cap_size) = cap.layout(ui, &kit, tokens);
                let text = ui.fonts_mut(|fonts| {
                    fonts.layout_job(tokens.text.label.job(action, kit.colors.text_4))
                });
                let height = cap_size.y.max(text.size().y);
                let size = vec2(cap_size.x + tokens.space.s2 + text.size().x, height);
                let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
                if ui.is_rect_visible(rect) {
                    let cap_rect = Align2::LEFT_CENTER.anchor_size(rect.left_center(), cap_size);
                    KeyCap::paint(ui, cap_rect, cap_galley, &kit, tokens);
                    let at = pos2(cap_rect.right() + tokens.space.s2, rect.center().y);
                    let text_at = Align2::LEFT_CENTER.anchor_size(at, text.size()).min;
                    ui.painter().galley(text_at, text, kit.colors.text_4);
                }
                let name = format!("{key} {action}");
                response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &name));
            }
        })
        .response
    }
}

/// What the gestures of a view do (`design/components/GestureLegend.md`), as many to a line as
/// fit.
pub struct GestureLegend<'a> {
    gestures: &'a [(&'a str, &'a str)],
}

impl<'a> GestureLegend<'a> {
    /// A legend of `gestures`: each the gesture and what it does, e.g.
    /// `("CLICK ROW", "SELECT PAD")`.
    #[must_use]
    pub fn new(gestures: &'a [(&'a str, &'a str)]) -> Self {
        Self { gestures }
    }
}

impl Widget for GestureLegend<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let kit = active_kit(ui.ctx());
        let tokens = tokens();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(tokens.space.s4, tokens.space.s1);
            // Nothing here is a control, whose height a line would get.
            ui.spacing_mut().interact_size.y = 0.0;
            ui.set_row_height(tokens.text.label.line_height);
            for (gesture, effect) in self.gestures {
                let text = format!("{gesture} · {effect}");
                let text = tokens.text.label.job(&text, kit.colors.text_4);
                // Extended, so no gesture breaks across two lines.
                ui.add(egui::Label::new(text).extend());
            }
        })
        .response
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
    /// The Chop's length, e.g. `3.17 s`; `None` when the Pad is empty.
    pub chop: Option<String>,
    /// The Pad's active modes, e.g. `Gate · Loop`, shown after the Chop's length.
    pub modes: String,
    /// The Chop's waveform, drawn by the large size: the lowest and highest sample of
    /// each column, from −1 to 1, left to right. Empty when there is none to draw.
    pub waveform: Arc<[[f32; 2]]>,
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
            modes: String::new(),
            waveform: Arc::new([]),
            selected: false,
            sounding: false,
            source_missing: false,
            drop: None,
        }
    }

    /// The accessible name, e.g. "Pad A4, key 4, Chop 3.17 s", and while another Pad is
    /// dragged over it, what the drop will do: "Pad A4, key 4, Drop: move".
    fn accessible_name(&self) -> String {
        let mut name = format!("Pad {}, key {}", self.name, self.key);
        if let Some(chop) = &self.chop {
            name.push_str(", Chop ");
            name.push_str(chop);
            if !self.modes.is_empty() {
                name.push(' ');
                name.push_str(&self.modes);
            }
        }
        if self.source_missing {
            name.push_str(", Source missing");
        }
        match self.drop {
            Some(PadDrop::Move) => name.push_str(", Drop: move"),
            Some(PadDrop::Swap) => name.push_str(", Drop: swap"),
            None => {}
        }
        name
    }
}

/// The two sizes of a Pad (`design/components/Pad.md`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PadSize {
    /// The Chop View's Pad, `pad-h` tall.
    #[default]
    Compact,
    /// The Play View's Pad, which adds the Chop's waveform.
    Large,
}

/// One of the 16 playable positions of a Bank (`design/components/Pad.md`). It fills
/// the available width; click selects and plays. It senses drags too, for the caller to
/// move Chops between Pads with egui's drag-and-drop.
pub struct Pad<'a> {
    state: &'a PadState,
    size: PadSize,
}

impl<'a> Pad<'a> {
    /// A compact Pad showing `state`.
    #[must_use]
    pub fn new(state: &'a PadState) -> Self {
        Self {
            state,
            size: PadSize::Compact,
        }
    }

    /// The Pad in `size`.
    #[must_use]
    pub fn size(self, size: PadSize) -> Self {
        Self { size, ..self }
    }

    /// A Pad's height in `size`.
    #[must_use]
    pub fn height(size: PadSize) -> f32 {
        match size {
            PadSize::Compact => tokens().size.pad_h,
            PadSize::Large => tokens().component.pad_h_large,
        }
    }

    fn paint(&self, ui: &Ui, rect: Rect, kit: &Kit, tokens: &Tokens) {
        let state = self.state;
        let colors = &kit.colors;
        let size = &tokens.size;
        let text = &tokens.text;
        let painter = ui.painter();
        let radius = corner(tokens.radius.r1);
        // M1-AC-28: the Chop's colour (bar, waveform) takes the bright tone only on the
        // selected Pad. The name stays bright: text needs 4.5:1, the dim tones reach 3.6:1.
        let chop_tone = if state.selected {
            PadTone::Bright
        } else {
            PadTone::Dim
        };
        let filled = state.chop.is_some();
        let (name_color, bar_color, detail_color) = if state.source_missing {
            (colors.danger, colors.danger, colors.danger)
        } else if filled {
            (
                kit.pad_color(state.position, PadTone::Bright),
                kit.pad_color(state.position, chop_tone),
                colors.text,
            )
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
                tokens.component.pad_drop_dash,
                tokens.component.pad_drop_gap,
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

        // What a drop will do, or the Chop, or "Empty".
        let detail = match (state.drop, &state.chop) {
            (Some(PadDrop::Move), _) => text.body.job("Drop: move", colors.text_3),
            (Some(PadDrop::Swap), _) => text.body.job("Drop: swap", colors.text_3),
            (None, Some(chop)) if state.modes.is_empty() => text.value.job(chop, detail_color),
            (None, Some(chop)) => match self.size {
                PadSize::Compact => {
                    let detail = format!("{chop} {}", state.modes);
                    text.value.job(&detail, detail_color)
                }
                PadSize::Large => {
                    let color = if state.source_missing {
                        detail_color
                    } else {
                        colors.text_3
                    };
                    let chop = text.value.job(chop, detail_color);
                    let format = text.value_sm.format(color);
                    with_modes(ui, chop, &state.modes, &format, inner.width())
                }
            },
            (None, None) => text.body.job("Empty", detail_color),
        };
        let mut detail = one_line(detail, inner.width());
        if self.size == PadSize::Large {
            // `with_modes` broke it into lines that fit.
            detail.wrap.max_rows = usize::MAX;
        }
        let detail = ui.fonts_mut(|f| f.layout_job(detail));
        let below_row = row.bottom() + tokens.space.s1;
        let bar_at = |top: f32| {
            Rect::from_min_size(
                pos2(inner.left(), top),
                vec2(inner.width(), tokens.component.pad_bar_h),
            )
        };

        match (self.size, filled) {
            // Compact: the bar under the top row, the detail at the bottom.
            (PadSize::Compact, _) => {
                painter.rect_filled(bar_at(below_row), corner(tokens.radius.r0), bar_color);
                painter.galley(
                    Align2::LEFT_BOTTOM
                        .anchor_size(inner.left_bottom(), detail.size())
                        .min,
                    detail,
                    colors.text,
                );
            }
            // Large with a Chop: the waveform under the top row, the detail under it.
            (PadSize::Large, true) => {
                // Lower when the modes need the room.
                let detail_h = detail.size().y + tokens.space.s2;
                let room = inner.bottom() - below_row - detail_h;
                let well = Rect::from_min_size(
                    pos2(inner.left(), below_row),
                    vec2(inner.width(), room.min(tokens.component.pad_waveform_h)),
                );
                painter.rect_filled(well, corner(tokens.radius.r0), kit.display.background);
                paint_waveform(painter, well, &state.waveform, bar_color, size.stroke);
                let detail_at = pos2(inner.left(), well.bottom() + tokens.space.s2);
                painter.galley(detail_at, detail, colors.text);
            }
            // Large and empty: the bar just above the detail at the bottom.
            (PadSize::Large, false) => {
                let detail_top = inner.bottom() - detail.size().y;
                let bar = bar_at(detail_top - tokens.space.s1 - tokens.component.pad_bar_h);
                painter.rect_filled(bar, corner(tokens.radius.r0), bar_color);
                painter.galley(pos2(inner.left(), detail_top), detail, colors.text);
            }
        }
    }
}

/// `chop`, a Chop's length, with every mode of `modes` after it in `format`: each on the same
/// line while it fits `width`, or else on a new one, without the `·` between them.
fn with_modes(
    ui: &Ui,
    chop: egui::text::LayoutJob,
    modes: &str,
    format: &egui::TextFormat,
    width: f32,
) -> egui::text::LayoutJob {
    let mut job = chop;
    let mut before = " ";
    for mode in modes.split(" · ") {
        let mut longer = job.clone();
        longer.append(&format!("{before}{mode}"), 0.0, format.clone());
        if ui.fonts_mut(|f| f.layout_job(longer.clone())).size().x > width {
            longer = job;
            longer.append(&format!("\n{mode}"), 0.0, format.clone());
        }
        job = longer;
        before = " · ";
    }
    job
}

/// `job` kept to one line of at most `width`, ending in "…" when it is longer.
pub(crate) fn one_line(mut job: egui::text::LayoutJob, width: f32) -> egui::text::LayoutJob {
    job.wrap.max_width = width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job
}

/// Draws `waveform` across `well` in `color`: one vertical line per `stroke` of width,
/// from the lowest to the highest sample of the column under it.
fn paint_waveform(
    painter: &Painter,
    well: Rect,
    waveform: &[[f32; 2]],
    color: Color32,
    stroke: f32,
) {
    let Some(last) = waveform.len().checked_sub(1) else {
        return;
    };
    let half = well.height() / 2.0;
    let middle = well.center().y;
    let mut x = well.left() + stroke / 2.0;
    while x < well.right() {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "a column index from a non-negative fraction of a short slice"
        )]
        let column = ((x - well.left()) / well.width() * waveform.len() as f32) as usize;
        let [low, high] = waveform[column.min(last)];
        let top = middle - high.clamp(-1.0, 1.0) * half;
        let bottom = (middle - low.clamp(-1.0, 1.0) * half).max(top + stroke);
        painter.line_segment([pos2(x, top), pos2(x, bottom)], Stroke::new(stroke, color));
        x += stroke;
    }
}

impl Widget for Pad<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let kit = active_kit(ui.ctx());
        let tokens = tokens();
        let size = vec2(ui.available_width(), Self::height(self.size));
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        if ui.is_rect_visible(rect) {
            self.paint(ui, rect, &kit, tokens);
            paint_focus(ui, rect, &response, &kit, tokens);
        }
        let state = self.state;
        response.widget_info(|| {
            WidgetInfo::selected(Role::Button, true, state.selected, state.accessible_name())
        });
        response
    }
}
