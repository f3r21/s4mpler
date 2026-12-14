//! The velocity lane under the Grid (`design/components/VelocityLane.md`): the velocity of
//! every Hit of the selected Pad. It scrolls with the Grid's Steps, so the Grid shows it.

use egui::emath::GuiRounding as _;
use egui::{
    Align2, CursorIcon, EventFilter, Id, Key, Modifiers, Rect, Role, Sense, Stroke, StrokeKind, Ui,
    WidgetInfo, accesskit, pos2, vec2,
};

use crate::active_kit;
use crate::choice::keep_arrows;
use crate::grid::{
    FULL_VELOCITY, Grid, GridEdit, GridResponse, GridSteps, GridTick, HitChange, HitValue, Layout,
    describe, paint_step_focus,
};
use crate::kit::{Kit, PadPosition, PadTone};
use crate::tokens::{Tokens, tokens};
use crate::waveform::note_focus;
use crate::widgets::corner;

/// How far an arrow key moves a velocity; with ⇧ it moves by one, a tenth of it.
const ARROW_STEP: i32 = 10;

/// The velocities of the selected Pad's Hits, as bars at the Hits' positions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VelocityLane {
    /// The Pad's name, `A1` … `D16`.
    pub pad: String,
    /// The Pad's position in its Bank, which picks its colour.
    pub position: PadPosition,
    /// Its Hits, by tick.
    pub hits: Vec<LaneHit>,
    /// The velocity that a reset returns to.
    pub default: u8,
}

/// A Hit in the velocity lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LaneHit {
    /// Where it is stored.
    pub tick: GridTick,
    /// Its velocity, 1 to 127.
    pub velocity: u8,
}

impl VelocityLane {
    /// The id of the lane, in the [`Ui`] it scrolls in.
    pub(crate) fn id(ui: &Ui) -> Id {
        ui.scope_id().with("velocity lane")
    }

    /// Draws the name of the lane and its Pad at the top of `rect`, beside the lane.
    pub(crate) fn paint_label(&self, ui: &Ui, rect: Rect, kit: &Kit, tokens: &Tokens) {
        let text = &tokens.text;
        let pad = kit.pad_color(self.position, PadTone::Bright);
        let mut at = rect.min;
        for (label, style, color) in [
            ("VELOCITY", text.label, kit.colors.text_4),
            (&self.pad, text.value_sm, pad),
        ] {
            let galley = ui.fonts_mut(|fonts| fonts.layout_job(style.job(label, color)));
            let height = galley.size().y;
            ui.painter().galley(at, galley, color);
            at.y += height;
        }
    }

    /// Draws the lane in `rect`, under the rows of `grid`, and answers drags, clicks and keys.
    pub(crate) fn show(
        &self,
        ui: &mut Ui,
        rect: Rect,
        grid: &Grid<'_>,
        layout: &Layout,
        output: &mut GridResponse,
    ) {
        let kit = active_kit(ui.ctx());
        let tokens = tokens();
        let steps = grid.steps();
        let id = Self::id(ui);
        let sense = if self.hits.is_empty() {
            Sense::hover()
        } else {
            Sense::click_and_drag()
        };
        let response = ui.interact(rect, id, sense);
        // Space plays the Pattern here too: there is nothing to press.
        note_focus(ui, &response);

        let drag = grid.dragged_hit(ui, &response, layout, |pos| {
            let hit = self.hit_at(steps, layout, pos.x)?;
            Some((hit.tick, false, None))
        });
        let cursor_id = id.with("cursor");
        if let Some(drag) = drag {
            ui.data_mut(|data| data.insert_temp(cursor_id, drag.tick));
        }
        let cursor: GridTick = ui.data(|data| data.get_temp(cursor_id)).unwrap_or_default();
        let after = self.hits.partition_point(|hit| hit.tick <= cursor);
        let mut focused = after.saturating_sub(1);

        let alt = ui.input(|input| input.modifiers.alt);
        let reset = response.double_clicked() || (response.clicked() && alt);
        let mut set = response
            .interact_pointer_pos()
            .filter(|_| reset)
            .and_then(|pos| self.hit_at(steps, layout, pos.x))
            .map(|hit| (hit, self.default));
        if response.has_focus() && !self.hits.is_empty() {
            let arrows = EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..EventFilter::default()
            };
            keep_arrows(ui, &response, arrows);
            let [left, right] = ui
                .input(|input| [Key::ArrowLeft, Key::ArrowRight].map(|key| input.num_presses(key)));
            if left != right {
                focused = (focused + right)
                    .saturating_sub(left)
                    .min(self.hits.len() - 1);
                let tick = self.hits[focused].tick;
                ui.data_mut(|data| data.insert_temp(cursor_id, tick));
                let x = layout.span(steps, tick, steps.step);
                ui.scroll_to_rect(Rect::from_x_y_ranges(x, rect.y_range()), None);
                ui.ctx().request_repaint();
            }
        }
        if let Some(hit) = self.hits.get(focused) {
            let velocity = i32::from(hit.velocity) + requested_change(ui, id, response.has_focus());
            let velocity = velocity.clamp(1, FULL_VELOCITY.into()) as u8;
            if velocity != hit.velocity {
                set = Some((hit, velocity));
            }
        }
        if let Some((hit, velocity)) = set
            && velocity != hit.velocity
        {
            output.edit = Some(GridEdit::Change(HitChange {
                row: None,
                tick: hit.tick,
                value: HitValue::Velocity(velocity),
            }));
        }

