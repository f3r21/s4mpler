//! The Fader (`design/components/Fader.md`): a label, a horizontal track with a thumb,
//! and the value in a Readout.

use std::ops::RangeInclusive;

use egui::{
    Align2, Color32, Event, EventFilter, Id, Key, Modifiers, MouseWheelUnit, Rect, Response, Role,
    Sense, Stroke, Ui, Widget, WidgetInfo, accesskit, pos2, vec2,
};

use crate::active_kit;
use crate::choice::keep_arrows;
use crate::readout::{Readout, ReadoutAlign};
use crate::tokens::tokens;
use crate::unit::Unit;
use crate::widgets::corner;

/// Steps of the track a scroll notch or an arrow key moves on a logarithmic Fader.
const LOG_STEPS: f32 = 100.0;
/// How much slower ⇧ makes a drag, a scroll or an arrow key.
pub(crate) const FINE: f32 = 0.1;
/// How near to where a drag started, on the track from 0 to 1, it is back there: more than
/// rounding adds up to, and less than the finest move.
const SAME_POSITION: f32 = 1e-5;

/// How the track's positions map to values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scale {
    Linear,
    Logarithmic,
}

/// A horizontal parameter control: label, track with a thumb, and the value in a
/// Readout (`design/components/Fader.md`). It fills the available width.
///
/// Drag the track to change the value, ⇧-drag for one tenth of the speed; scroll and
/// the arrow keys (when focused) step it; double-click or ⌥-click resets it to its
/// default; double-click the Readout to type a value.
pub struct Fader<'a> {
    name: &'a str,
    value: &'a mut f32,
    range: RangeInclusive<f32>,
    unit: Unit,
    default: f32,
    step: Option<f32>,
    scale: Scale,
    bipolar: bool,
    integer: bool,
    silent_at_min: bool,
    color: Option<Color32>,
}

impl<'a> Fader<'a> {
    /// A Fader labelled `name` (also its accessible name, in capitals) that sets
    /// `value`, in `unit`, within `range`.
    #[must_use]
    pub fn new(name: &'a str, value: &'a mut f32, range: RangeInclusive<f32>, unit: Unit) -> Self {
        Self {
            name,
            value,
            default: *range.start(),
            range,
            unit,
            step: None,
            scale: Scale::Linear,
            bipolar: false,
            integer: false,
            silent_at_min: false,
            color: None,
        }
    }

    /// The Fader filling from a centre tick at zero rather than from the left: pan,
    /// tune, cents.
    #[must_use]
    pub fn bipolar(self) -> Self {
        Self {
            bipolar: true,
            ..self
        }
    }

    /// The Fader with positions spread on a logarithmic scale: cutoff.
    #[must_use]
    pub fn log(self) -> Self {
        Self {
            scale: Scale::Logarithmic,
            ..self
        }
    }

    /// The value a reset returns to; the lowest value unless set.
    #[must_use]
    pub fn default_value(self, default: f32) -> Self {
        Self { default, ..self }
    }

    /// How far a scroll notch or an arrow key moves a linear Fader, in its unit; a
    /// hundredth of the range unless set.
    #[must_use]
    pub fn step(self, step: f32) -> Self {
        Self {
            step: Some(step),
            ..self
        }
    }

    /// The Fader holding whole numbers only.
    #[must_use]
    pub fn integer(self) -> Self {
        Self {
            integer: true,
            ..self
        }
    }

    /// The Fader whose leftmost position is silence, −∞ dB, below the range: volume.
    #[must_use]
    pub fn silent_at_min(self) -> Self {
        Self {
            silent_at_min: true,
            ..self
        }
    }

    /// The Fader whose track fills in `color`, the Pad's colour; `text-3` unless set.
    #[must_use]
    pub fn color(self, color: Color32) -> Self {
        Self {
            color: Some(color),
            ..self
        }
    }

    /// The lowest value the Fader holds.
    fn lowest(&self) -> f32 {
        if self.silent_at_min {
            f32::NEG_INFINITY
        } else {
            *self.range.start()
        }
    }

    /// `value` held to the Fader's values.
    fn held(&self, value: f32) -> f32 {
        let value = if self.integer { value.round() } else { value };
        if value.is_nan() {
            return *self.value;
        }
        value.clamp(self.lowest(), *self.range.end())
    }

    /// Where `value` sits on the track, from 0 to 1.
    fn position(&self, value: f32) -> f32 {
        let (low, high) = (*self.range.start(), *self.range.end());
        if value == f32::NEG_INFINITY {
            return 0.0;
        }
        let position = match self.scale {
            Scale::Linear => (value - low) / (high - low),
            Scale::Logarithmic => (value / low).ln() / (high / low).ln(),
        };
        position.clamp(0.0, 1.0)
    }

