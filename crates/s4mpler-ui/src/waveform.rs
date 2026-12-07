//! The waveform views of the Chop View: the Overview, the Zoom and the Chop Strip
//! (`design/components/Overview.md`, `Zoom.md`, `ChopStrip.md`).
//!
//! Positions are frames of the shown Source; `s4mpler-ui` knows no Project, so they are
//! plain numbers here and the app converts them.

use egui::{
    Align2, Color32, Mesh, Painter, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, Ui,
    WidgetInfo, pos2, vec2,
};

use crate::active_kit;
use crate::kit::{Kit, PadPosition, PadTone};
use crate::tokens::{
    CHOP_STRIP_ENTRY_MAX_WIDTH, CHOP_STRIP_HEIGHT, OVERVIEW_HEIGHT, OVERVIEW_MARKER_HEIGHT,
    SELECTION_TINT, Tokens, ZOOM_HEIGHT, ZOOM_RULER_SPACING, ZOOM_TAB_HEIGHT, ZOOM_TAB_WIDTH,
    ZOOM_TINT, tokens,
};
use crate::widgets::corner;

/// The audio a waveform view draws: its length and its peaks. The widgets never read
/// samples themselves; the app answers from the Source's peak pyramid.
pub trait Waveform {
    /// Length in frames.
    fn length(&self) -> u64;

    /// Fills each of `columns` with the lowest and highest sample, from −1 to 1, of its
    /// share of the frames from `start` to `end`, split into equal stretches.
    fn peaks(&self, start: f64, end: f64, columns: &mut [[f32; 2]]);
}

/// A Chop as the waveform views mark it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChopMark {
    /// The name of the Chop's Pad, `A1` … `D16`.
    pub pad: String,
    /// The position of the Chop's Pad in its Bank, which picks its colour.
    pub position: PadPosition,
    /// The Chop's first frame.
    pub start: u64,
    /// The frame after the Chop's last.
    pub end: u64,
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
        (self.start as f64..self.end as f64).contains(&frame)
    }
}

/// What a click or a drag on the Overview or the Zoom did.
pub struct ViewResponse {
    /// The view's response.
    pub response: Response,
    /// The frame clicked, which becomes the playhead.
    pub clicked_frame: Option<u64>,
    /// While the pointer drags across the view: the frames from where the drag started
    /// to where the pointer is, first frame first. It becomes the selected range.
    pub dragged_range: Option<[u64; 2]>,
}

/// The x of `frame` in `rect`, which shows the frames from `start` to `end`.
fn x_of(frame: f64, rect: Rect, start: f64, end: f64) -> f32 {
    rect.left() + ((frame - start) / (end - start).max(1.0)) as f32 * rect.width()
}

/// The frame under `x` in `rect`, which shows the frames from `start` to `end`.
fn frame_at(x: f32, rect: Rect, start: f64, end: f64) -> u64 {
    let fraction = f64::from(((x - rect.left()) / rect.width()).clamp(0.0, 1.0));
    (start + fraction * (end - start)).round() as u64
}

