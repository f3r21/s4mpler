//! The Readout (`design/components/Readout.md`): one value with its unit in a recessed
//! box; double-click it to type a value, drag an adjustable one to change it.

use std::ops::RangeInclusive;

use egui::text::{CCursor, CCursorRange};
use egui::{
    Align2, Color32, EventFilter, FocusDirection, Id, Key, Rect, Response, Role, Sense, Stroke,
    StrokeKind, TextEdit, Ui, Widget, WidgetInfo, accesskit, vec2,
};

use crate::active_kit;
use crate::choice::keep_arrows;
use crate::fader::{FINE, requested_steps};
use crate::kit::Kit;
use crate::tokens::{Tokens, tokens};
use crate::unit::Unit;
use crate::widgets::corner;

/// A value being typed into a Readout, kept in egui's memory while the Readout edits.
#[derive(Clone, Debug, Default)]
struct Typing {
    text: String,
    /// The last confirmed text was not a value; the border shows `danger` until the
    /// text is corrected or the edit is cancelled.
    invalid: bool,
    /// The text field has had focus, so losing it now ends the edit.
    focused: bool,
    /// A key began the typing, so focus goes back to the Readout when Return confirms.
    from_key: bool,
}

/// Where the text sits in the box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReadoutAlign {
    /// Alone in a panel.
    #[default]
    Left,
    /// At the end of a Fader.
    Right,
}

/// The value a Readout edits and how.
struct Editable<'a> {
    value: &'a mut f32,
    unit: Unit,
    range: RangeInclusive<f32>,
    adjustable: Option<Adjustable>,
}

/// How a Readout takes the gestures of a Fader.
#[derive(Clone, Copy, Debug)]
struct Adjustable {
    default: f32,
    /// How far a scroll notch or an arrow key moves the value.
    step: f32,
    /// Below it the value is silence, −∞ dB, if it has one.
    silent_below: Option<f32>,
}

impl Adjustable {
    /// `value` on whole tenths of a step, the finest a gesture moves it.
    fn rounded(&self, value: f32) -> f32 {
        let per_unit = 1.0 / (self.step * FINE);
        (value * per_unit).round() / per_unit
    }

    /// The lowest value a gesture sets above silence, in a Readout of `range`.
    fn lowest(&self, range: &RangeInclusive<f32>) -> f32 {
        self.silent_below.unwrap_or(*range.start())
    }

    /// The value `steps` steps (fractions with ⇧) away from `value`.
    fn stepped(&self, value: f32, steps: f32, range: &RangeInclusive<f32>) -> f32 {
        let lowest = self.lowest(range);
        if value == f32::NEG_INFINITY {
            return if steps > 0.0 { lowest } else { value };
        }
        let moved = self.rounded(value + steps * self.step);
        if self.silent_below.is_some() && steps < 0.0 && moved < lowest {
            return f32::NEG_INFINITY;
        }
        moved.clamp(lowest, *range.end())
    }

    /// The value while `response` is dragged, from where the drag started: kept in memory
    /// unrounded, so a slow ⇧-drag moves it too.
    fn dragged(
        &self,
        ui: &Ui,
        response: &Response,
        value: f32,
        range: &RangeInclusive<f32>,
        tokens: &Tokens,
    ) -> f32 {
        let lowest = self.lowest(range);
        let id = response.id.with("drag");
        if response.drag_started() {
            ui.data_mut(|data| data.insert_temp(id, value.max(lowest)));
        }
        let fine = ui.input(|input| input.modifiers.shift);
        let speed = if fine { FINE } else { 1.0 };
        let steps = -response.drag_delta().y / tokens.component.readout_drag_step * speed;
        let from = ui.data(|data| data.get_temp(id)).unwrap_or(value);
        let at = (from + steps * self.step).clamp(lowest, *range.end());
        ui.data_mut(|data| data.insert_temp(id, at));
        if self.silent_below.is_some() && at <= lowest {
            f32::NEG_INFINITY
        } else {
            self.rounded(at)
        }
    }
}

/// One value with its unit in B612 Mono, in a recessed box
/// (`design/components/Readout.md`). It fills the width it is given, or fits its text.
pub struct Readout<'a> {
    name: &'a str,
    text: String,
    align: ReadoutAlign,
    muted: bool,
    live: bool,
    /// As wide as its text, rather than the width it is given.
    fit: bool,
    /// Text after the value in `text-4`, not part of it.
    suffix: Option<String>,
    editable: Option<Editable<'a>>,
}