    /// The value at `position` on the track, from 0 to 1.
    fn value_at(&self, position: f32) -> f32 {
        let (low, high) = (*self.range.start(), *self.range.end());
        if self.silent_at_min && position <= 0.0 {
            return f32::NEG_INFINITY;
        }
        let position = position.clamp(0.0, 1.0);
        let value = match self.scale {
            Scale::Linear => low + position * (high - low),
            Scale::Logarithmic => low * (high / low).powf(position),
        };
        self.held(value)
    }

    /// The value `steps` steps (fractions with ⇧) away from the current one.
    fn stepped(&self, steps: f32) -> f32 {
        let value = *self.value;
        match self.scale {
            Scale::Logarithmic => self.value_at(self.position(value) + steps / LOG_STEPS),
            Scale::Linear => {
                let (low, high) = (*self.range.start(), *self.range.end());
                if value == f32::NEG_INFINITY {
                    return if steps > 0.0 { low } else { value };
                }
                let step = self.step.unwrap_or((high - low) / 100.0);
                let mut moved = value + steps * step;
                if self.integer && moved.round() == value {
                    // A fine step on whole numbers still moves by one.
                    moved = value + steps.signum();
                }
                if self.silent_at_min && moved < low {
                    return f32::NEG_INFINITY;
                }
                self.held(moved)
            }
        }
    }
}

/// Steps asked for this frame: arrow keys while focused, scroll notches while hovered,
/// and Increment / Decrement actions; fractions of a step with ⇧. A trackpad's many small
/// moves add up to notches.
pub(crate) fn requested_steps(ui: &Ui, response: &Response) -> f32 {
    let id = response.id;
    let focused = response.has_focus();
    let hovered = response.hovered();
    let scroll_id = id.with("scroll");
    // The points scrolled since the last whole notch.
    let mut scrolled: f32 = ui.data(|data| data.get_temp(scroll_id)).unwrap_or(0.0);
    let notch = ui
        .ctx()
        .options(|options| options.input_options.line_scroll_speed);
    let steps = ui.input_mut(|input| {
        let mut steps = 0.0;
        if focused {
            for (key, sign) in [
                (Key::ArrowRight, 1.0),
                (Key::ArrowUp, 1.0),
                (Key::ArrowLeft, -1.0),
                (Key::ArrowDown, -1.0),
            ] {
                // ⇧ first: matching ignores an extra ⇧.
                let fine = input.count_and_consume_key(Modifiers::SHIFT, key) as f32;
                let coarse = input.count_and_consume_key(Modifiers::NONE, key) as f32;
                steps += sign * (coarse + fine * FINE);
            }
        }
        if hovered {
            let scale = if input.modifiers.shift { FINE } else { 1.0 };
            for event in &input.events {
                if let Event::MouseWheel { unit, delta, .. } = event {
                    // macOS makes a ⇧-scroll of a wheel horizontal.
                    let sideways = input.modifiers.shift && delta.y == 0.0;
                    let delta = if sideways { delta.x } else { delta.y };
                    if *unit == MouseWheelUnit::Point {
                        scrolled += delta;
                        let notches = (scrolled / notch).trunc();
                        scrolled -= notches * notch;
                        steps += notches * scale;
                    } else if delta != 0.0 {
                        steps += delta.signum() * scale;
                    }
                }
            }
        } else {
            scrolled = 0.0;
        }
        steps += input.num_accesskit_action_requests(id, accesskit::Action::Increment) as f32;
        steps -= input.num_accesskit_action_requests(id, accesskit::Action::Decrement) as f32;
        steps
    });
    ui.data_mut(|data| data.insert_temp(scroll_id, scrolled));
    steps
}

/// The value assistive technologies set this frame, if any.
fn requested_value(ui: &Ui, id: Id) -> Option<f32> {
    ui.input(|input| {
        input
            .accesskit_action_requests(id, accesskit::Action::SetValue)
            .filter_map(|request| match request.data {
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "Pad Settings are f32; AccessKit speaks f64"
                )]
                Some(accesskit::ActionData::NumericValue(value)) => Some(value as f32),
                _ => None,
            })
            .last()
    })
}

