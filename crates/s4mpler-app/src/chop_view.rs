//! The Chop View (`design/screens/m1/chop-view.png`): the Chop Strip, the Overview and
//! the Zoom of the shown Source, Make Chop, the compact Pads of the current Bank and the
//! Selected Chop panel.

use eframe::egui;
use s4mpler_media::PeakPyramid;
use s4mpler_project::{Bank, Chop, PadId, Project, Source, SourceFrames};
use s4mpler_ui::{
    Button, Choice, ChopMark, ChopStrip, ChopStripEntry, EdgeDrag, Glyph, Overview, OverviewState,
    PadSize, PadTone, Readout, Segmented, WaveFrame, Waveform, ZOOM_MIN_HEIGHT, Zoom, ZoomState,
    active_kit, tokens, zoomed,
};

use crate::audio::PadCommand;
use crate::import::format_time;
use crate::pad_area::{PadArea, bank_name, format_length, pad_name, pad_of, position};

/// The Source the Chop View shows, with its peaks once they are built.
pub(crate) struct ShownSource<'a> {
    pub source: &'a Source,
    pub waveform: Option<SourceWaveform<'a>>,
}

/// A Source's audio as the waveform views draw it: from its peak pyramid, and from its
/// samples only at sample zoom.
pub(crate) struct SourceWaveform<'a> {
    pub audio: &'a s4mpler_media::SourceAudio,
    pub peaks: &'a PeakPyramid,
}

impl Waveform for SourceWaveform<'_> {
    fn length(&self) -> WaveFrame {
        WaveFrame(self.audio.frames())
    }

    fn peaks(&self, start: f64, end: f64, columns: &mut [[f32; 2]]) {
        self.peaks.peaks(self.audio, start, end, columns);
    }

    fn sample(&self, WaveFrame(frame): WaveFrame) -> f32 {
        self.audio.mixed(frame).unwrap_or(0.0)
    }
}

/// What the user did in the Chop View this frame.
#[derive(Default)]
pub(crate) struct ChopViewInput {
    /// The playhead was set here.
    pub playhead: Option<SourceFrames>,
    /// A Chop Strip entry selected the Chop of this Pad.
    pub select: Option<PadId>,
    /// A drag across the Overview or the Zoom selected this range, first frame first.
    pub range: Option<[SourceFrames; 2]>,
    /// Make Chop was clicked.
    pub make_chop: bool,
    /// The frames the Zoom shows from the next frame on.
    pub zoom: Option<[SourceFrames; 2]>,
    /// The selected Chop's edge while its tab is dragged in the Zoom.
    pub edge: Option<EdgeDrag>,
    /// A Pad holding a Chop was dropped on another Pad, or Move to Pad… chose another
    /// Pad for the selected Chop: the first onto the second.
    pub moved: Option<(PadId, PadId)>,
    /// Delete Chop was clicked for the Chop of this Pad.
    pub delete_chop: Option<PadId>,
    /// What the engine has to do for the Pads.
    pub commands: Vec<PadCommand>,
}

/// The state the Chop View shows.
pub(crate) struct ChopViewState<'a> {
    pub project: &'a Project,
    pub shown: Option<ShownSource<'a>>,
    pub playhead: SourceFrames,
    pub playing: bool,
    /// The selected range of the shown Source, first frame first, if any.
    pub range: Option<[SourceFrames; 2]>,
    /// The frames of the shown Source the Zoom shows.
    pub zoom: [SourceFrames; 2],
    /// A Chop as it shows while one of its edges is dragged, before it is edited.
    pub dragged: Option<(PadId, Chop)>,
}

/// The Chops of `source` in Source order, with their Pads, as the waveform views mark
/// them, with the Chop of `selected` marked selected and the `dragged` one where its
/// edge is being dragged.
fn chops_of(
    project: &Project,
    source: &Source,
    selected: PadId,
    dragged: Option<(PadId, Chop)>,
) -> Vec<(PadId, ChopMark)> {
    let mut chops: Vec<(PadId, ChopMark)> = PadId::all()
        .filter_map(|pad| {
            let chop = match dragged {
                Some((dragged, chop)) if dragged == pad => chop,
                _ => project.pad(pad).chop?,
            };
            let mark = ChopMark {
                pad: pad_name(pad),
                position: position(usize::from(pad.number() - 1)),
                start: wave(chop.start),
                end: wave(chop.end),
                selected: pad == selected,
            };
            (chop.source == source.id).then_some((pad, mark))
        })
        .collect();
    chops.sort_by_key(|(_, chop)| (chop.start, chop.end));
    chops
}