impl<'a> Readout<'a> {
    /// A Readout named `name` (its accessible name) showing `text`.
    #[must_use]
    pub fn new(name: &'a str, text: impl Into<String>) -> Self {
        Self {
            name,
            text: text.into(),
            align: ReadoutAlign::Left,
            muted: false,
            live: false,
            fit: false,
            suffix: None,
            editable: None,
        }
    }

    /// A Readout named `name` showing `value` in `unit`. Double-click it, or press Space or
    /// Return while it has focus, to type a value: Return or Tab
    /// confirms, clamped to `range`; Esc cancels.
    #[must_use]
    pub fn editable(
        name: &'a str,
        value: &'a mut f32,
        unit: Unit,
        range: RangeInclusive<f32>,
    ) -> Self {
        Self {
            text: unit.format(*value),
            editable: Some(Editable {
                value,
                unit,
                range,
                adjustable: None,
            }),
            ..Self::new(name, "")
        }
    }

    /// The editable Readout also taking the gestures of a Fader, for a value without one:
    /// drag up or down, ⇧-drag for one tenth of the speed, scroll and the arrow keys (when
    /// focused) by `step`, ⌥-click to reset to `default`. The value stays on whole tenths of
    /// `step`, and shows in `text-3` at `default`. Does nothing to a Readout that only shows
    /// a value.
    #[must_use]
    pub fn adjustable(mut self, default: f32, step: f32) -> Self {
        if let Some(editable) = &mut self.editable {
            editable.adjustable = Some(Adjustable {
                default,
                step,
                silent_below: None,
            });
        }
        self
    }

    /// The adjustable Readout whose gestures go from `lowest` straight to silence, −∞ dB.
    #[must_use]
    pub fn silent_below(mut self, lowest: f32) -> Self {
        if let Some(adjustable) = self
            .editable
            .as_mut()
            .and_then(|editable| editable.adjustable.as_mut())
        {
            adjustable.silent_below = Some(lowest);
        }
        self
    }

    /// The Readout with its value in `signal` while what it shows is happening now, as the
    /// transport's Position while a Pattern plays.
    #[must_use]
    pub fn live(self, live: bool) -> Self {
        Self { live, ..self }
    }

    /// The Readout with its text placed by `align`.
    #[must_use]
    pub fn align(self, align: ReadoutAlign) -> Self {
        Self { align, ..self }
    }

    /// The Readout with its value in `text-3`, as a Fader at its default shows it.
    #[must_use]
    pub fn muted(self, muted: bool) -> Self {
        Self { muted, ..self }
    }

    /// The Readout as wide as its text and suffix with `space-2` on each side, as in
    /// a toolbar, rather than the width it is given.
    #[must_use]
    pub fn fit(self) -> Self {
        Self { fit: true, ..self }
    }

    /// The Readout with `suffix` after its text in `text-4`, as the transport time shows
    /// the Source's length. The suffix is not part of the Readout's value.
    #[must_use]
    pub fn suffix(self, suffix: impl Into<String>) -> Self {
        Self {
            suffix: Some(suffix.into()),
            ..self
        }
    }

    /// The id of the text field the Readout of `id` edits in.
    fn field_id(id: Id) -> Id {
        id.with("typing")
    }

    /// Makes the editable Readout whose response has `id` show `text` being typed, all
    /// of it selected, from the next frame on, as a double-click does; `invalid` marks
    /// text that Return could not confirm. Does nothing while it already edits. For
    /// gallery stories.
    pub fn begin_typing(ctx: &egui::Context, id: Id, text: &str, invalid: bool) {
        Self::begin(ctx, id, text, invalid, false);
    }

    /// [`Readout::begin_typing`], begun by a key when `from_key`.
    fn begin(ctx: &egui::Context, id: Id, text: &str, invalid: bool, from_key: bool) {
        if ctx.data(|data| data.get_temp::<Typing>(id)).is_some() {
            return;
        }
        let field = Self::field_id(id);
        let mut state = egui::text_edit::TextEditState::default();
        state.cursor.set_char_range(Some(CCursorRange::two(
            CCursor::new(0),
            CCursor::new(text.chars().count()),
        )));
        state.store(ctx, field);
        ctx.memory_mut(|memory| memory.request_focus(field));
        let typing = Typing {
            text: text.to_owned(),
            invalid,
            focused: false,
            from_key,
        };
        ctx.data_mut(|data| data.insert_temp(id, typing));
        ctx.request_repaint();
    }
}

