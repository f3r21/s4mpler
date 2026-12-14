//! Widgets that choose one value out of several: `Segmented` and `Select`
//! (`design/components/Segmented.md`, `design/components/Select.md`), and the `Button`
//! look their parts share (`design/components/Button.md`).

use egui::{
    Align2, Color32, EventFilter, Frame, Key, Popup, Pos2, Rect, Response, Role, Sense, Shape,
    Stroke, StrokeKind, Ui, Vec2, Widget, WidgetInfo, accesskit, pos2, vec2,
};

use crate::active_kit;
use crate::kit::Kit;
use crate::tokens::{Tokens, TypeStyle, tokens};
use crate::widgets::corner;

/// One option of a [`Segmented`] or a [`Select`]: the value it stands for and its label.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice<T> {
    /// The value chosen with this option.
    pub value: T,
    /// The label, in capitals for a `Segmented`, as named for a `Select`.
    pub label: String,
    /// Whether the option can be chosen now.
    pub enabled: bool,
    /// The label is a number, set in B612 Mono.
    pub numeric: bool,
    /// What the marker on the option says, added to its accessible name; `None` without a
    /// marker.
    pub marker: Option<String>,
}

impl<T> Choice<T> {
    /// An option labelled `label`.
    #[must_use]
    pub fn new(value: T, label: impl Into<String>) -> Self {
        Self {
            value,
            label: label.into(),
            enabled: true,
            numeric: false,
            marker: None,
        }
    }

    /// An option whose label is a number with its unit, e.g. `48 kHz`.
    #[must_use]
    pub fn number(value: T, label: impl Into<String>) -> Self {
        Self {
            numeric: true,
            ..Self::new(value, label)
        }
    }

    /// The same option, enabled or not.
    #[must_use]
    pub fn enabled(self, enabled: bool) -> Self {
        Self { enabled, ..self }
    }

    /// The same option with a marker at its top right that says `meaning`
    /// (`design/components/BankMarker.md`). A [`Select`] shows none.
    #[must_use]
    pub fn marked(self, meaning: &str) -> Self {
        Self {
            marker: Some(meaning.to_owned()),
            ..self
        }
    }

    fn accessible_name(&self) -> String {
        match &self.marker {
            Some(meaning) => format!("{}, {meaning}", self.label),
            None => self.label.clone(),
        }
    }

    fn style(&self, tokens: &Tokens) -> TypeStyle {
        if self.numeric {
            tokens.text.value
        } else {
            tokens.text.label
        }
    }
}

/// Fill, border and label colours of a `Button` part in its current state.
pub(crate) struct ButtonLook {
    fill: Color32,
    border: Color32,
    pub(crate) legend: Color32,
}

impl ButtonLook {
    /// The look of a button with `response`: disabled, latched, pressed, hovered or at
    /// rest, in that order of precedence.
    pub(crate) fn of(kit: &Kit, response: &Response, enabled: bool, latched: bool) -> Self {
        let caps = &kit.caps;
        let colors = &kit.colors;
        let rest = Self {
            fill: caps.base,
            border: caps.edge,
            legend: caps.legend,
        };
        if !enabled {
            Self {
                legend: colors.edge,
                ..rest
            }
        } else if latched {
            Self {
                fill: caps.latched,
                border: caps.latched,
                legend: caps.latched_legend,
            }
        } else if response.is_pointer_button_down_on() {
            Self {
                fill: colors.line,
                ..rest
            }
        } else if response.hovered() {
            Self {
                border: colors.text_3,
                ..rest
            }
        } else {
            rest
        }
    }

    pub(crate) fn paint(&self, ui: &Ui, rect: Rect, tokens: &Tokens) {
        ui.painter().rect(
            rect,
            corner(tokens.radius.r1),
            self.fill,
            Stroke::new(tokens.size.stroke, self.border),
            StrokeKind::Inside,
        );
    }
}

/// The 2 px focus ring, 2 px outside `rect`, when `response` has keyboard focus.
pub(crate) fn paint_focus(ui: &Ui, rect: Rect, response: &Response, kit: &Kit, tokens: &Tokens) {
    if response.has_focus() {
        let width = tokens.size.stroke_strong;
        ui.painter().rect_stroke(
            rect.expand(width),
            corner(tokens.radius.r1),
            Stroke::new(width, kit.colors.text),
            StrokeKind::Outside,
        );
    }
}