/// The frames the Zoom shows until it is zoomed or scrolled: the selected `chop` with
/// one Chop-length of margin on each side, within the Source's `length`; the whole
/// Source when no Chop of it is selected.
pub(crate) fn framing(chop: Option<Chop>, length: SourceFrames) -> [SourceFrames; 2] {
    chop.map_or([SourceFrames(0), length], |chop| {
        let margin = chop.end.0 - chop.start.0;
        [
            SourceFrames(chop.start.0.saturating_sub(margin)),
            SourceFrames((chop.end.0 + margin).min(length.0)),
        ]
    })
}

/// Frame `frame` of the shown Source as the waveform views place it.
fn wave(SourceFrames(frame): SourceFrames) -> WaveFrame {
    WaveFrame(frame)
}

/// The frame of the shown Source a waveform view's `frame` is.
fn source_frame(WaveFrame(frame): WaveFrame) -> SourceFrames {
    SourceFrames(frame)
}

/// Zoom length: how long the frames the Zoom shows last, as the readout beside −/+
/// shows it, to a hundredth of a millisecond at sample zoom.
fn format_zoom_length(seconds: f64) -> String {
    if seconds < 0.01 {
        format!("{:.2} ms", seconds * 1000.0)
    } else {
        format_length(seconds)
    }
}

/// A section label in capitals on the left and `right` on the right, above a panel.
fn heading(ui: &mut egui::Ui, label: egui::text::LayoutJob, right: egui::text::LayoutJob) {
    let tokens = tokens();
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(right);
        });
    });
    ui.add_space(tokens.space.s2);
}