impl Widget for Readout<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let kit = active_kit(ui.ctx());
        let tokens = tokens();
        let width = if self.fit {
            let shown = format!("{}{}", self.text, self.suffix.as_deref().unwrap_or(""));
            let job = tokens.text.value.job(&shown, kit.colors.text);
            ui.fonts_mut(|fonts| fonts.layout_job(job)).size().x + 2.0 * tokens.space.s2
        } else {
            ui.available_width()
        };
        let size = vec2(width, tokens.size.control_h);
        // One that only shows a value is no control, so keyboard focus passes it by.
        let sense = match &self.editable {
            Some(Editable {
                adjustable: Some(_),
                ..
            }) => Sense::click_and_drag(),
            Some(_) => Sense::click(),
            None => Sense::hover(),
        };
        let (id, rect) = ui.allocate_space(size);
        let sense = if ui.data(|data| data.get_temp::<Typing>(id)).is_some() {
            // The text field stands in for it, so ⇧Tab goes to the control before both.
            Sense::CLICK
        } else {
            sense
        };
        let mut response = ui.interact(rect, id, sense);
        let Self {
            name,
            text,
            align,
            muted,
            live,
            suffix,
            editable,
            ..
        } = self;
        let ink = |muted: bool| {
            if live {
                kit.colors.signal
            } else if muted {
                kit.display.ink_dim
            } else {
                kit.display.ink
            }
        };
        let Some(Editable {
            value,
            unit,
            range,
            adjustable,
        }) = editable
        else {
            if ui.is_rect_visible(rect) {
                paint_box(ui, rect, kit.display.edge, None, &kit, tokens);
                paint_text(
                    ui,
                    rect,
                    &text,
                    suffix.as_deref(),
                    align,
                    ink(muted),
                    &kit,
                    tokens,
                );
            }
            response.widget_info(|| WidgetInfo {
                current_text_value: Some(text.clone()),
                ..WidgetInfo::labeled(Role::TextInput, true, name)
            });
            return response;
        };

        let set = |value: &mut f32, typed: f32| {
            let typed = adjustable.map_or(typed, |adjustable| adjustable.rounded(typed));
            let typed = typed.clamp(*range.start(), *range.end());
            let changed = typed != *value;
            *value = typed;
            changed
        };
        let mut changed = false;
        // Assistive technologies type a value as a SetValue action with text.
        let typed: Vec<String> = ui.input(|input| {
            input
                .accesskit_action_requests(id, accesskit::Action::SetValue)
                .filter_map(|request| match &request.data {
                    Some(accesskit::ActionData::Value(text)) => Some(text.to_string()),
                    _ => None,
                })
                .collect()
        });
        for text in typed {
            if let Some(typed) = unit.parse(&text) {
                changed |= set(value, typed);
            }
        }

        let alt = adjustable.is_some() && ui.input(|input| input.modifiers.alt);
        if let Some(adjustable) = adjustable {
            let before = *value;
            if response.dragged() {
                *value = adjustable.dragged(ui, &response, before, &range, tokens);
            }
            if response.clicked() && alt {
                *value = adjustable.default;
            }
            let arrows = EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..EventFilter::default()
            };
            keep_arrows(ui, &response, arrows);
            let steps = requested_steps(ui, &response);
            if steps != 0.0 {
                *value = adjustable.stepped(*value, steps, &range);
            }
            changed |= *value != before;
        }

        let field = Self::field_id(id);
        if response.double_clicked() && !alt {
            Self::begin_typing(ui.ctx(), id, &unit.bare(*value), false);
        }
        let typing = ui.data(|data| data.get_temp::<Typing>(id));
        let pressed_key = response.has_focus()
            && ui.input(|input| input.key_pressed(Key::Space) || input.key_pressed(Key::Enter));
        if typing.is_none() && pressed_key {
            // The text field shows from the next frame on, so this key isn't typed into it.
            Self::begin(ui.ctx(), id, &unit.bare(*value), false, true);
        }

        if let Some(mut state) = typing {
            let mut done = false;
            // Tab confirms as Return does, then moves the focus. Before the text field is
            // drawn, which is when egui moves the focus on from it.
            let tabbed = ui.memory(|memory| memory.has_focus(field))
                && ui.input(|input| input.key_pressed(Key::Tab));
            if tabbed {
                match unit.parse(&state.text) {
                    Some(typed) => {
                        changed |= set(value, typed);
                        done = true;
                    }
                    None => {
                        state.invalid = true;
                        ui.memory_mut(|memory| memory.move_focus(FocusDirection::None));
                    }
                }
            }
            let border = if state.invalid {
                kit.colors.danger
            } else {
                kit.colors.text
            };
            paint_box(ui, rect, border, Some(kit.colors.text), &kit, tokens);
            let inner = rect.shrink2(vec2(tokens.space.s2, 0.0));
            let style = tokens.text.value;
            let edit = TextEdit::singleline(&mut state.text)
                .id(field)
                .frame(egui::Frame::NONE)
                .font(style.font_id())
                .text_color(kit.display.ink)
                .align(match align {
                    ReadoutAlign::Left => Align2::LEFT_CENTER,
                    ReadoutAlign::Right => Align2::RIGHT_CENTER,
                })
                .desired_width(inner.width());
            let edited = ui.put(inner, edit);
            ui.ctx()
                .accesskit_node_builder(field, |node| node.set_label(name));
            if edited.changed() {
                state.invalid = false;
            }
            if done {
                // Confirmed by Tab.
            } else if edited.has_focus() {
                state.focused = true;
            } else if state.focused {
                if ui.input(|input| input.key_pressed(Key::Enter)) {
                    match unit.parse(&state.text) {
                        Some(typed) => {
                            changed |= set(value, typed);
                            done = true;
                            if state.from_key {
                                response.request_focus();
                            }
                        }
                        None => {
                            state.invalid = true;
                            ui.memory_mut(|memory| memory.request_focus(field));
                        }
                    }
                } else {
                    // Esc, or a click elsewhere, cancels.
                    done = true;
                }
            }
            ui.data_mut(|data| {
                if done {
                    data.remove::<Typing>(id);
                } else {
                    data.insert_temp(id, state);
                }
            });
            if done {
                ui.ctx().request_repaint();
            }
        } else if ui.is_rect_visible(rect) {
            let focus = response.has_focus().then_some(kit.colors.text);
            paint_box(ui, rect, kit.display.edge, focus, &kit, tokens);
            paint_text(
                ui,
                rect,
                &unit.format(*value),
                suffix.as_deref(),
                align,
                ink(adjustable.map_or(muted, |adjustable| *value == adjustable.default)),
                &kit,
                tokens,
            );
        }

        if changed {
            response.mark_changed();
        }
        let shown = unit.format(*value);
        response.widget_info(|| WidgetInfo {
            current_text_value: Some(shown.clone()),
            ..WidgetInfo::labeled(Role::TextInput, true, name)
        });
        ui.ctx().accesskit_node_builder(id, |node| {
            node.add_action(accesskit::Action::SetValue);
            if adjustable.is_some() {
                node.add_action(accesskit::Action::Increment);
                node.add_action(accesskit::Action::Decrement);
            }
        });
        response
    }
}