        let hovered = response
            .hover_pos()
            .and_then(|pos| self.hit_at(steps, layout, pos.x));
        if hovered.is_some() || drag.is_some() {
            ui.set_cursor_icon(CursorIcon::ResizeVertical);
        }
        output.drag = output.drag.or(drag);
        let first = output
            .drag
            .map(|drag| drag.tick)
            .or(hovered.map(|hit| hit.tick))
            .or_else(|| {
                response
                    .has_focus()
                    .then(|| self.hits.get(focused))?
                    .map(|hit| hit.tick)
            });
        if ui.is_rect_visible(rect) {
            self.paint(ui, rect, steps, layout, first, &kit);
        }
        for hit in &self.hits {
            let x = layout.span(steps, hit.tick, steps.step);
            let column = Rect::from_x_y_ranges(x, rect.y_range());
            if ui.is_rect_visible(column) {
                let name = format!("Velocity {} {}", self.pad, steps.position(hit.tick));
                describe(
                    ui,
                    column,
                    id.with(hit.tick),
                    &name,
                    hit.velocity.to_string(),
                );
            }
        }
        let focused = self.hits.get(focused);
        if let Some(hit) = focused {
            let x = layout.span(steps, hit.tick, steps.step);
            // The ring stays inside the lane.
            let y = rect.y_range().shrink(2.0 * tokens.size.stroke_strong);
            let column = Rect::from_x_y_ranges(x, y);
            paint_step_focus(ui, column, &response, &kit, tokens);
        }
        response.widget_info(|| WidgetInfo {
            value: focused.map(|hit| hit.velocity.into()),
            current_text_value: Some(match focused {
                Some(hit) => format!(
                    "{} {}, velocity {}",
                    self.pad,
                    steps.position(hit.tick),
                    hit.velocity
                ),
                None => format!("{}, no Hits", self.pad),
            }),
            ..WidgetInfo::labeled(Role::Slider, !self.hits.is_empty(), "Velocity lane")
        });
        ui.ctx().accesskit_node_builder(id, |node| {
            node.set_min_numeric_value(1.0);
            node.set_max_numeric_value(FULL_VELOCITY.into());
            node.add_action(accesskit::Action::Increment);
            node.add_action(accesskit::Action::Decrement);
        });
    }

    /// The Hit whose bar is at `x`, at any height: the one drawn on top there, or the one at
    /// the start of the Step there.
    fn hit_at(&self, steps: &GridSteps, layout: &Layout, x: f32) -> Option<&LaneHit> {
        let mut hits = self.hits.iter();
        hits.clone()
            .rfind(|hit| layout.span(steps, hit.tick, steps.step).contains(x))
            .or_else(|| {
                let step = layout.step_at(steps, x);
                hits.find(|hit| hit.tick == step)
            })
    }

    /// Draws the well, the bars, and the velocities that fit over them: that of the Hit at
    /// `first` before the others.
    fn paint(
        &self,
        ui: &Ui,
        rect: Rect,
        steps: &GridSteps,
        layout: &Layout,
        first: Option<GridTick>,
        kit: &Kit,
    ) {
        let tokens = tokens();
        let painter = ui.painter();
        let stroke = tokens.size.stroke;
        painter.rect(
            rect,
            corner(tokens.radius.r1),
            kit.display.background,
            Stroke::new(stroke, kit.colors.line),
            StrokeKind::Inside,
        );
        let inner = rect.shrink(stroke);
        // Over the highest bar there is room for its velocity.
        let highest = inner.height() - tokens.text.value_sm.line_height;
        let bar = |hit: &LaneHit| {
            let level = highest * f32::from(hit.velocity) / f32::from(FULL_VELOCITY);
            let x = layout.span(steps, hit.tick, steps.step);
            let top = inner.bottom() - level.max(stroke);
            Rect::from_x_y_ranges(x, top..=inner.bottom())
                .round_to_pixels(painter.pixels_per_point())
        };
        let color = kit.pad_color(self.position, PadTone::Bright);
        for hit in &self.hits {
            painter.rect_filled(bar(hit), corner(tokens.radius.r0), color);
        }
        let (mut hits, rest): (Vec<&LaneHit>, Vec<&LaneHit>) =
            self.hits.iter().partition(|hit| Some(hit.tick) == first);
        hits.extend(rest);
        let mut labels: Vec<Rect> = Vec::new();
        for hit in hits {
            let bar = bar(hit);
            let text = tokens
                .text
                .value_sm
                .job(&hit.velocity.to_string(), kit.colors.text);
            let galley = ui.fonts_mut(|fonts| fonts.layout_job(text));
            let size = galley.size();
            let left = (bar.center().x - size.x / 2.0)
                .min(inner.right() - size.x)
                .max(inner.left());
            let at = Align2::LEFT_BOTTOM.anchor_size(pos2(left, bar.top()), size);
            if labels.iter().all(|label| !label.intersects(at)) {
                painter.galley(at.min, galley, kit.colors.text);
                // Two numbers that touch read as one.
                labels.push(at.expand2(vec2(tokens.space.s1, 0.0)));
            }
        }
    }
}

/// How far the arrow keys, while the lane at `id` is `focused`, and assistive technologies
/// move a velocity this frame.
fn requested_change(ui: &Ui, id: Id, focused: bool) -> i32 {
    ui.input_mut(|input| {
        let mut change = 0;
        for (key, action, sign) in [
            (Key::ArrowUp, accesskit::Action::Increment, 1),
            (Key::ArrowDown, accesskit::Action::Decrement, -1),
        ] {
            if focused {
                // ⇧ first: matching ignores an extra ⇧.
                let fine = input.count_and_consume_key(Modifiers::SHIFT, key) as i32;
                let coarse = input.count_and_consume_key(Modifiers::NONE, key) as i32;
                change += sign * (fine + ARROW_STEP * coarse);
            }
            change += sign * input.num_accesskit_action_requests(id, action) as i32;
        }
        change
    })
}
