//! The Grid of the Play View: the current Pattern as rows of Pads and columns of Steps
//! (`design/components/Grid.md`, `GridRow.md`).
//!
//! `s4mpler-ui` knows no Project, so positions are [`GridTick`]s here and the app converts
//! them.

use egui::emath::GuiRounding as _;
use egui::style::ScrollStyle;
use egui::{
    Align, Align2, Color32, EventFilter, Id, Key, Mesh, Painter, Pos2, Rect, Response, Role,
    ScrollArea, Sense, Shape, Stroke, StrokeKind, Ui, Vec2b, WidgetInfo, pos2, vec2,
};

use crate::active_kit;
use crate::choice::{keep_arrows, paint_focus};
use crate::kit::{Kit, PadPosition, PadTone};
use crate::tokens::{Tokens, tokens};
use crate::widgets::corner;

/// The highest velocity, which fills a Hit to its top.
const FULL_VELOCITY: f32 = 127.0;

/// A position in the Pattern the Grid shows, from 0, or a length in it. The app maps the
/// Pattern's ticks to these one to one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GridTick(pub u32);

/// How long the Pattern and its bars, beats and Steps are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridSteps {
    /// The Pattern.
    pub length: GridTick,
    /// One bar, a whole number of beats.
    pub bar: GridTick,
    /// One beat of the Time Signature's denominator.
    pub beat: GridTick,
    /// One Step, a column of the Grid.
    pub step: GridTick,
}

impl GridSteps {
    /// `at` as bar.beat.Step, each counted from 1. The first Step of a beat is the one the
    /// beat starts in, also where Steps don't line up with beats, as 1/8T in 6/8: the number
    /// changes only where a beat or a column of the Grid starts.
    #[must_use]
    pub fn position(&self, GridTick(at): GridTick) -> String {
        let in_bar = at % self.bar.0;
        let beat_start = at - in_bar % self.beat.0;
        format!(
            "{}.{}.{}",
            at / self.bar.0 + 1,
            in_bar / self.beat.0 + 1,
            at / self.step.0 - beat_start / self.step.0 + 1
        )
    }

    /// The columns of the Grid: where the Pattern ends inside a Step, that one counts too.
    fn count(&self) -> u32 {
        self.length.0.div_ceil(self.step.0)
    }

    /// The start of the Step that `at` is in, at most that of the last one.
    fn step_of(&self, GridTick(at): GridTick) -> GridTick {
        GridTick((at / self.step.0).min(self.count() - 1) * self.step.0)
    }
}

/// A Pad's row of the Grid (`design/components/GridRow.md`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridRow {
    /// The Pad's name, `A1` … `D16`.
    pub pad: String,
    /// The label of the Pad's key, e.g. `Q`.
    pub key: String,
    /// The Pad's position in its Bank, which picks its colour.
    pub position: PadPosition,
    /// The Pad holds a Chop.
    pub filled: bool,
    /// The Pad is the selected one.
    pub selected: bool,
}

/// A Hit in the Grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridHit {
    /// The index of its Pad's row.
    pub row: usize,
    /// Where it is stored.
    pub tick: GridTick,
    /// How long a Gate Pad holds it; `None` for other Pads, whose Hits show one Step long.
    pub length: Option<GridTick>,
    /// Its velocity, 1 to 127.
    pub velocity: u8,
}

/// Everything the Grid shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridState {
    /// The Pattern's length and how it is divided.
    pub steps: GridSteps,
    /// The Pads, from the top.
    pub rows: Vec<GridRow>,
    /// The Hits of those Pads, by tick.
    pub hits: Vec<GridHit>,
    /// Where the Pattern plays; `None` while it doesn't.
    pub playhead: Option<GridTick>,
}

/// A change of the Pattern that a click or a key asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridEdit {
    /// Adds a Hit, one Step long, at the start of an empty Step.
    Add {
        /// The index of the Pad's row.
        row: usize,
        /// Where the Step starts.
        tick: GridTick,
    },
    /// Removes a Hit.
    Remove {
        /// The index of the Pad's row.
        row: usize,
        /// Where the Hit is.
        tick: GridTick,
    },
}