/// While `response` has keyboard focus, gives it the arrow keys of `filter`, which would
/// move the focus otherwise.
pub(crate) fn keep_arrows(ui: &Ui, response: &Response, filter: EventFilter) {
    if response.has_focus() {
        ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, filter));
    }
}

fn paint_marker(ui: &Ui, rect: Rect, color: Color32) {
    ui.painter()
        .rect_filled(rect, corner(tokens().radius.r0), color);
}

/// The legend of the markers that [`Choice::marked`] puts on options: the marker, then what
/// it says in capitals (`design/components/BankMarker.md`).
pub struct BankMarker<'a> {
    label: &'a str,
}

impl<'a> BankMarker<'a> {
    /// A legend saying `label`.
    #[must_use]
    pub fn new(label: &'a str) -> Self {
        Self { label }
    }
}

impl Widget for BankMarker<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let colors = &active_kit(ui.ctx()).colors;
        let tokens = tokens();
        let marker = tokens.component.bank_marker;
        let text = ui
            .fonts_mut(|fonts| fonts.layout_job(tokens.text.label.job(self.label, colors.text_4)));
        let size = vec2(marker + tokens.space.s2 + text.size().x, text.size().y);
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        if ui.is_rect_visible(rect) {
            let square = Align2::LEFT_CENTER.anchor_size(rect.left_center(), Vec2::splat(marker));
            paint_marker(ui, square, colors.text_2);
            let at = Align2::RIGHT_CENTER.anchor_size(rect.right_center(), text.size());
            ui.painter().galley(at.min, text, colors.text_4);
        }
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, self.label));
        response
    }
}

/// Gives the [`Ui`] `ui` the accessible `role` and `name`, so its widgets form a group.
fn name_group(ui: &Ui, role: accesskit::Role, name: &str) {
    ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
        node.set_role(role);
        node.set_label(name);
    });
}

/// The enabled choice after (`step` 1) or before (`step` −1) the one at `from`, if any.
fn step_choice<T>(choices: &[Choice<T>], from: Option<usize>, step: isize) -> Option<usize> {
    let mut at = from?;
    loop {
        at = at.checked_add_signed(step)?;
        if choices.get(at)?.enabled {
            return Some(at);
        }
    }
}

/// A set of latching buttons of which exactly one is on
/// (`design/components/Segmented.md`). Clicking an enabled option turns it on. Tab stops
/// at it once, on the option that is on; the arrow keys then move the choice, and the
/// focus with it.
pub struct Segmented<'a, T> {
    name: &'a str,
    value: &'a mut T,
    choices: &'a [Choice<T>],
}

impl<'a, T: Clone + PartialEq> Segmented<'a, T> {
    /// A Segmented named `name` (its accessible name) that sets `value` to one of
    /// `choices`.
    #[must_use]
    pub fn new(name: &'a str, value: &'a mut T, choices: &'a [Choice<T>]) -> Self {
        Self {
            name,
            value,
            choices,
        }
    }
}

