//! The waveform views of the Chop View: the Overview, the Zoom and the Chop Strip
//! (`design/components/Overview.md`, `Zoom.md`, `ChopStrip.md`).
//!
//! Positions are frames of the shown Source; `s4mpler-ui` knows no Project, so they are
//! [`WaveFrame`]s here and the app converts them.

use egui::{
    Align2, Color32, Context, CursorIcon, Event, Id, Mesh, MouseWheelUnit, Painter, Pos2, Rect,
    Response, Role, Sense, Shape, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};

use crate::active_kit;
use crate::choice::paint_focus;
use crate::kit::{Kit, PadPosition, PadTone};
use crate::tokens::{Tokens, tokens};
use crate::widgets::corner;

/// A frame of the audio a waveform view shows, from 0; also a length in frames, as the
/// frame after the last. The app maps the shown Source's frames to these one to one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WaveFrame(pub u64);

impl WaveFrame {
    /// The frame as a position between frames, for drawing.
    fn at(self) -> f64 {
        self.0 as f64
    }
}

/// The audio a waveform view draws: its length and its peaks. The widgets never read
/// samples themselves; the app answers from the Source's peak pyramid.
pub trait Waveform {
    /// Length in frames.
    fn length(&self) -> WaveFrame;

    /// Fills each of `columns` with the lowest and highest sample, from −1 to 1, of its
    /// share of the frames from `start` to `end`, split into equal stretches.
    fn peaks(&self, start: f64, end: f64, columns: &mut [[f32; 2]]);

    /// Frame `frame` with its channels mixed to one, from −1 to 1, for the Zoom at
    /// sample zoom, which reads at most a few hundred.
    fn sample(&self, frame: WaveFrame) -> f32;
}

/// A Chop as the waveform views mark it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChopMark {
    /// The name of the Chop's Pad, `A1` … `D16`.
    pub pad: String,
    /// The position of the Chop's Pad in its Bank, which picks its colour.
    pub position: PadPosition,
    /// The Chop's first frame.
    pub start: WaveFrame,
    /// The frame after the Chop's last.
    pub end: WaveFrame,
    /// The Chop is the selected one.
    pub selected: bool,
}

impl ChopMark {
    /// The Pad colour, in the bright tone when selected and the `-dim` tone otherwise
    /// (M1-AC-28).
    fn color(&self, kit: &Kit) -> Color32 {
        let tone = if self.selected {
            PadTone::Bright
        } else {
            PadTone::Dim
        };
        kit.pad_color(self.position, tone)
    }

    fn contains(&self, frame: f64) -> bool {
        (self.start.at()..self.end.at()).contains(&frame)
    }
}

/// Where egui's memory keeps the waveform view, edge tab or velocity lane that last had keyboard focus.
fn focused_view_id() -> Id {
    Id::unique("focused waveform view")
}

/// Notes that `response`, a waveform view, an edge tab or the velocity lane, has keyboard focus if it does.
pub(crate) fn note_focus(ui: &Ui, response: &Response) {
    if response.has_focus() {
        ui.data_mut(|data| data.insert_temp(focused_view_id(), response.id));
    }
}

/// Whether the control with keyboard focus uses Space and Return itself, so they must not
/// act on anything else. The Overview, the Zoom, its edge tabs and the velocity lane don't: a
/// key press says no place in them.
#[must_use]
pub fn focus_uses_press_keys(ctx: &Context) -> bool {
    let focused = ctx.memory(|memory| memory.focused());
    let view = ctx.data(|data| data.get_temp::<Id>(focused_view_id()));
    focused.is_some() && focused != view
}

/// What a click or a drag on the Overview or the Zoom did.
pub struct ViewResponse {
    /// The view's response.
    pub response: Response,
    /// The frame clicked, which becomes the playhead.
    pub clicked_frame: Option<WaveFrame>,
    /// While the pointer drags across the view: the frames from where the drag started
    /// to where the pointer is, first frame first. It becomes the selected range.
    pub dragged_range: Option<[WaveFrame; 2]>,
    /// The frames the Zoom shows from the next frame on, after a scroll or a zoom over
    /// the Zoom or a drag of the Overview's Zoom frame.
    pub view: Option<[WaveFrame; 2]>,
    /// The selected Chop's edge while its tab is dragged in the Zoom.
    pub edge: Option<EdgeDrag>,
}

/// One of the two boundaries of a Chop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChopEdge {
    /// The Chop's first frame.
    Start,
    /// The frame after the Chop's last.
    End,
}