/// What the user did in the Grid this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GridResponse {
    /// The row whose Pad is to be selected.
    pub selected: Option<usize>,
    /// The change asked for.
    pub edit: Option<GridEdit>,
}

/// The current Pattern as rows of Pads and columns of Steps (`design/components/Grid.md`).
/// It fills the available width, and scrolls when the Steps don't fit.
pub struct Grid<'a> {
    state: &'a GridState,
}

impl<'a> Grid<'a> {
    /// A Grid of `state`.
    #[must_use]
    pub fn new(state: &'a GridState) -> Self {
        Self { state }
    }

    /// Draws the Grid.
    pub fn show(self, ui: &mut Ui) -> GridResponse {
        let kit = active_kit(ui.ctx());
        let tokens = tokens();
        let component = &tokens.component;
        let ruler = tokens.text.value_sm.line_height + tokens.space.s1;
        let pitch = component.grid_row_h + component.grid_row_gap;
        let rows = self.state.rows.len() as f32 * pitch - component.grid_row_gap;
        let height = ruler + rows;
        let mut output = GridResponse::default();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = tokens.space.s1;
            let (labels, _) =
                ui.allocate_exact_size(vec2(component.grid_label_w, height), Sense::hover());
            for (index, row) in self.state.rows.iter().enumerate() {
                let rect = Rect::from_min_size(
                    labels.min + vec2(0.0, ruler + index as f32 * pitch),
                    vec2(labels.width(), component.grid_row_h),
                );
                if show_label(ui, rect, row, &kit, tokens).clicked() {
                    output.selected = Some(index);
                }
            }
            // `scroll_to_rect` would leave this much room before a page.
            ui.spacing_mut().item_spacing.x = 0.0;
            // A wheel scrolls the Steps too, which only go sideways.
            ui.style_mut().always_scroll_the_only_direction = true;
            let mut scroll = ScrollStyle::solid();
            scroll.bar_width = tokens.size.fader_thumb;
            scroll.bar_inner_margin = tokens.space.s1;
            scroll.fade.strength = 0.0;
            ui.spacing_mut().scroll = scroll;
            let handle = &mut ui.visuals_mut().widgets;
            handle.inactive.bg_fill = kit.colors.edge;
            handle.hovered.bg_fill = kit.colors.text_3;
            handle.active.bg_fill = kit.colors.text_3;
            ScrollArea::horizontal()
                .id_salt("grid steps")
                .auto_shrink(Vec2b::new(false, true))
                .animated(false)
                .show_viewport(ui, |ui, viewport| {
                    let steps = self.state.steps;
                    let length = steps.length.0 as f32;
                    let least = component.grid_step_min_w / steps.step.0 as f32;
                    let fitting = viewport.width() / length;
                    let (scale, width) = if fitting >= least {
                        (fitting, viewport.width())
                    } else {
                        (least, least * length)
                    };
                    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                    let (ruler, rows) = rect.split_top_bottom_at_y(rect.top() + ruler);
                    let layout = Layout { rows, scale, pitch };
                    self.follow_playhead(ui, &layout, viewport);
                    self.show_steps(ui, &layout, &mut output, &kit, tokens);
                    self.paint_ruler(ui, ruler, &layout, &kit, tokens);
                });
        });
        output
    }

    /// Turns to the page with the playhead when the playhead leaves `viewport`, the part of
    /// the Steps in view; not after the user scrolled away from it.
    fn follow_playhead(&self, ui: &Ui, layout: &Layout, viewport: Rect) {
        /// What the last frame showed.
        #[derive(Clone, Copy)]
        struct Follow {
            /// The playhead was in view.
            following: bool,
            /// Where the view was to start in this frame.
            left: f32,
            scale: f32,
        }
        let id = ui.scope_id().with("follow playhead");
        let Some(playhead) = self.state.playhead else {
            ui.data_mut(|data| data.remove::<Follow>(id));
            return;
        };
        let line = layout.playhead(playhead).x_range();
        let (x, end) = (line.min - layout.rows.left(), line.max - layout.rows.left());
        let in_view = viewport.left() <= x && end <= viewport.right();
        let following = match ui.data(|data| data.get_temp::<Follow>(id)) {
            None => true,
            Some(last) => {
                // Half a point: the ScrollArea rounds where it starts.
                let scrolled =
                    last.scale == layout.scale && (last.left - viewport.left()).abs() > 0.5;
                in_view || (last.following && !scrolled)
            }
        };
        let mut left = viewport.left();
        if following && !in_view {
            let step = self.state.steps.step.0 as f32 * layout.scale;
            // Whole Steps to a page.
            let page = (viewport.width() / step).floor().max(1.0) * step;
            left = ((x / page).floor() * page).min(layout.rows.width() - viewport.width());
            let target = Rect::from_min_size(
                layout.rows.min + vec2(left, 0.0),
                vec2(viewport.width(), layout.rows.height()),
            );
            ui.scroll_to_rect(target, Some(Align::Min));
            ui.ctx().request_repaint();
        }
        let follow = Follow {
            following,
            left,
            scale: layout.scale,
        };
        ui.data_mut(|data| data.insert_temp(id, follow));
    }

    /// Draws the rows' Steps, the Hits and the playhead, and answers clicks and keys.
    fn show_steps(
        &self,
        ui: &mut Ui,
        layout: &Layout,
        output: &mut GridResponse,
        kit: &Kit,
        tokens: &Tokens,
    ) {
        let state = self.state;
        let steps = state.steps;
        let id = ui.scope_id().with("grid");
        let response = ui.interact(layout.rows, id, Sense::click());

        // The focused Step is in the row of the selected Pad.
        let cursor_id = id.with("cursor");
        let row = state.rows.iter().position(|row| row.selected).unwrap_or(0);
        let mut cursor =
            steps.step_of(ui.data(|data| data.get_temp(cursor_id)).unwrap_or_default());
        if response.has_focus() {
            let arrows = EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..EventFilter::default()
            };
            keep_arrows(ui, &response, arrows);
            let [left, right, up, down] = ui.input(|input| {
                [
                    Key::ArrowLeft,
                    Key::ArrowRight,
                    Key::ArrowUp,
                    Key::ArrowDown,
                ]
                .map(|key| input.num_presses(key))
            });
            if left != right {
                let column = (cursor.0 / steps.step.0) as usize;
                let column = (column + right).saturating_sub(left);
                cursor = steps.step_of(GridTick(column as u32 * steps.step.0));
                ui.data_mut(|data| data.insert_temp(cursor_id, cursor));
                let cell = layout.cell(&steps, row, cursor);
                ui.scroll_to_rect(cell, None);
                ui.ctx().request_repaint();
            }
            if up != down {
                let next = (row + down).saturating_sub(up).min(state.rows.len() - 1);
                output.selected = Some(next);
            }
        }

        let hovered = response.hover_pos().map(|pos| layout.at(&steps, pos));
        if response.clicked() {
            let (row, step, hit) = match response.interact_pointer_pos() {
                Some(pos) => {
                    let (row, step) = layout.at(&steps, pos);
                    (row, step, self.hit_at(layout, row, step, pos.x))
                }
                None => {
                    let middle = layout.cell(&steps, row, cursor).center().x;
                    (row, cursor, self.hit_in(layout, row, cursor, middle))
                }
            };
            output.selected = Some(row);
            output.edit = Some(match hit {
                Some(hit) => GridEdit::Remove {
                    row,
                    tick: hit.tick,
                },
                None => GridEdit::Add { row, tick: step },
            });
        }

        if ui.is_rect_visible(layout.rows) {
            let painter = ui.painter_at(ui.clip_rect());
            self.paint_rows(&painter, layout, kit, tokens);
            if let (Some((row, step)), Some(pos)) = (hovered, response.hover_pos())
                && self.hit_at(layout, row, step, pos.x).is_none()
            {
                let mut cell = layout.cell(&steps, row, step);
                cell.min.x += tokens.size.stroke;
                painter.rect_filled(cell, corner(tokens.radius.r0), kit.colors.line);
            }
        }
        for hit in &state.hits {
            let rect = layout.hit(&steps, hit);
            if !ui.is_rect_visible(rect) {
                continue;
            }
            paint_hit(ui.painter(), rect, hit, self, kit, tokens);
            let name = format!(
                "Hit {} {}",
                state.rows[hit.row].pad,
                steps.position(hit.tick)
            );
            describe(
                ui,
                rect,
                id.with((hit.row, hit.tick)),
                &name,
                format!("velocity {}", hit.velocity),
            );
        }
        if let Some(playhead) = state.playhead {
            let line = layout.playhead(playhead);
            let line = line.round_to_pixels(ui.pixels_per_point());
            if ui.is_rect_visible(line) {
                ui.painter()
                    .rect_filled(line, corner(tokens.radius.r0), kit.lights.playhead);
                let position = steps.position(playhead);
                describe(ui, line, id.with("playhead"), "Grid playhead", position);
            }
        }
        let cell = layout.cell(&steps, row, cursor);
        // The ring of the first or the last Step in view reaches past the Steps.
        let clip = ui.clip_rect();
        let ring = 2.0 * tokens.size.stroke_strong;
        ui.set_clip_rect(clip.expand2(vec2(ring, 0.0)));
        paint_focus(ui, cell, &response, kit, tokens);
        ui.set_clip_rect(clip);

        let held = self.hit_in(layout, row, cursor, cell.center().x);
        response.widget_info(|| WidgetInfo {
            current_text_value: Some(format!(
                "{} {}, {}",
                state.rows[row].pad,
                steps.position(cursor),
                if held.is_some() { "Hit" } else { "empty" }
            )),
            ..WidgetInfo::labeled(Role::Grid, true, "Grid")
        });
        ui.ctx().accesskit_node_builder(id, |node| {
            node.set_description(format!(
                "{} Pads, {} Steps",
                state.rows.len(),
                steps.count()
            ));
        });
    }

    /// The Hit of `row` that a click at `x`, in the Step at `step`, removes: the one drawn on
    /// top there, or the one at the Step's start when it is shorter than the Step.
    fn hit_at(&self, layout: &Layout, row: usize, step: GridTick, x: f32) -> Option<&GridHit> {
        let mut hits = self.state.hits.iter().filter(|hit| hit.row == row);
        let steps = &self.state.steps;
        hits.clone()
            .rfind(|hit| layout.hit(steps, hit).x_range().contains(x))
            .or_else(|| hits.find(|hit| hit.tick == step))
    }

    /// The Hit that Space removes in the Step at `step` of `row`: as a click at `middle`, its
    /// middle, or any Hit that starts in it, so the keyboard reaches every Hit.
    fn hit_in(&self, layout: &Layout, row: usize, step: GridTick, middle: f32) -> Option<&GridHit> {
        self.hit_at(layout, row, step, middle).or_else(|| {
            let steps = &self.state.steps;
            let mut hits = self.state.hits.iter();
            hits.find(|hit| hit.row == row && steps.step_of(hit.tick) == step)
        })
    }

    /// The band of every row with its beats and its lines, where `painter` shows them.
    fn paint_rows(&self, painter: &Painter, layout: &Layout, kit: &Kit, tokens: &Tokens) {
        let steps = self.state.steps;
        let colors = &kit.colors;
        let clip = painter.clip_rect();
        let shaded = |shade| colors.raised.lerp_to_gamma(colors.panel, shade);
        let dark = shaded(tokens.component.grid_beat_shade);
        let faint = shaded(tokens.component.grid_step_shade);
        // Every stretch of the rows between two ticks, `every` long, and its first tick.
        let stretches = |GridTick(every): GridTick| {
            (0..steps.length.0).step_by(every as usize).map(move |at| {
                let end = GridTick((at + every).min(steps.length.0));
                (at, layout.x(GridTick(at)), layout.x(end))
            })
        };
        let pixel = |x: f32| x.round_to_pixels(painter.pixels_per_point());
        let mut columns: Vec<(f32, f32, Color32)> = Vec::new();
        for (at, left, right) in stretches(steps.beat) {
            let odd = (at % steps.bar.0 / steps.beat.0) % 2 == 1;
            let fill = if odd { dark } else { colors.raised };
            columns.push((pixel(left), pixel(right), fill));
        }
        let line = |left: f32, color| (pixel(left), pixel(left) + tokens.size.stroke, color);
        columns.extend(stretches(steps.step).map(|(_, left, _)| line(left, faint)));
        columns.extend(stretches(steps.beat).map(|(at, left, _)| {
            let bar = at % steps.bar.0 == 0;
            line(left, if bar { colors.edge } else { colors.line })
        }));
        columns.retain(|&(left, right, _)| right >= clip.left() && left <= clip.right());

        // One mesh: a long Pattern at 1/32 has thousands of lines.
        let mut mesh = Mesh::default();
        for row in 0..self.state.rows.len() {
            let band = layout.row(row);
            for &(left, right, color) in &columns {
                mesh.add_colored_rect(Rect::from_x_y_ranges(left..=right, band.y_range()), color);
            }
        }
        painter.add(Shape::mesh(mesh));
    }

    /// The bars and beats along the top.
    fn paint_ruler(&self, ui: &Ui, ruler: Rect, layout: &Layout, kit: &Kit, tokens: &Tokens) {
        let steps = self.state.steps;
        let number = |text: &str, color| {
            ui.fonts_mut(|fonts| fonts.layout_job(tokens.text.value_sm.job(text, color)))
        };
        let gap = tokens.space.s1;
        // The widest a beat's number gets: at most 4 bars of at most 7 beats.
        let widest = number("4.7", kit.colors.text_4).size().x + gap;
        let beats_fit = steps.beat.0 as f32 * layout.scale >= widest;
        for at in (0..steps.length.0).step_by(steps.beat.0 as usize) {
            let (bar, beat) = (at / steps.bar.0 + 1, at % steps.bar.0 / steps.beat.0 + 1);
            let (text, color) = match beat {
                1 => (bar.to_string(), kit.colors.text_2),
                _ if beats_fit => (format!("{bar}.{beat}"), kit.colors.text_4),
                _ => continue,
            };
            let x = layout
                .x(GridTick(at))
                .round_to_pixels(ui.pixels_per_point());
            let tick = Rect::from_min_size(
                pos2(x, ruler.top()),
                vec2(tokens.size.stroke, tokens.text.value_sm.line_height),
            );
            if !ui.is_rect_visible(tick.with_max_x(x + widest)) {
                continue;
            }
            ui.painter()
                .rect_filled(tick, corner(tokens.radius.r0), color);
            ui.painter()
                .galley(pos2(x + gap, ruler.top()), number(&text, color), color);
        }
    }
}