/// The recessed box with a `border`, and a focus ring of `focus` when it has one.
fn paint_box(
    ui: &Ui,
    rect: Rect,
    border: Color32,
    focus: Option<Color32>,
    kit: &Kit,
    tokens: &Tokens,
) {
    let painter = ui.painter();
    painter.rect(
        rect,
        corner(tokens.radius.r1),
        kit.display.background,
        Stroke::new(tokens.size.stroke, border),
        StrokeKind::Inside,
    );
    if let Some(focus) = focus {
        let width = tokens.size.stroke_strong;
        painter.rect_stroke(
            rect.expand(width),
            corner(tokens.radius.r1),
            Stroke::new(width, focus),
            StrokeKind::Outside,
        );
    }
}

#[expect(clippy::too_many_arguments, reason = "the parts of one Readout")]
fn paint_text(
    ui: &Ui,
    rect: Rect,
    text: &str,
    suffix: Option<&str>,
    align: ReadoutAlign,
    color: Color32,
    kit: &Kit,
    tokens: &Tokens,
) {
    let mut job = tokens.text.value.job(text, color);
    if let Some(suffix) = suffix {
        job.append(suffix, 0.0, tokens.text.value.format(kit.colors.text_4));
    }
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let inner = rect.shrink2(vec2(tokens.space.s2, 0.0));
    let anchor = match align {
        ReadoutAlign::Left => Align2::LEFT_CENTER,
        ReadoutAlign::Right => Align2::RIGHT_CENTER,
    };
    let at = anchor.align_size_within_rect(galley.size(), inner).min;
    ui.painter().galley(at, galley, color);
}