/// The selected Chop's edge dragged by its tab in the Zoom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EdgeDrag {
    /// Which edge.
    pub edge: ChopEdge,
    /// The frame under the pointer.
    pub frame: WaveFrame,
    /// The drag ended this frame, placing the edge.
    pub done: bool,
}

/// The fewest frames the Zoom shows: a few dozen samples, each drawn as a dot.
pub const ZOOM_MIN_FRAMES: u64 = 32;

/// `view` with `factor` times as many frames, at least [`ZOOM_MIN_FRAMES`] and at most
/// the `length` of the Source, keeping frame `anchor` where it is in the view.
#[must_use]
pub fn zoomed(
    view: [WaveFrame; 2],
    factor: f64,
    anchor: f64,
    WaveFrame(length): WaveFrame,
) -> [WaveFrame; 2] {
    let [start, end] = view.map(WaveFrame::at);
    let span = ((end - start) * factor).clamp(ZOOM_MIN_FRAMES.min(length) as f64, length as f64);
    let fraction = ((anchor - start) / (end - start).max(1.0)).clamp(0.0, 1.0);
    placed(anchor - fraction * span, span, length)
}

/// `view` moved by `frames` (back when negative), within the `length` of the Source.
#[must_use]
pub fn scrolled(view: [WaveFrame; 2], frames: f64, WaveFrame(length): WaveFrame) -> [WaveFrame; 2] {
    let [start, end] = view.map(WaveFrame::at);
    placed(start + frames, end - start, length)
}

/// The `span` frames from `start`, moved to lie within the `length` of the Source.
fn placed(start: f64, span: f64, length: u64) -> [WaveFrame; 2] {
    let span = (span.round().max(1.0) as u64).min(length);
    let start = start.round().clamp(0.0, (length - span) as f64) as u64;
    [WaveFrame(start), WaveFrame(start + span)]
}

/// The x of `frame` in `rect`, which shows the frames from `start` to `end`.
fn x_of(frame: f64, rect: Rect, start: f64, end: f64) -> f32 {
    rect.left() + ((frame - start) / (end - start).max(1.0)) as f32 * rect.width()
}

/// The frame under `x` in `rect`, which shows the frames from `start` to `end`.
fn frame_at(x: f32, rect: Rect, start: f64, end: f64) -> WaveFrame {
    let fraction = f64::from(((x - rect.left()) / rect.width()).clamp(0.0, 1.0));
    WaveFrame((start + fraction * (end - start)).round() as u64)
}

/// The frame clicked in `rect`, if `response` is a click.
fn clicked_frame(response: &Response, rect: Rect, start: f64, end: f64) -> Option<WaveFrame> {
    if !response.clicked() {
        return None;
    }
    let x = response
        .interact_pointer_pos()
        .map_or(rect.center().x, |pos| pos.x);
    Some(frame_at(x, rect, start, end))
}

/// The frames from where the pointer was pressed to where it is, in order, while
/// `response` is dragged across `rect`, which shows the frames from `start` to `end`.
fn dragged_range(
    ui: &Ui,
    response: &Response,
    rect: Rect,
    start: f64,
    end: f64,
) -> Option<[WaveFrame; 2]> {
    if !response.dragged() {
        return None;
    }
    let (origin, now) =
        ui.input(|input| (input.pointer.press_origin(), input.pointer.latest_pos()));
    let (from, to) = (
        frame_at(origin?.x, rect, start, end),
        frame_at(now?.x, rect, start, end),
    );
    Some([from.min(to), from.max(to)])
}

/// A selected range from `start` to `end` across `rect`, which shows the frames from
/// `span.0` to `span.1`: tinted with `text`, with 1 px `text-2` edges, inside the
/// well's border.
fn paint_selection(
    painter: &Painter,
    rect: Rect,
    [start, end]: [WaveFrame; 2],
    span: (f64, f64),
    kit: &Kit,
    tokens: &Tokens,
) {
    let left = x_of(start.at(), rect, span.0, span.1);
    let right = x_of(end.at(), rect, span.0, span.1);
    let rect = rect.shrink2(vec2(0.0, tokens.size.stroke));
    painter.rect_filled(
        Rect::from_x_y_ranges(left..=right, rect.y_range()),
        corner(tokens.radius.r0),
        kit.colors
            .text
            .gamma_multiply(tokens.component.selection_tint),
    );
    let stroke = Stroke::new(tokens.size.stroke, kit.colors.text_2);
    for x in [left, right] {
        painter.vline(x, rect.y_range(), stroke);
    }
}