/// Draws the Chop View into `ui`: `pad_area`'s compact Pads and the Selected Chop panel
/// along the bottom, and above them the Chop Strip, the Overview and the Zoom, which
/// takes the height left, so the whole view fits the window.
pub(crate) fn show(
    ui: &mut egui::Ui,
    state: &ChopViewState<'_>,
    pad_area: &mut PadArea,
) -> ChopViewInput {
    let kit = active_kit(ui.ctx());
    let tokens = tokens();
    let mut input = ChopViewInput::default();
    let selected = pad_area.selected();

    egui::Panel::bottom("chop view pads")
        .resizable(false)
        .show_separator_line(false)
        .frame(egui::Frame::new())
        .show(ui, |ui| {
            ui.add_space(tokens.space.s3);
            // The compact Pads take the left third; the Selected Chop panel the rest.
            let width = (ui.available_width() - tokens.space.s6) / 3.0;
            let column = egui::Layout::top_down(egui::Align::LEFT);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(egui::vec2(width, 0.0), column, |ui| {
                    ui.set_width(width);
                    let pads = pad_area.show(ui, state.project, PadSize::Compact);
                    input.commands = pads.commands;
                    input.moved = pads.moved;
                });
                ui.add_space(tokens.space.s6 - ui.spacing().item_spacing.x);
                let size = egui::vec2(ui.available_width(), 0.0);
                ui.allocate_ui_with_layout(size, column, |ui| {
                    selected_chop(ui, state.project, pad_area, &mut input);
                });
            });
        });

    match &state.shown {
        None => {
            ui.label(tokens.text.body.job(
                "No Source shown · import one with File > Import or drop files on the window",
                kit.colors.text_4,
            ));
        }
        Some(shown) => {
            let source = shown.source;
            let rate = source.sample_rate;
            let length = wave(source.length);
            let waveform = shown.waveform.as_ref().map(|w| w as &dyn Waveform);
            let (pads, chops): (Vec<PadId>, Vec<ChopMark>) =
                chops_of(state.project, source, selected, state.dragged)
                    .into_iter()
                    .unzip();
            let playhead = wave(state.playhead);
            let range = state.range.map(|range| range.map(wave));

            let count = match chops.len() {
                1 => "1 CHOP".to_owned(),
                n => format!("{n} CHOPS"),
            };
            heading(
                ui,
                tokens.text.label.job("CHOP STRIP", kit.colors.text_4),
                tokens.text.label.job(&count, kit.colors.text_4),
            );
            let entries: Vec<ChopStripEntry> = chops
                .iter()
                .map(|chop| ChopStripEntry {
                    length: format_length((chop.end.0 - chop.start.0) as f64 / f64::from(rate)),
                    playhead: state.playing.then_some(playhead),
                    chop: chop.clone(),
                })
                .collect();
            if let Some(index) =
                ChopStrip::new(&entries, waveform, "No Chops of this Source").show(ui)
            {
                input.select = Some(pads[index]);
            }
            ui.add_space(tokens.space.s3);

            let mut label = tokens.text.label.job("OVERVIEW · ", kit.colors.text_4);
            label.append(
                &source.file_name,
                0.0,
                tokens.text.body.format(kit.colors.text),
            );
            // Times read in B612 Mono, as everywhere else in the view.
            let span = format!("{} — {}", format_time(0, rate), format_time(length.0, rate));
            heading(
                ui,
                label,
                tokens.text.value_sm.job(&span, kit.colors.text_4),
            );
            let zoom = state.zoom.map(wave);
            let overview = OverviewState {
                length,
                chops: chops.clone(),
                zoom: Some(zoom),
                selection: range,
                playhead: Some(playhead),
            };
            let response = Overview::new(&overview, waveform).show(ui);
            if let Some(frame) = response.clicked_frame {
                input.playhead = Some(source_frame(frame));
            }
            if let Some(dragged) = response.dragged_range {
                input.range = Some(dragged.map(source_frame));
            }
            input.zoom = response.view.map(|view| view.map(source_frame));
            ui.add_space(tokens.space.s3);

            let mut label = tokens.text.label.job("ZOOM", kit.colors.text_4);
            if let Some(chop) = chops.iter().find(|chop| chop.selected) {
                let color = kit.pad_color(chop.position, s4mpler_ui::PadTone::Bright);
                label.append(" · ", 0.0, tokens.text.label.format(kit.colors.text_4));
                label.append(
                    &format!("CHOP {}", chop.pad),
                    0.0,
                    tokens.text.label.format(color),
                );
            }
            ui.horizontal(|ui| {
                ui.label(label);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let seconds = (zoom[1].0 - zoom[0].0) as f64 / f64::from(rate.max(1));
                    let shown = format_zoom_length(seconds);
                    let width = ui
                        .fonts_mut(|fonts| {
                            fonts.layout_job(tokens.text.value.job(&shown, kit.colors.text))
                        })
                        .size()
                        .x;
                    let size = egui::vec2(width + 2.0 * tokens.space.s2, tokens.size.control_h);
                    ui.add_sized(size, Readout::new("Zoom length", shown));
                    let middle = (zoom[0].0 + zoom[1].0) as f64 / 2.0;
                    for (name, glyph, factor) in [
                        ("Zoom in", Glyph::Plus, 0.5),
                        ("Zoom out", Glyph::Minus, 2.0),
                    ] {
                        if ui.add(Button::icon(name, glyph)).clicked() {
                            let view = zoomed(zoom, factor, middle, length);
                            input.zoom = Some(view.map(source_frame));
                        }
                    }
                    let make_chop = Button::new("MAKE CHOP")
                        .shortcut("Return")
                        .enabled(range.is_some_and(|[start, end]| start < end));
                    input.make_chop = ui.add(make_chop).clicked();
                });
            });
            ui.add_space(tokens.space.s2);
            let zoom = ZoomState {
                length,
                start: zoom[0],
                end: zoom[1],
                sample_rate: rate,
                chops,
                selection: range,
                playhead: Some(playhead),
            };
            let height = ui.available_height().max(ZOOM_MIN_HEIGHT);
            let response = Zoom::new(&zoom, waveform).height(height).show(ui);
            if let Some(frame) = response.clicked_frame {
                input.playhead = Some(source_frame(frame));
            }
            if let Some(dragged) = response.dragged_range {
                input.range = Some(dragged.map(source_frame));
            }
            input.zoom = response
                .view
                .map(|view| view.map(source_frame))
                .or(input.zoom);
            input.edge = response.edge;
        }
    }
    input
}