/// Where the Steps of the rows are on the screen.
struct Layout {
    /// The Steps of every row, those out of view included.
    rows: Rect,
    /// Points per tick.
    scale: f32,
    /// From the top of a row to the top of the next.
    pitch: f32,
}

impl Layout {
    fn x(&self, GridTick(tick): GridTick) -> f32 {
        self.rows.left() + tick as f32 * self.scale
    }

    fn row(&self, row: usize) -> Rect {
        Rect::from_min_size(
            self.rows.min + vec2(0.0, row as f32 * self.pitch),
            vec2(self.rows.width(), tokens().component.grid_row_h),
        )
    }

    /// The Step of `row` that starts at `step`.
    fn cell(&self, steps: &GridSteps, row: usize, step: GridTick) -> Rect {
        let end = GridTick((step.0 + steps.step.0).min(steps.length.0));
        Rect::from_x_y_ranges(self.x(step)..=self.x(end), self.row(row).y_range())
    }

    /// The row and the start of the Step at `pos`, which is inside the rows.
    fn at(&self, steps: &GridSteps, pos: Pos2) -> (usize, GridTick) {
        let offset = (pos - self.rows.min).max(egui::Vec2::ZERO);
        // The last row has no gap under it.
        let last = ((self.rows.height() - 1.0) / self.pitch) as usize;
        let row = ((offset.y / self.pitch) as usize).min(last);
        (row, steps.step_of(GridTick((offset.x / self.scale) as u32)))
    }