/// The frame clicked in `rect`, if `response` is a click.
fn clicked_frame(response: &Response, rect: Rect, start: f64, end: f64) -> Option<u64> {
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
) -> Option<[u64; 2]> {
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
    [start, end]: [u64; 2],
    span: (f64, f64),
    kit: &Kit,
    tokens: &Tokens,
) {
    let left = x_of(start as f64, rect, span.0, span.1);
    let right = x_of(end as f64, rect, span.0, span.1);
    let rect = rect.shrink2(vec2(0.0, tokens.size.stroke));
    painter.rect_filled(
        Rect::from_x_y_ranges(left..=right, rect.y_range()),
        corner(tokens.radius.r0),
        kit.colors.text.gamma_multiply(SELECTION_TINT),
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
    pub length: u64,
    /// Every Chop of the shown Source.
    pub chops: Vec<ChopMark>,
    /// The frames the Zoom shows, framed; `None` draws no frame.
    pub zoom: Option<[u64; 2]>,
    /// The selected range, from its first frame to the frame after its last.
    pub selection: Option<[u64; 2]>,
    /// The playhead's frame.
    pub playhead: Option<u64>,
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
        let size = vec2(ui.available_width(), OVERVIEW_HEIGHT);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let span = (0.0, state.length as f64);
        if ui.is_rect_visible(rect) {
            let painter = ui.painter_at(rect);
            paint_well(&painter, rect, kit.display.edge, &kit, tokens);
            let inner = rect.shrink(tokens.space.s1);
            let lanes = marker_lanes(&state.chops);
            let lane_count = lanes.iter().copied().max().map_or(0, |lane| lane + 1);
            let markers_height = lane_count as f32 * (OVERVIEW_MARKER_HEIGHT + tokens.size.stroke);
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
                    - lanes[index] as f32 * (OVERVIEW_MARKER_HEIGHT + tokens.size.stroke);
                let left = x_of(chop.start as f64, inner, span.0, span.1);
                let right = x_of(chop.end as f64, inner, span.0, span.1).max(left + 1.0);
                painter.rect_filled(
                    Rect::from_min_max(
                        pos2(left, bottom - OVERVIEW_MARKER_HEIGHT),
                        pos2(right, bottom),
                    ),
                    corner(tokens.radius.r0),
                    chop.color(&kit),
                );
            }
            if let Some([start, end]) = state.zoom {
                let left = x_of(start as f64, inner, span.0, span.1);
                let right = x_of(end as f64, inner, span.0, span.1);
                painter.rect_stroke(
                    Rect::from_x_y_ranges(left..=right, rect.y_range()),
                    corner(tokens.radius.r0),
                    Stroke::new(tokens.size.stroke, kit.colors.text_3),
                    StrokeKind::Inside,
                );
            }
            if let Some(playhead) = state.playhead {
                let x = x_of(playhead as f64, inner, span.0, span.1);
                paint_playhead(&painter, inner, x, &kit, tokens);
            }
        }
        response.widget_info(|| WidgetInfo::labeled(Role::Image, true, "Overview"));
        let inner = rect.shrink(tokens.space.s1);
        let clicked_frame = clicked_frame(&response, inner, span.0, span.1);
        let dragged_range = dragged_range(ui, &response, inner, span.0, span.1);
        ViewResponse {
            response,
            clicked_frame,
            dragged_range,
        }
    }
}

/// The lane of each Chop's marker, 0 at the bottom: overlapping Chops stack upward.
fn marker_lanes(chops: &[ChopMark]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..chops.len()).collect();
    order.sort_by_key(|&index| (chops[index].start, chops[index].end));
    let mut lane_ends: Vec<u64> = Vec::new();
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
    /// The first frame shown.
    pub start: u64,
    /// The frame after the last shown.
    pub end: u64,
    /// The shown Source's frames per second, for the ruler.
    pub sample_rate: u32,
    /// The Chops of the shown Source.
    pub chops: Vec<ChopMark>,
    /// The selected range, from its first frame to the frame after its last.
    pub selection: Option<[u64; 2]>,
    /// The playhead's frame.
    pub playhead: Option<u64>,
}