/// Draws the frames from `start` to `end` of `waveform` across `rect` as one mesh, one
/// column per point, each in `color_at` the frame in its middle.
fn paint_wave(
    painter: &Painter,
    rect: Rect,
    waveform: &dyn Waveform,
    (start, end): (f64, f64),
    color_at: impl Fn(f64) -> Color32,
    tokens: &Tokens,
) {
    let columns = rect.width().round().max(1.0) as usize;
    let mut peaks = vec![[0.0_f32; 2]; columns];
    waveform.peaks(start, end, &mut peaks);
    let width = rect.width() / columns as f32;
    let per_column = (end - start) / columns as f64;
    let half = rect.height() / 2.0;
    let middle = rect.center().y;
    let mut mesh = Mesh::default();
    for (index, [low, high]) in peaks.into_iter().enumerate() {
        let x = rect.left() + index as f32 * width;
        let top = middle - high.clamp(-1.0, 1.0) * half;
        let bottom = (middle - low.clamp(-1.0, 1.0) * half).max(top + tokens.size.stroke);
        let frame = start + per_column * (index as f64 + 0.5);
        mesh.add_colored_rect(
            Rect::from_min_max(pos2(x, top), pos2(x + width, bottom)),
            color_at(frame),
        );
    }
    painter.add(Shape::mesh(mesh));
}

/// Draws the frames from `start` to `end` of `waveform` across `rect` at sample zoom,
/// where each frame is wider than a point: a line through the samples with a square dot
/// on each, in `color_at` its frame.
fn paint_samples(
    painter: &Painter,
    rect: Rect,
    waveform: &dyn Waveform,
    (start, end): (f64, f64),
    color_at: impl Fn(f64) -> Color32,
    tokens: &Tokens,
) {
    let half = rect.height() / 2.0;
    let first = start.floor() as u64;
    let last = (end.ceil() as u64).min(waveform.length().0);
    let points: Vec<(Pos2, Color32)> = (first..last)
        .map(|frame| {
            let x = x_of(frame as f64, rect, start, end);
            let y = rect.center().y - waveform.sample(WaveFrame(frame)).clamp(-1.0, 1.0) * half;
            (pos2(x, y), color_at(frame as f64))
        })
        .collect();
    for pair in points.windows(2) {
        let [(from, color), (to, _)] = [pair[0], pair[1]];
        painter.line_segment([from, to], Stroke::new(tokens.size.stroke, color));
    }
    // Square dots: hard edges, as everything else (design/README.md, Principles).
    let dot = vec2(
        2.0 * tokens.size.stroke_strong,
        2.0 * tokens.size.stroke_strong,
    );
    for (at, color) in points {
        painter.rect_filled(
            Rect::from_center_size(at, dot),
            corner(tokens.radius.r0),
            color,
        );
    }
}

/// A recessed Display well filling `rect`.
fn paint_well(painter: &Painter, rect: Rect, border: Color32, kit: &Kit, tokens: &Tokens) {
    painter.rect(
        rect,
        corner(tokens.radius.r1),
        kit.display.background,
        Stroke::new(tokens.size.stroke, border),
        StrokeKind::Inside,
    );
}

/// The playhead, a 1 px line across `rect` at `x`.
fn paint_playhead(painter: &Painter, rect: Rect, x: f32, kit: &Kit, tokens: &Tokens) {
    painter.vline(
        x,
        rect.y_range(),
        Stroke::new(tokens.size.stroke, kit.lights.playhead),
    );
}

/// Everything the Overview shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverviewState {
    /// The shown Source's length in frames.
    pub length: WaveFrame,
    /// Every Chop of the shown Source.
    pub chops: Vec<ChopMark>,
    /// The frames the Zoom shows, framed; `None` draws no frame.
    pub zoom: Option<[WaveFrame; 2]>,
    /// The selected range, from its first frame to the frame after its last.
    pub selection: Option<[WaveFrame; 2]>,
    /// The playhead's frame.
    pub playhead: Option<WaveFrame>,
}

/// The waveform of the whole shown Source with a marker under each Chop
/// (`design/components/Overview.md`). It fills the available width; a click sets the
/// playhead.
pub struct Overview<'a> {
    state: &'a OverviewState,
    waveform: Option<&'a dyn Waveform>,
}

impl<'a> Overview<'a> {
    /// An Overview of `state`, drawing `waveform`; with none, only the markers, while
    /// the peaks are being built.
    #[must_use]
    pub fn new(state: &'a OverviewState, waveform: Option<&'a dyn Waveform>) -> Self {
        Self { state, waveform }
    }