impl Widget for Fader<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let kit = active_kit(ui.ctx());
        let tokens = tokens();
        let height = tokens.size.control_h;
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let label = Rect::from_min_size(row.min, vec2(tokens.component.fader_label_w, height));
        let readout = Rect::from_min_max(
            pos2(row.right() - tokens.component.fader_readout_w, row.top()),
            row.max,
        );
        let track = Rect::from_min_max(
            pos2(label.right() + tokens.space.s2, row.top()),
            pos2(readout.left() - tokens.space.s4, row.bottom()),
        );
        let id = ui.scope_id().with(("fader", self.name));
        let mut response = ui.interact(track, id, Sense::click_and_drag());
        let before = *self.value;

        // Drag: relative to where the drag started, from a position kept in memory so
        // whole-number Faders still move under a slow ⇧-drag. Back where it started, the value
        // is exactly the one it had, which its position gives only nearly.
        let drag_id = id.with("position");
        let start_id = id.with("start");
        if response.drag_started() {
            let position = self.position(*self.value);
            ui.data_mut(|data| {
                data.insert_temp(drag_id, position);
                data.insert_temp(start_id, (position, *self.value));
            });
        }
        if response.dragged() {
            let fine = ui.input(|input| input.modifiers.shift);
            let delta = response.drag_delta().x / track.width().max(1.0);
            let delta = if fine { delta * FINE } else { delta };
            let position = ui
                .data(|data| data.get_temp::<f32>(drag_id))
                .unwrap_or_else(|| self.position(*self.value))
                + delta;
            let position = position.clamp(0.0, 1.0);
            ui.data_mut(|data| data.insert_temp(drag_id, position));
            let start = ui.data(|data| data.get_temp::<(f32, f32)>(start_id));
            *self.value = match start {
                // A value below the track starts at its left end, which is silence.
                Some((start, value))
                    if (position - start).abs() < SAME_POSITION && value >= *self.range.start() =>
                {
                    value
                }
                _ => self.value_at(position),
            };
        }

        let reset = response.double_clicked()
            || (response.clicked() && ui.input(|input| input.modifiers.alt));
        if reset {
            *self.value = self.default;
        }

        let arrows = EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            ..EventFilter::default()
        };
        keep_arrows(ui, &response, arrows);
        let steps = requested_steps(ui, &response);
        if steps != 0.0 {
            *self.value = self.stepped(steps);
        }
        if let Some(value) = requested_value(ui, id) {
            *self.value = self.held(value);
        }

        let range = self.lowest()..=*self.range.end();
        let at_default = *self.value == self.default;
        let readout_changed = ui
            .put(
                readout,
                Readout::editable(self.name, self.value, self.unit, range)
                    .align(ReadoutAlign::Right)
                    .muted(at_default),
            )
            .changed();
        if readout_changed {
            *self.value = self.held(*self.value);
        }

        if ui.is_rect_visible(row) {
            let colors = &kit.colors;
            let painter = ui.painter();
            // Dragging looks like rest: the thumb and the Readout follow the pointer.
            let label_color = colors.text_2;
            let galley = ui
                .fonts_mut(|fonts| fonts.layout_job(tokens.text.label.job(self.name, label_color)));
            painter.galley(
                Align2::LEFT_CENTER
                    .anchor_size(label.left_center(), galley.size())
                    .min,
                galley,
                label_color,
            );

            let thumb_width = tokens.size.fader_thumb;
            let travel = track.shrink2(vec2(thumb_width / 2.0, 0.0));
            let x_at = |position: f32| travel.left() + position * travel.width();
            let groove = Rect::from_center_size(
                track.center(),
                vec2(track.width(), tokens.size.fader_track),
            );
            painter.rect_filled(groove, corner(tokens.radius.r0), colors.line);
            let thumb_x = x_at(self.position(*self.value));
            let origin = if self.bipolar {
                x_at(self.position(0.0))
            } else {
                groove.left()
            };
            let fill =
                Rect::from_x_y_ranges(origin.min(thumb_x)..=origin.max(thumb_x), groove.y_range());
            painter.rect_filled(
                fill,
                corner(tokens.radius.r0),
                self.color.unwrap_or(colors.text_3),
            );
            if self.bipolar {
                painter.vline(
                    origin,
                    Rect::from_center_size(
                        pos2(origin, track.center().y),
                        vec2(0.0, tokens.component.fader_tick_h),
                    )
                    .y_range(),
                    Stroke::new(tokens.size.stroke, colors.edge),
                );
            }
            let thumb = Rect::from_center_size(
                pos2(thumb_x, track.center().y),
                vec2(thumb_width, tokens.component.fader_thumb_h),
            );
            painter.rect_filled(thumb, corner(tokens.radius.r0), colors.text);
            if response.has_focus() {
                let width = tokens.size.stroke_strong;
                painter.rect_stroke(
                    thumb.expand(width),
                    corner(tokens.radius.r1),
                    Stroke::new(width, colors.text),
                    egui::StrokeKind::Outside,
                );
            }
        }

        if *self.value != before || readout_changed {
            response.mark_changed();
        }
        let value = *self.value;
        let text = self.unit.format(value);
        let name = self.name;
        response.widget_info(|| WidgetInfo {
            value: Some(f64::from(value)),
            current_text_value: Some(text.clone()),
            ..WidgetInfo::labeled(Role::Slider, true, name)
        });
        let (low, high) = (f64::from(self.lowest()), f64::from(*self.range.end()));
        ui.ctx().accesskit_node_builder(id, |node| {
            if low.is_finite() {
                node.set_min_numeric_value(low);
            }
            node.set_max_numeric_value(high);
            node.add_action(accesskit::Action::SetValue);
            node.add_action(accesskit::Action::Increment);
            node.add_action(accesskit::Action::Decrement);
        });
        response
    }
}