/// A magnified part of the shown Source, with the selected Chop highlighted
/// (`design/components/Zoom.md`). It fills the available width; a click sets the
/// playhead.
pub struct Zoom<'a> {
    state: &'a ZoomState,
    waveform: Option<&'a dyn Waveform>,
    /// The height of the ruler and the well together; `None` gives the well
    /// [`ZOOM_HEIGHT`].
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
        let height = self.height.unwrap_or(ruler_height + ZOOM_HEIGHT);
        let size = vec2(ui.available_width(), height.max(ruler_height));
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let (ruler, well) = rect.split_top_bottom_at_y(rect.top() + ruler_height);
        let response = ui.interact(well, ui.scope_id().with("zoom"), Sense::click_and_drag());
        let span = (state.start as f64, state.end as f64);
        if ui.is_rect_visible(rect) {
            self.paint_ruler(ui, ruler, &kit, tokens);
            let painter = ui.painter_at(well);
            paint_well(&painter, well, kit.display.edge, &kit, tokens);
            let selected = state.chops.iter().find(|chop| chop.selected);
            if let Some(chop) = selected {
                let left = x_of(chop.start as f64, well, span.0, span.1);
                let right = x_of(chop.end as f64, well, span.0, span.1);
                let tint = kit
                    .pad_color(chop.position, PadTone::Bright)
                    .gamma_multiply(ZOOM_TINT);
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
                paint_wave(
                    &painter,
                    well.shrink(tokens.space.s1),
                    waveform,
                    span,
                    color_at,
                    tokens,
                );
            }
            if let Some(chop) = selected {
                let color = chop.color(&kit);
                let stroke = Stroke::new(tokens.size.stroke_strong, color);
                let tab = vec2(ZOOM_TAB_WIDTH, ZOOM_TAB_HEIGHT);
                for (frame, align) in [
                    (chop.start, Align2::CENTER_TOP),
                    (chop.end, Align2::CENTER_BOTTOM),
                ] {
                    let x = x_of(frame as f64, well, span.0, span.1);
                    painter.vline(x, well.y_range(), stroke);
                    let anchor = pos2(
                        x,
                        if align == Align2::CENTER_TOP {
                            well.top()
                        } else {
                            well.bottom()
                        },
                    );
                    painter.rect_filled(
                        align.anchor_size(anchor, tab),
                        corner(tokens.radius.r0),
                        color,
                    );
                }
            }
            if let Some(playhead) = state.playhead {
                let x = x_of(playhead as f64, well, span.0, span.1);
                paint_playhead(&painter, well, x, &kit, tokens);
            }
        }
        response.widget_info(|| WidgetInfo::labeled(Role::Image, true, "Zoom"));
        let clicked_frame = clicked_frame(&response, well, span.0, span.1);
        let dragged_range = dragged_range(ui, &response, well, span.0, span.1);
        ViewResponse {
            response,
            clicked_frame,
            dragged_range,
        }
    }

    /// The times along the top, at the widest round step that leaves
    /// [`ZOOM_RULER_SPACING`] between them.
    fn paint_ruler(&self, ui: &Ui, ruler: Rect, kit: &Kit, tokens: &Tokens) {
        let state = self.state;
        let rate = f64::from(state.sample_rate.max(1));
        let (start, end) = (state.start as f64 / rate, state.end as f64 / rate);
        let seconds_per_point = (end - start) / f64::from(ruler.width().max(1.0));
        let least = seconds_per_point * f64::from(ZOOM_RULER_SPACING);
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
    pub playhead: Option<u64>,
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
                ui.allocate_exact_size(vec2(width, CHOP_STRIP_HEIGHT), Sense::hover());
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
        let entry_width = ((width - gap * (count - 1.0)) / count).min(CHOP_STRIP_ENTRY_MAX_WIDTH);
        let origin = ui.cursor().min;
        let (_, _) = ui.allocate_exact_size(vec2(width, CHOP_STRIP_HEIGHT), Sense::hover());
        let mut clicked = None;
        for (index, entry) in self.entries.iter().enumerate() {
            let rect = Rect::from_min_size(
                origin + vec2(index as f32 * (entry_width + gap), 0.0),
                vec2(entry_width, CHOP_STRIP_HEIGHT),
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
        let span = (chop.start as f64, chop.end as f64);
        if let Some(waveform) = self.waveform {
            paint_wave(&painter, wave, waveform, span, |_| color, tokens);
        }
        if let Some(playhead) = entry.playhead
            && chop.contains(playhead as f64)
        {
            let x = x_of(playhead as f64, wave, span.0, span.1);
            paint_playhead(&painter, wave, x, kit, tokens);
        }
    }
}