    /// Draws the Overview.
    pub fn show(self, ui: &mut Ui) -> ViewResponse {
        let kit = active_kit(ui.ctx());
        let tokens = tokens();
        let state = self.state;
        let size = vec2(ui.available_width(), tokens.component.overview_h);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        note_focus(ui, &response);
        let span = (0.0, state.length.at());
        if ui.is_rect_visible(rect) {
            let painter = ui.painter_at(rect);
            paint_well(&painter, rect, kit.display.edge, &kit, tokens);
            let inner = rect.shrink(tokens.space.s1);
            let lanes = marker_lanes(&state.chops);
            let lane_count = lanes.iter().copied().max().map_or(0, |lane| lane + 1);
            let markers_height =
                lane_count as f32 * (tokens.component.overview_marker_h + tokens.size.stroke);
            let wave = Rect::from_min_max(
                inner.min,
                pos2(inner.right(), inner.bottom() - markers_height),
            );
            if let Some(selection) = state.selection {
                paint_selection(&painter, inner, selection, span, &kit, tokens);
            }
            if let Some(waveform) = self.waveform {
                paint_wave(&painter, wave, waveform, span, |_| kit.display.wave, tokens);
            }
            // Selected last, so it sits on top where markers meet.
            let mut order: Vec<usize> = (0..state.chops.len()).collect();
            order.sort_by_key(|&index| state.chops[index].selected);
            for index in order {
                let chop = &state.chops[index];
                let bottom = inner.bottom()
                    - lanes[index] as f32
                        * (tokens.component.overview_marker_h + tokens.size.stroke);
                let left = x_of(chop.start.at(), inner, span.0, span.1);
                let right =
                    x_of(chop.end.at(), inner, span.0, span.1).max(left + tokens.size.stroke);
                painter.rect_filled(
                    Rect::from_min_max(
                        pos2(left, bottom - tokens.component.overview_marker_h),
                        pos2(right, bottom),
                    ),
                    corner(tokens.radius.r0),
                    chop.color(&kit),
                );
            }
            if let Some([start, end]) = state.zoom {
                let left = x_of(start.at(), inner, span.0, span.1);
                let right = x_of(end.at(), inner, span.0, span.1);
                painter.rect_stroke(
                    Rect::from_x_y_ranges(left..=right, rect.y_range()),
                    corner(tokens.radius.r0),
                    Stroke::new(tokens.size.stroke, kit.colors.text_3),
                    StrokeKind::Inside,
                );
            }
            if let Some(playhead) = state.playhead {
                let x = x_of(playhead.at(), inner, span.0, span.1);
                paint_playhead(&painter, inner, x, &kit, tokens);
            }
            paint_focus(ui, rect, &response, &kit, tokens);
        }
        response.widget_info(|| WidgetInfo::labeled(Role::Image, true, "Overview"));
        let inner = rect.shrink(tokens.space.s1);
        let clicked_frame = clicked_frame(&response, inner, span.0, span.1);
        let view = self.dragged_zoom(ui, &response, inner);
        let dragged_range = if view.is_some() {
            None
        } else {
            dragged_range(ui, &response, inner, span.0, span.1)
        };
        ViewResponse {
            response,
            clicked_frame,
            dragged_range,
            view,
            edge: None,
        }
    }

    /// While a drag that started on the Zoom frame goes on: the frames the Zoom shows
    /// next, moved with the pointer. Such a drag selects no range.
    fn dragged_zoom(&self, ui: &Ui, response: &Response, inner: Rect) -> Option<[WaveFrame; 2]> {
        let state = self.state;
        let zoom = state.zoom?;
        let span = (0.0, state.length.at());
        // The Zoom's first frame when the drag started on the frame.
        let id = response.id.with("zoom frame drag");
        if response.drag_started() {
            let origin = ui.input(|input| input.pointer.press_origin())?;
            // Inside the frame's lines, or near a narrow frame's middle; never when the
            // Zoom shows the whole Source, which leaves nothing to move.
            let left = x_of(zoom[0].at(), inner, span.0, span.1);
            let right = x_of(zoom[1].at(), inner, span.0, span.1);
            let half = ((right - left) / 2.0 - tokens().size.stroke)
                .max(tokens().component.zoom_frame_grab);
            let on_frame = zoom != [WaveFrame(0), state.length]
                && (origin.x - (left + right) / 2.0).abs() < half;
            ui.data_mut(|data| data.insert_temp(id, on_frame.then_some(zoom[0])));
        }
        if !response.dragged() {
            ui.data_mut(|data| data.remove::<Option<WaveFrame>>(id));
            return None;
        }
        let start = ui
            .data(|data| data.get_temp::<Option<WaveFrame>>(id))
            .flatten()?;
        let (origin, now) =
            ui.input(|input| (input.pointer.press_origin(), input.pointer.latest_pos()));
        let frames_per_point = state.length.at() / f64::from(inner.width().max(1.0));
        let moved = f64::from(now?.x - origin?.x) * frames_per_point;
        let span = zoom[1].0 - zoom[0].0;
        Some(scrolled(
            [start, WaveFrame(start.0 + span)],
            moved,
            state.length,
        ))
    }
}