impl<T: Clone + PartialEq> Widget for Segmented<'_, T> {
    fn ui(self, ui: &mut Ui) -> Response {
        let kit = active_kit(ui.ctx());
        let tokens = tokens();
        let Self {
            name,
            value,
            choices,
        } = self;
        let mut changed = false;
        let mut inner = ui.horizontal(|ui| {
            name_group(ui, accesskit::Role::RadioGroup, name);
            ui.spacing_mut().item_spacing.x = tokens.space.s1;
            let on = choices.iter().position(|choice| choice.value == *value);
            // Focus stops at the option that is on, or the first enabled one when that
            // one is disabled. Its id is the group's, so focus follows the choice.
            let stop = on
                .filter(|&index| choices[index].enabled)
                .or_else(|| choices.iter().position(|choice| choice.enabled));
            let stop_id = ui.unique_id().with("stop");
            let mut chosen = None;
            for (index, choice) in choices.iter().enumerate() {
                let style = choice.style(tokens);
                let galley = ui.fonts_mut(|fonts| {
                    fonts.layout_job(style.job(&choice.label, Color32::PLACEHOLDER))
                });
                let width = (galley.size().x + 2.0 * tokens.space.s2).max(tokens.size.control_h);
                let is_stop = stop == Some(index);
                let sense = if choice.enabled && !is_stop {
                    Sense::CLICK
                } else {
                    Sense::hover()
                };
                let (rect, mut response) =
                    ui.allocate_exact_size(vec2(width, tokens.size.control_h), sense);
                if is_stop {
                    response = ui.interact(rect, stop_id, Sense::click());
                }
                let is_on = on == Some(index);
                if choice.enabled && response.clicked() {
                    chosen = Some(index);
                }
                if response.has_focus() {
                    let horizontal = EventFilter {
                        horizontal_arrows: true,
                        ..EventFilter::default()
                    };
                    keep_arrows(ui, &response, horizontal);
                    let step = ui.input(|input| {
                        if input.key_pressed(Key::ArrowRight) {
                            1
                        } else if input.key_pressed(Key::ArrowLeft) {
                            -1
                        } else {
                            0
                        }
                    });
                    if step != 0
                        && let Some(next) = step_choice(choices, on, step)
                    {
                        chosen = Some(next);
                    }
                }
                if ui.is_rect_visible(rect) {
                    let look = ButtonLook::of(&kit, &response, choice.enabled, is_on);
                    look.paint(ui, rect, tokens);
                    let text = Align2::CENTER_CENTER
                        .anchor_size(rect.center(), galley.size())
                        .min;
                    ui.painter().galley(text, galley, look.legend);
                    if choice.marker.is_some() {
                        let corner = rect.right_top() + vec2(-tokens.space.s1, tokens.space.s1);
                        let size = Vec2::splat(tokens.component.bank_marker);
                        let color = if is_on {
                            kit.caps.latched_legend
                        } else {
                            kit.colors.text_2
                        };
                        paint_marker(ui, Align2::RIGHT_TOP.anchor_size(corner, size), color);
                    }
                    paint_focus(ui, rect, &response, &kit, tokens);
                }
                response.widget_info(|| {
                    WidgetInfo::selected(
                        Role::RadioButton,
                        choice.enabled,
                        is_on,
                        choice.accessible_name(),
                    )
                });
            }
            if let Some(index) = chosen
                && on != Some(index)
            {
                *value = choices[index].value.clone();
                changed = true;
            }
        });
        if changed {
            inner.response.mark_changed();
        }
        inner.response
    }
}

/// A field showing one choice that opens the list of choices when clicked
/// (`design/components/Select.md`). It fills the available width.
pub struct Select<'a, T> {
    name: &'a str,
    value: &'a mut T,
    choices: &'a [Choice<T>],
}

impl<'a, T: Clone + PartialEq> Select<'a, T> {
    /// A Select named `name` (its accessible name) that sets `value` to one of `choices`.
    #[must_use]
    pub fn new(name: &'a str, value: &'a mut T, choices: &'a [Choice<T>]) -> Self {
        Self {
            name,
            value,
            choices,
        }
    }

    /// The triangle pointing down, centred in `rect`.
    fn paint_glyph(ui: &Ui, rect: Rect, color: Color32) {
        let half = rect.width() / 2.0;
        let top = rect.center().y - half / 2.0;
        let points: Vec<Pos2> = vec![
            pos2(rect.left(), top),
            pos2(rect.right(), top),
            pos2(rect.center().x, top + half),
        ];
        ui.painter()
            .add(Shape::convex_polygon(points, color, Stroke::NONE));
    }
}