    /// The line of the playhead, inside the Pattern also at its end.
    fn playhead(&self, playhead: GridTick) -> Rect {
        let width = tokens().size.stroke_strong;
        let left = self.x(playhead).min(self.rows.right() - width);
        Rect::from_x_y_ranges(left..=left + width, self.rows.y_range().expand(width))
    }

    /// The block of `hit`: at least its two edges wide, and cut where the Pattern ends.
    fn hit(&self, steps: &GridSteps, hit: &GridHit) -> Rect {
        let tokens = tokens();
        let stroke = tokens.size.stroke;
        let length = hit.length.unwrap_or(steps.step);
        let end = GridTick(hit.tick.0.saturating_add(length.0).min(steps.length.0));
        let left = self.x(hit.tick);
        // The line of the next Step stays in view.
        let right = (self.x(end) - stroke).max(left + 2.0 * stroke);
        let y = self.row(hit.row).y_range();
        Rect::from_x_y_ranges(left..=right, y.shrink(tokens.component.grid_hit_inset))
    }
}

/// Draws the label of `row` in `rect`. Not a stop for keyboard focus: the arrow keys select
/// a row in the Grid itself.
fn show_label(ui: &Ui, rect: Rect, row: &GridRow, kit: &Kit, tokens: &Tokens) -> Response {
    let colors = &kit.colors;
    let id = ui.scope_id().with(("grid row", &row.pad));
    let response = ui.interact(rect, id, Sense::CLICK);
    if ui.is_rect_visible(rect) {
        let (fill, border) = if row.selected {
            (colors.line, colors.text)
        } else {
            (colors.raised, colors.line)
        };
        let painter = ui.painter();
        painter.rect(
            rect,
            corner(tokens.radius.r1),
            fill,
            Stroke::new(tokens.size.stroke, border),
            StrokeKind::Inside,
        );
        let name = if row.filled {
            kit.pad_color(row.position, PadTone::Bright)
        } else {
            colors.text_4
        };
        let inner = rect.shrink2(vec2(tokens.space.s1, 0.0));
        for (align, at, text, color) in [
            (Align2::LEFT_CENTER, inner.left_center(), &row.pad, name),
            (
                Align2::RIGHT_CENTER,
                inner.right_center(),
                &row.key,
                colors.text_4,
            ),
        ] {
            let galley =
                ui.fonts_mut(|fonts| fonts.layout_job(tokens.text.value_sm.job(text, color)));
            painter.galley(align.anchor_size(at, galley.size()).min, galley, color);
        }
    }
    response.widget_info(|| {
        WidgetInfo::selected(Role::Button, true, row.selected, format!("Row {}", row.pad))
    });
    response
}