/// The lane of each Chop's marker, 0 at the bottom: overlapping Chops stack upward.
fn marker_lanes(chops: &[ChopMark]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..chops.len()).collect();
    order.sort_by_key(|&index| (chops[index].start, chops[index].end));
    let mut lane_ends: Vec<WaveFrame> = Vec::new();
    let mut lanes = vec![0; chops.len()];
    for index in order {
        let chop = &chops[index];
        let lane = lane_ends
            .iter()
            .position(|&end| end <= chop.start)
            .unwrap_or(lane_ends.len());
        if lane == lane_ends.len() {
            lane_ends.push(chop.end);
        } else {
            lane_ends[lane] = chop.end;
        }
        lanes[index] = lane;
    }
    lanes
}

/// Everything the Zoom shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZoomState {
    /// The shown Source's length in frames.
    pub length: WaveFrame,
    /// The first frame shown.
    pub start: WaveFrame,
    /// The frame after the last shown.
    pub end: WaveFrame,
    /// The shown Source's frames per second, for the ruler.
    pub sample_rate: u32,
    /// The Chops of the shown Source.
    pub chops: Vec<ChopMark>,
    /// The selected range, from its first frame to the frame after its last.
    pub selection: Option<[WaveFrame; 2]>,
    /// The playhead's frame.
    pub playhead: Option<WaveFrame>,
}

/// A magnified part of the shown Source, with the selected Chop highlighted
/// (`design/components/Zoom.md`). It fills the available width; a click sets the
/// playhead.
pub struct Zoom<'a> {
    state: &'a ZoomState,
    waveform: Option<&'a dyn Waveform>,
    /// The height of the ruler and the well together; `None` gives the well
    /// [`ComponentSizes::zoom_h`](crate::ComponentSizes::zoom_h).
    height: Option<f32>,
}

impl<'a> Zoom<'a> {
    /// A Zoom of `state`, drawing `waveform`; with none, only the Chops, while the peaks
    /// are being built.
    #[must_use]
    pub fn new(state: &'a ZoomState, waveform: Option<&'a dyn Waveform>) -> Self {
        Self {
            state,
            waveform,
            height: None,
        }
    }

    /// The same Zoom, `height` tall with its ruler, so a view can give it the room it
    /// has left.
    #[must_use]
    pub fn height(self, height: f32) -> Self {
        Self {
            height: Some(height),
            ..self
        }
    }