impl<T: Clone + PartialEq> Widget for Select<'_, T> {
    fn ui(self, ui: &mut Ui) -> Response {
        let kit = active_kit(ui.ctx());
        let tokens = tokens();
        let colors = &kit.colors;
        let Self {
            name,
            value,
            choices,
        } = self;
        let size = vec2(ui.available_width(), tokens.size.control_h);
        let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
        let on = choices.iter().position(|choice| choice.value == *value);
        let label = on.map_or("", |index| choices[index].label.as_str());

        let mut chosen = None;
        if response.has_focus() {
            let vertical = EventFilter {
                vertical_arrows: true,
                ..EventFilter::default()
            };
            keep_arrows(ui, &response, vertical);
            let step = ui.input(|input| {
                if input.key_pressed(Key::ArrowDown) {
                    1
                } else if input.key_pressed(Key::ArrowUp) {
                    -1
                } else {
                    0
                }
            });
            if step != 0 {
                chosen = step_choice(choices, on, step);
            }
        }

        if ui.is_rect_visible(rect) {
            let look = ButtonLook::of(&kit, &response, ui.is_enabled(), false);
            look.paint(ui, rect, tokens);
            let inner = rect.shrink2(vec2(tokens.space.s2, 0.0));
            let glyph = Align2::RIGHT_CENTER
                .align_size_within_rect(Vec2::splat(tokens.component.select_glyph), inner);
            Self::paint_glyph(ui, glyph, colors.text_2);
            let galley = ui.fonts_mut(|fonts| {
                let mut job = tokens.text.body.job(label, colors.text);
                job.wrap.max_width = glyph.left() - inner.left() - tokens.space.s2;
                job.wrap.max_rows = 1;
                job.wrap.break_anywhere = true;
                fonts.layout_job(job)
            });
            let text = Align2::LEFT_CENTER
                .anchor_size(inner.left_center(), galley.size())
                .min;
            ui.painter().galley(text, galley, colors.text);
            paint_focus(ui, rect, &response, &kit, tokens);
        }

        let list = Frame::new()
            .fill(colors.panel)
            .stroke(Stroke::new(tokens.size.stroke, colors.edge))
            .corner_radius(corner(tokens.radius.r1))
            .inner_margin(tokens.space.s1);
        Popup::from_toggle_button_response(&response)
            .frame(list)
            .gap(tokens.space.s1)
            .width(rect.width())
            .show(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let width = ui.available_width();
                for (index, choice) in choices.iter().enumerate() {
                    let sense = if choice.enabled {
                        Sense::click()
                    } else {
                        Sense::hover()
                    };
                    let (row, row_response) =
                        ui.allocate_exact_size(vec2(width, tokens.size.control_h), sense);
                    let is_on = on == Some(index);
                    if choice.enabled && row_response.clicked() {
                        chosen = Some(index);
                        ui.close();
                        if row_response.has_focus() {
                            // The row goes with the list.
                            response.request_focus();
                        }
                    }
                    let (fill, legend) = if is_on {
                        (Some(kit.caps.latched), kit.caps.latched_legend)
                    } else if !choice.enabled {
                        (None, colors.edge)
                    } else if row_response.hovered() {
                        (Some(colors.raised), colors.text_2)
                    } else {
                        (None, colors.text_2)
                    };
                    if let Some(fill) = fill {
                        ui.painter()
                            .rect_filled(row, corner(tokens.radius.r1), fill);
                    }
                    let galley = ui.fonts_mut(|fonts| {
                        fonts.layout_job(tokens.text.body.job(&choice.label, legend))
                    });
                    let text = Align2::LEFT_CENTER
                        .anchor_size(
                            row.left_center() + vec2(tokens.space.s2, 0.0),
                            galley.size(),
                        )
                        .min;
                    ui.painter().galley(text, galley, legend);
                    if row_response.has_focus() {
                        // Inside the row: the rows touch each other and the list's edge.
                        let ring = if is_on {
                            kit.caps.latched_legend
                        } else {
                            colors.text
                        };
                        ui.painter().rect_stroke(
                            row,
                            corner(tokens.radius.r1),
                            Stroke::new(tokens.size.stroke_strong, ring),
                            StrokeKind::Inside,
                        );
                    }
                    row_response.widget_info(|| {
                        WidgetInfo::selected(
                            Role::ListBoxOption,
                            choice.enabled,
                            is_on,
                            &choice.label,
                        )
                    });
                }
            });

        if let Some(index) = chosen
            && on != Some(index)
        {
            *value = choices[index].value.clone();
            response.mark_changed();
        }
        let label = label.to_owned();
        response.widget_info(|| WidgetInfo {
            current_text_value: Some(label.clone()),
            ..WidgetInfo::labeled(Role::ComboBox, true, name)
        });
        response
    }
}
