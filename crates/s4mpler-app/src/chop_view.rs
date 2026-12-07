//! The Chop View (`design/screens/m1/chop-view.png`): the Chop Strip, the Overview and
//! the Zoom of the shown Source, and the compact Pads of the current Bank.

use eframe::egui;
use s4mpler_media::PeakPyramid;
use s4mpler_project::{PadId, Project, Source, SourceFrames};
use s4mpler_ui::{
    ChopMark, ChopStrip, ChopStripEntry, Overview, OverviewState, PadSize, Waveform, Zoom,
    ZoomState, active_kit, tokens,
};

use crate::audio::PadCommand;
use crate::import::format_time;
use crate::pad_area::{PadArea, format_length, pad_name, position};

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
    fn length(&self) -> u64 {
        self.audio.frames()
    }

    fn peaks(&self, start: f64, end: f64, columns: &mut [[f32; 2]]) {
        self.peaks.peaks(self.audio, start, end, columns);
    }
}

/// What the user did in the Chop View this frame.
#[derive(Default)]
pub(crate) struct ChopViewInput {
    /// The playhead was set here.
    pub playhead: Option<SourceFrames>,
    /// A Chop Strip entry selected the Chop of this Pad.
    pub select: Option<PadId>,
    /// What the engine has to do for the Pads.
    pub commands: Vec<PadCommand>,
}

/// The state the Chop View shows.
pub(crate) struct ChopViewState<'a> {
    pub project: &'a Project,
    pub shown: Option<ShownSource<'a>>,
    pub playhead: SourceFrames,
    pub playing: bool,
}

/// The Chops of `source` in Source order, with their Pads, as the waveform views mark
/// them, with the Chop of `selected` marked selected.
fn chops_of(project: &Project, source: &Source, selected: PadId) -> Vec<(PadId, ChopMark)> {
    let mut chops: Vec<(PadId, ChopMark)> = PadId::all()
        .filter_map(|pad| {
            let chop = project.pad(pad).chop?;
            let mark = ChopMark {
                pad: pad_name(pad),
                position: position(usize::from(pad.number() - 1)),
                start: chop.start.0,
                end: chop.end.0,
                selected: pad == selected,
            };
            (chop.source == source.id).then_some((pad, mark))
        })
        .collect();
    chops.sort_by_key(|(_, chop)| (chop.start, chop.end));
    chops
}

/// The frames the Zoom shows: the selected Chop with one Chop-length of margin on each
/// side, within the Source; the whole Source when no Chop of it is selected.
fn zoom_range(chops: &[ChopMark], length: u64) -> [u64; 2] {
    chops
        .iter()
        .find(|chop| chop.selected)
        .map_or([0, length], |chop| {
            let margin = chop.end - chop.start;
            [
                chop.start.saturating_sub(margin),
                (chop.end + margin).min(length),
            ]
        })
}

/// A section label in capitals on the left and a value on the right, above a panel.
fn heading(ui: &mut egui::Ui, label: egui::text::LayoutJob, right: &str) {
    let kit = active_kit(ui.ctx());
    let tokens = tokens();
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(tokens.text.label.job(right, kit.colors.text_4));
        });
    });
    ui.add_space(tokens.space.s2);
}

/// Draws the Chop View into `ui`, with `pad_area`'s compact Pads under the Zoom.
pub(crate) fn show(
    ui: &mut egui::Ui,
    state: &ChopViewState<'_>,
    pad_area: &mut PadArea,
) -> ChopViewInput {
    let kit = active_kit(ui.ctx());
    let tokens = tokens();
    let mut input = ChopViewInput::default();
    let selected = pad_area.selected();

    match &state.shown {
        None => {
            ui.label(tokens.text.body.job(
                "No Source shown · import one with File > Import or drop files on the window",
                kit.colors.text_4,
            ));
            ui.add_space(tokens.space.s6);
        }
        Some(shown) => {
            let source = shown.source;
            let rate = source.sample_rate;
            let length = source.length.0;
            let waveform = shown.waveform.as_ref().map(|w| w as &dyn Waveform);
            let (pads, chops): (Vec<PadId>, Vec<ChopMark>) =
                chops_of(state.project, source, selected)
                    .into_iter()
                    .unzip();
            let playhead = state.playhead.0;

            let count = match chops.len() {
                1 => "1 CHOP".to_owned(),
                n => format!("{n} CHOPS"),
            };
            heading(
                ui,
                tokens.text.label.job("CHOP STRIP", kit.colors.text_4),
                &count,
            );
            let entries: Vec<ChopStripEntry> = chops
                .iter()
                .map(|chop| ChopStripEntry {
                    length: format_length((chop.end - chop.start) as f64 / f64::from(rate)),
                    playhead: state.playing.then_some(playhead),
                    chop: chop.clone(),
                })
                .collect();
            if let Some(index) =
                ChopStrip::new(&entries, waveform, "No Chops of this Source").show(ui)
            {
                input.select = Some(pads[index]);
            }
            ui.add_space(tokens.space.s4);

            let mut label = tokens.text.label.job("OVERVIEW · ", kit.colors.text_4);
            label.append(
                &source.file_name,
                0.0,
                tokens.text.body.format(kit.colors.text),
            );
            let span = format!("0:00.000 — {}", format_time(length, rate));
            heading(ui, label, &span);
            let zoom = zoom_range(&chops, length);
            let overview = OverviewState {
                length,
                chops: chops.clone(),
                zoom: Some(zoom),
                playhead: Some(playhead),
            };
            if let Some(frame) = Overview::new(&overview, waveform).show(ui).clicked_frame {
                input.playhead = Some(SourceFrames(frame));
            }
            ui.add_space(tokens.space.s4);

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
            heading(ui, label, "");
            let zoom = ZoomState {
                start: zoom[0],
                end: zoom[1],
                sample_rate: rate,
                chops,
                playhead: Some(playhead),
            };
            if let Some(frame) = Zoom::new(&zoom, waveform).show(ui).clicked_frame {
                input.playhead = Some(SourceFrames(frame));
            }
            ui.add_space(tokens.space.s6);
        }
    }

    // The compact Pads take the left third; the Selected Chop panel (#35) the rest.
    let width = (ui.available_width() - tokens.space.s6) / 3.0;
    ui.allocate_ui(egui::vec2(width, ui.available_height()), |ui| {
        input.commands = pad_area.show(ui, state.project, PadSize::Compact);
    });
    input
}