    /// Draws the ruler and the Zoom.
    pub fn show(self, ui: &mut Ui) -> ViewResponse {
        let kit = active_kit(ui.ctx());
        let tokens = tokens();
        let state = self.state;
        let ruler_height = tokens.text.value_sm.line_height + tokens.space.s1;
        let height = self
            .height
            .unwrap_or(ruler_height + tokens.component.zoom_h);
        let size = vec2(ui.available_width(), height.max(ruler_height));
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let (ruler, well) = rect.split_top_bottom_at_y(rect.top() + ruler_height);
        let id = ui.scope_id().with("zoom");
        let response = ui.interact(well, id, Sense::click_and_drag());
        let span = (state.start.at(), state.end.at());
        let selected = state.chops.iter().find(|chop| chop.selected);
        // The tabs come after the well, so a press on a tab drags the edge, not a range.
        let tabs: Vec<(ChopEdge, Rect, Response)> = selected
            .map(|chop| {
                [ChopEdge::Start, ChopEdge::End].map(|edge| {
                    let rect = tab_rect(chop, edge, well, span);
                    let response = ui
                        .interact(rect, id.with(edge), Sense::drag())
                        .on_hover_cursor(CursorIcon::ResizeHorizontal);
                    let name = match edge {
                        ChopEdge::Start => format!("Chop {} start", chop.pad),
                        ChopEdge::End => format!("Chop {} end", chop.pad),
                    };
                    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
                    (edge, rect, response)
                })
            })
            .into_iter()
            .flatten()
            .collect();
        note_focus(ui, &response);
        for (_, _, tab) in &tabs {
            note_focus(ui, tab);
        }
        if ui.is_rect_visible(rect) {
            self.paint_ruler(ui, ruler, &kit, tokens);
            let painter = ui.painter_at(well);
            paint_well(&painter, well, kit.display.edge, &kit, tokens);
            if let Some(chop) = selected {
                let left = x_of(chop.start.at(), well, span.0, span.1);
                let right = x_of(chop.end.at(), well, span.0, span.1);
                let tint = kit
                    .pad_color(chop.position, PadTone::Bright)
                    .gamma_multiply(tokens.component.zoom_tint);
                painter.rect_filled(
                    Rect::from_x_y_ranges(left..=right, well.shrink(tokens.size.stroke).y_range()),
                    corner(tokens.radius.r0),
                    tint,
                );
            }
            if let Some(selection) = state.selection {
                paint_selection(&painter, well, selection, span, &kit, tokens);
            }
            if let Some(waveform) = self.waveform {
                let color_at = |frame: f64| {
                    selected
                        .filter(|chop| chop.contains(frame))
                        .or_else(|| state.chops.iter().find(|chop| chop.contains(frame)))
                        .map_or(kit.display.wave, |chop| chop.color(&kit))
                };
                let inner = well.shrink(tokens.space.s1);
                if span.1 - span.0 < f64::from(inner.width()) {
                    paint_samples(&painter, inner, waveform, span, color_at, tokens);
                } else {
                    paint_wave(&painter, inner, waveform, span, color_at, tokens);
                }
            }
            if let Some(chop) = selected {
                let color = chop.color(&kit);
                let stroke = Stroke::new(tokens.size.stroke_strong, color);
                for (edge, tab, _) in &tabs {
                    let frame = match edge {
                        ChopEdge::Start => chop.start,
                        ChopEdge::End => chop.end,
                    };
                    let x = x_of(frame.at(), well, span.0, span.1);
                    painter.vline(x, well.y_range(), stroke);
                    painter.rect_filled(*tab, corner(tokens.radius.r0), color);
                }
            }
            if let Some(playhead) = state.playhead {
                let x = x_of(playhead.at(), well, span.0, span.1);
                paint_playhead(&painter, well, x, &kit, tokens);
            }
            paint_focus(ui, well, &response, &kit, tokens);
            for (_, tab, response) in &tabs {
                paint_focus(ui, *tab, response, &kit, tokens);
            }
        }
        let rate = f64::from(state.sample_rate.max(1));
        let shown = format!(
            "{} to {}",
            ruler_time(span.0 / rate, 0.001),
            ruler_time(span.1 / rate, 0.001),
        );
        response.widget_info(|| WidgetInfo {
            current_text_value: Some(shown.clone()),
            ..WidgetInfo::labeled(Role::Image, true, "Zoom")
        });
        let pointer = ui.input(|input| input.pointer.latest_pos());
        let edge = tabs.iter().find_map(|(edge, _, response)| {
            let done = response.drag_stopped();
            let x = pointer?.x;
            (response.dragged() || done).then(|| EdgeDrag {
                edge: *edge,
                frame: frame_at(x, well, span.0, span.1),
                done,
            })
        });
        let view = pointer
            .filter(|&pointer| well.contains(pointer))
            .and_then(|pointer| self.scrolled_or_zoomed(ui, well, pointer));
        let clicked_frame = clicked_frame(&response, well, span.0, span.1);
        let dragged_range = dragged_range(ui, &response, well, span.0, span.1);
        ViewResponse {
            response,
            clicked_frame,
            dragged_range,
            view,
            edge,
        }
    }