/// The Selected Chop panel: the Chop of the selected Pad, its Source, its start, end and
/// length in time and in Source frames, and the commands Play Chop, Move to Pad… and
/// Delete Chop.
fn selected_chop(
    ui: &mut egui::Ui,
    project: &Project,
    pad_area: &mut PadArea,
    input: &mut ChopViewInput,
) {
    let pad = pad_area.selected();
    let kit = active_kit(ui.ctx());
    let tokens = tokens();
    let frame = egui::Frame::new()
        .fill(kit.colors.panel)
        .stroke(egui::Stroke::new(tokens.size.stroke, kit.colors.line))
        .corner_radius(tokens.radius.r1)
        .inner_margin(tokens.space.s4);
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        let chop = project.pad(pad).chop;
        let source = chop.and_then(|chop| project.source(chop.source));
        let (Some(chop), Some(source)) = (chop, source) else {
            ui.label(tokens.text.label.job(
                &format!("PAD {} · NO CHOP", pad_name(pad)),
                kit.colors.text_4,
            ));
            ui.add_space(tokens.space.s2);
            ui.label(tokens.text.body.job(
                "Select a range in the Overview or the Zoom, then Make Chop",
                kit.colors.text_4,
            ));
            return;
        };
        let color = kit.pad_color(position(usize::from(pad.number() - 1)), PadTone::Bright);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = tokens.space.s2;
            let (led, _) = ui.allocate_exact_size(
                egui::vec2(tokens.size.led, tokens.size.led),
                egui::Sense::hover(),
            );
            ui.painter().rect_filled(led, tokens.radius.r0, color);
            ui.label(
                tokens
                    .text
                    .body_strong
                    .job(&format!("Chop {}", pad_name(pad)), kit.colors.text),
            );
            ui.label(tokens.text.body.job(&source.file_name, kit.colors.text_3));
        });
        ui.add_space(tokens.space.s3);
        let rate = source.sample_rate;
        let length = chop.end.0 - chop.start.0;
        let fields = [
            ("START", format_time(chop.start.0, rate), chop.start.0),
            ("END", format_time(chop.end.0, rate), chop.end.0),
            (
                "LENGTH",
                format_duration(length as f64 / f64::from(rate.max(1))),
                length,
            ),
        ];
        ui.columns(fields.len(), |columns| {
            for (ui, (name, time, frames)) in columns.iter_mut().zip(fields) {
                ui.label(tokens.text.label.job(name, kit.colors.text_4));
                ui.add_space(tokens.space.s1);
                ui.add(Readout::new(name, time));
                ui.add_space(tokens.space.s1);
                ui.label(tokens.text.value_sm.job(
                    &format!("{} frames", group_digits(frames)),
                    kit.colors.text_3,
                ));
            }
        });
        ui.add_space(tokens.space.s3);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = tokens.space.s2;
            let play = ui.add(Button::new("PLAY CHOP"));
            input.commands.extend(pad_area.audition(ui, &play, pad));
            let move_to = ui.add(Button::new("MOVE TO PAD…"));
            if let Some(target) = move_to_pad(ui, &move_to, pad) {
                input.moved = Some((pad, target));
            }
            if ui.add(Button::new("DELETE CHOP").danger()).clicked() {
                input.delete_chop = Some(pad);
            }
        });
    });
}

/// The list Move to Pad… opens under `button`: a Bank switch and the 16 Pads of that
/// Bank. Returns the Pad chosen for the Chop of `pad`; the list then closes.
fn move_to_pad(ui: &egui::Ui, button: &egui::Response, pad: PadId) -> Option<PadId> {
    let kit = active_kit(ui.ctx());
    let tokens = tokens();
    let bank_id = button.id.with("bank");
    let mut bank = ui
        .data(|data| data.get_temp::<Bank>(bank_id))
        .unwrap_or(pad.bank());
    let banks = Bank::ALL.map(|bank| Choice::new(bank, bank_name(bank)));
    let list = egui::Frame::new()
        .fill(kit.colors.panel)
        .stroke(egui::Stroke::new(tokens.size.stroke, kit.colors.edge))
        .corner_radius(tokens.radius.r1)
        .inner_margin(tokens.space.s2);
    let mut chosen = None;
    egui::Popup::from_toggle_button_response(button)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .frame(list)
        .gap(tokens.space.s1)
        .show(|ui| {
            ui.add(Segmented::new("BANK", &mut bank, &banks));
            ui.add_space(tokens.space.s2);
            egui::Grid::new(bank_id.with("pads"))
                .spacing(egui::vec2(tokens.space.s1, tokens.space.s1))
                .show(ui, |ui| {
                    for index in 0..16 {
                        let target = pad_of(bank, index);
                        let name = pad_name(target);
                        if ui.add(Button::new(&name).enabled(target != pad)).clicked() {
                            chosen = Some(target);
                            ui.close();
                        }
                        if index % 4 == 3 {
                            ui.end_row();
                        }
                    }
                });
        });
    ui.data_mut(|data| data.insert_temp(bank_id, bank));
    chosen
}

/// A Chop's length as the Selected Chop panel shows it, to the millisecond: `ms` under
/// 1 s, then `s`.
fn format_duration(seconds: f64) -> String {
    if seconds < 1.0 {
        format!("{:.0} ms", seconds * 1000.0)
    } else {
        format!("{seconds:.3} s")
    }
}

/// `n` with its digits in groups of three, `611 226`.
fn group_digits(n: u64) -> String {
    let digits = n.to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(' ');
        }
        grouped.push(digit);
    }
    grouped
}