/// Draws `hit` of `grid` in `rect`.
fn paint_hit(
    painter: &Painter,
    rect: Rect,
    hit: &GridHit,
    grid: &Grid<'_>,
    kit: &Kit,
    tokens: &Tokens,
) {
    let row = &grid.state.rows[hit.row];
    let bright = kit.pad_color(row.position, PadTone::Bright);
    let dim = kit.pad_color(row.position, PadTone::Dim);
    let rect = rect.round_to_pixels(painter.pixels_per_point());
    let stroke = tokens.size.stroke;
    painter.rect_filled(rect, corner(tokens.radius.r1), dim);
    let inner = rect.shrink(stroke);
    let level = inner.height() * f32::from(hit.velocity) / FULL_VELOCITY;
    painter.rect_filled(
        inner.with_min_y(inner.bottom() - level),
        corner(tokens.radius.r0),
        bright,
    );
    if hit.tick.0.is_multiple_of(grid.state.steps.step.0) {
        let edge = if row.selected {
            kit.colors.text
        } else {
            bright
        };
        painter.rect_stroke(
            rect,
            corner(tokens.radius.r1),
            Stroke::new(stroke, edge),
            StrokeKind::Inside,
        );
    } else {
        let edge = rect.shrink(stroke / 2.0);
        let corners = [
            edge.left_top(),
            edge.right_top(),
            edge.right_bottom(),
            edge.left_bottom(),
            edge.left_top(),
        ];
        let dash = tokens.component.grid_hit_dash;
        painter.extend(Shape::dashed_line(
            &corners,
            Stroke::new(stroke, kit.colors.text),
            dash,
            dash,
        ));
    }
}

/// Names what is drawn in `rect` in the accessibility tree, with `value`.
fn describe(ui: &Ui, rect: Rect, id: Id, name: &str, value: String) {
    ui.interact(rect, id, Sense::hover())
        .widget_info(|| WidgetInfo {
            current_text_value: Some(value.clone()),
            ..WidgetInfo::labeled(Role::Image, true, name)
        });
}