    /// The frames to show after this frame's scrolling over the Zoom: a scroll pans;
    /// pinch, ⌘-scroll or ⌥-scroll zooms around the `pointer`. Read from the wheel
    /// events themselves, unsmoothed, so a scroll ends with its modifier.
    fn scrolled_or_zoomed(&self, ui: &Ui, well: Rect, pointer: Pos2) -> Option<[WaveFrame; 2]> {
        let state = self.state;
        let view = [state.start, state.end];
        let span = (state.start.at(), state.end.at());
        let (line, zoom_speed) = ui.ctx().options(|options| {
            let input = &options.input_options;
            (input.line_scroll_speed, input.scroll_zoom_speed)
        });
        let (mut pan, mut zoom) = (0.0_f32, 0.0_f32);
        let pinch = ui.input(|input| {
            for event in &input.events {
                if let Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                    ..
                } = event
                {
                    let points = match unit {
                        MouseWheelUnit::Point => delta.x + delta.y,
                        MouseWheelUnit::Line => (delta.x + delta.y) * line,
                        MouseWheelUnit::Page => (delta.x + delta.y) * well.width(),
                    };
                    if modifiers.alt {
                        zoom += points;
                    } else if !modifiers.command {
                        pan += points;
                    }
                }
            }
            input.zoom_delta()
        });
        let factor = f64::from((-zoom_speed * zoom).exp() / pinch);
        if factor != 1.0 {
            let anchor = frame_at(pointer.x, well, span.0, span.1).at();
            return Some(zoomed(view, factor, anchor, state.length));
        }
        let frames_per_point = (span.1 - span.0) / f64::from(well.width().max(1.0));
        (pan != 0.0).then(|| scrolled(view, -f64::from(pan) * frames_per_point, state.length))
    }

    /// The times along the top, at the widest round step that leaves
    /// `zoom-ruler-spacing` between them.
    fn paint_ruler(&self, ui: &Ui, ruler: Rect, kit: &Kit, tokens: &Tokens) {
        let state = self.state;
        let rate = f64::from(state.sample_rate.max(1));
        let (start, end) = (state.start.at() / rate, state.end.at() / rate);
        let seconds_per_point = (end - start) / f64::from(ruler.width().max(1.0));
        let least = seconds_per_point * f64::from(tokens.component.zoom_ruler_spacing);
        let step = RULER_STEPS
            .iter()
            .copied()
            .find(|&step| step >= least)
            .unwrap_or(least.ceil());
        let painter = ui.painter_at(ruler);
        let mut tick = (start / step).ceil() * step;
        while tick < end {
            let x = x_of(tick, ruler, start, end);
            painter.vline(
                x,
                ruler.y_range(),
                Stroke::new(tokens.size.stroke, kit.colors.line),
            );
            let text = ruler_time(tick, step);
            let galley = ui.fonts_mut(|fonts| {
                fonts.layout_job(tokens.text.value_sm.job(&text, kit.colors.text_4))
            });
            painter.galley(
                pos2(x + tokens.space.s1, ruler.top()),
                galley,
                kit.colors.text_4,
            );
            tick += step;
        }
    }
}

/// The tab of `chop`'s `edge` in `well`, which shows the frames from `span.0` to
/// `span.1`: hanging from the top at the start, standing on the bottom at the end.
fn tab_rect(chop: &ChopMark, edge: ChopEdge, well: Rect, span: (f64, f64)) -> Rect {
    let size = vec2(tokens().component.zoom_tab_w, tokens().component.zoom_tab_h);
    match edge {
        ChopEdge::Start => {
            let x = x_of(chop.start.at(), well, span.0, span.1);
            Align2::CENTER_TOP.anchor_size(pos2(x, well.top()), size)
        }
        ChopEdge::End => {
            let x = x_of(chop.end.at(), well, span.0, span.1);
            Align2::CENTER_BOTTOM.anchor_size(pos2(x, well.bottom()), size)
        }
    }
}

/// The ruler's steps in seconds, finest first.
const RULER_STEPS: [f64; 18] = [
    0.001, 0.002, 0.005, 0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0,
    120.0, 300.0,
];

/// `seconds` as the ruler shows it: `m:ss` on whole-second steps, `m:ss.mmm` on finer.
fn ruler_time(seconds: f64, step: f64) -> String {
    let millis = (seconds * 1000.0).round() as u64;
    let whole = format!("{}:{:02}", millis / 60_000, millis / 1000 % 60);
    if step >= 1.0 {
        whole
    } else {
        format!("{whole}.{:03}", millis % 1000)
    }
}

/// One entry of the Chop Strip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChopStripEntry {
    /// The Chop.
    pub chop: ChopMark,
    /// The Chop's length as shown, e.g. `3.17 s`.
    pub length: String,
    /// The playhead's frame, drawn while it is inside the Chop.
    pub playhead: Option<WaveFrame>,
}

impl ChopStripEntry {
    /// The accessible name, e.g. "Chop A4, 3.17 s".
    fn accessible_name(&self) -> String {
        format!("Chop {}, {}", self.chop.pad, self.length)
    }
}

/// The row of small waveforms of the shown Source's Chops
/// (`design/components/ChopStrip.md`). It fills the available width.
pub struct ChopStrip<'a> {
    entries: &'a [ChopStripEntry],
    waveform: Option<&'a dyn Waveform>,
    empty: &'a str,
}

impl<'a> ChopStrip<'a> {
    /// A Chop Strip of `entries`, in Source order, drawing `waveform`; with none, only
    /// the names and lengths, while the peaks are being built. With no entries it shows
    /// `empty`.
    #[must_use]
    pub fn new(
        entries: &'a [ChopStripEntry],
        waveform: Option<&'a dyn Waveform>,
        empty: &'a str,
    ) -> Self {
        Self {
            entries,
            waveform,
            empty,
        }
    }

    /// Draws the entries; returns the index of the one clicked, if any.
    pub fn show(self, ui: &mut Ui) -> Option<usize> {
        let kit = active_kit(ui.ctx());
        let tokens = tokens();
        let width = ui.available_width();
        if self.entries.is_empty() {
            let (rect, response) =
                ui.allocate_exact_size(vec2(width, tokens.component.chop_strip_h), Sense::hover());
            if ui.is_rect_visible(rect) {
                paint_well(ui.painter(), rect, kit.colors.line, &kit, tokens);
                let galley = ui.fonts_mut(|fonts| {
                    fonts.layout_job(tokens.text.body.job(self.empty, kit.colors.text_4))
                });
                let at = Align2::CENTER_CENTER
                    .anchor_size(rect.center(), galley.size())
                    .min;
                ui.painter().galley(at, galley, kit.colors.text_4);
            }
            let empty = self.empty;
            response.widget_info(|| WidgetInfo::labeled(Role::Label, true, empty));
            return None;
        }
        let gap = tokens.space.s2;
        let count = self.entries.len() as f32;
        let entry_width =
            ((width - gap * (count - 1.0)) / count).min(tokens.component.chop_strip_entry_max_w);
        let origin = ui.cursor().min;
        let (_, _) =
            ui.allocate_exact_size(vec2(width, tokens.component.chop_strip_h), Sense::hover());
        let mut clicked = None;
        for (index, entry) in self.entries.iter().enumerate() {
            let rect = Rect::from_min_size(
                origin + vec2(index as f32 * (entry_width + gap), 0.0),
                vec2(entry_width, tokens.component.chop_strip_h),
            );
            let response = ui.interact(
                rect,
                ui.scope_id().with(("chop strip", index)),
                Sense::click(),
            );
            if response.clicked() {
                clicked = Some(index);
            }
            if ui.is_rect_visible(rect) {
                self.paint_entry(ui, rect, entry, &kit, tokens);
                paint_focus(ui, rect, &response, &kit, tokens);
            }
            response.widget_info(|| {
                WidgetInfo::selected(
                    Role::Button,
                    true,
                    entry.chop.selected,
                    entry.accessible_name(),
                )
            });
        }
        clicked
    }

    fn paint_entry(&self, ui: &Ui, rect: Rect, entry: &ChopStripEntry, kit: &Kit, tokens: &Tokens) {
        let chop = &entry.chop;
        let color = chop.color(kit);
        let border = if chop.selected {
            color
        } else {
            kit.colors.line
        };
        let painter = ui.painter_at(rect);
        paint_well(&painter, rect, border, kit, tokens);
        let inner = rect.shrink(tokens.space.s2);
        let layout = |text: &str, color| {
            ui.fonts_mut(|fonts| fonts.layout_job(tokens.text.value.job(text, color)))
        };
        // The name keeps the bright tone: text needs 4.5:1, the dim tones reach 3.6:1.
        let name_color = kit.pad_color(chop.position, PadTone::Bright);
        let name = layout(&chop.pad, name_color);
        let length = layout(&entry.length, kit.display.ink_dim);
        let row_height = name.size().y;
        painter.galley(inner.left_top(), name, name_color);
        painter.galley(
            Align2::RIGHT_TOP
                .anchor_size(inner.right_top(), length.size())
                .min,
            length,
            kit.display.ink_dim,
        );
        let wave = Rect::from_min_max(
            pos2(inner.left(), inner.top() + row_height + tokens.space.s1),
            inner.max,
        );
        let span = (chop.start.at(), chop.end.at());
        if let Some(waveform) = self.waveform {
            paint_wave(&painter, wave, waveform, span, |_| color, tokens);
        }
        if let Some(playhead) = entry.playhead
            && chop.contains(playhead.at())
        {
            let x = x_of(playhead.at(), wave, span.0, span.1);
            paint_playhead(&painter, wave, x, kit, tokens);
        }
    }
}
