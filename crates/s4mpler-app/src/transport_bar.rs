//! The Play View's transport bar (`design/screens/m2/play-view.png`): Play of the current
//! Pattern, Stop of what plays, Overdub, Position, Project Tempo, the Metronome with its volume,
//! and Quantize.

use eframe::egui;
use s4mpler_engine::{Metronome, TickCount};
use s4mpler_project::{Edit, Pattern, ProjectTempo, Quantize, Volume};
use s4mpler_ui::{Button, Choice, Glyph, GridTick, LedToggle, Readout, Segmented, Unit};

use crate::engine_mapping::{engine_pattern, engine_tempo};
use crate::right_panel::grid_steps;
use crate::{App, PLAYHEAD_REFRESH, VOLUME_FLOOR};

/// Position at the start of a Pattern, which it also shows while stopped.
const START: &str = "1.1.1";

/// What the transport bar sets in the Project.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TransportSettings {
    pub(crate) tempo: ProjectTempo,
    metronome_volume: Volume,
}

impl App {
    /// The transport's settings as they show and play: the Project's, or those of a Readout
    /// being dragged.
    pub(crate) fn transport_settings(&self) -> TransportSettings {
        let project = self.project.project();
        self.transport_draft.unwrap_or(TransportSettings {
            tempo: project.tempo(),
            metronome_volume: project.metronome_volume(),
        })
    }

    /// Whether the Readout dragged in the transport bar, if any, has another value than the
    /// Project.
    pub(crate) fn transport_drag_changes_project(&self) -> bool {
        let project = self.project.project();
        self.transport_draft.is_some_and(|settings| {
            settings.tempo != project.tempo()
                || settings.metronome_volume != project.metronome_volume()
        })
    }

    /// Sets what `settings` changes in the Project, each setting as one undoable edit.
    fn edit_transport_settings(&mut self, settings: TransportSettings) {
        let project = self.project.project();
        let tempo =
            (settings.tempo != project.tempo()).then_some(Edit::SetProjectTempo(settings.tempo));
        let volume = (settings.metronome_volume != project.metronome_volume())
            .then_some(Edit::SetMetronomeVolume(settings.metronome_volume));
        for edit in tempo.into_iter().chain(volume) {
            self.edit(edit)
                .expect("every Project takes a Project Tempo and a Metronome volume");
        }
    }

    /// Makes the value of a Readout dragged in the transport bar, if any, an edit.
    pub(crate) fn end_transport_drag(&mut self) {
        if let Some(settings) = self.transport_draft.take() {
            self.edit_transport_settings(settings);
        }
    }

    /// Makes the engine follow the Project Tempo and the Metronome as the transport bar shows
    /// them, after any edit, undo, drag or restart of audio. Called every frame.
    pub(crate) fn play_transport_settings(&mut self) {
        let settings = self.transport_settings();
        self.audio.set_tempo(engine_tempo(settings.tempo));
        self.audio.set_metronome(Metronome {
            on: self.metronome,
            volume: settings.metronome_volume.decibels(),
        });
    }

    /// Space in the Play View: plays the current Pattern in a loop, or stops what plays, the
    /// Song included.
    pub(crate) fn toggle_playback(&mut self) {
        if self.audio.plays() {
            self.record_held_presses();
            self.audio.stop_playback();
            self.play_patterns();
            self.follow_song();
            return;
        }
        self.start_pattern(false);
    }

    /// Plays the current Pattern in a loop, after a Count-in when `count_in`.
    pub(crate) fn start_pattern(&mut self, count_in: bool) {
        // Before the Pattern, so the Metronome is right from its first beat.
        self.play_transport_settings();
        let pattern = self.current_pattern().clone();
        let tempo = engine_tempo(self.transport_settings().tempo);
        if count_in {
            self.audio.count_in_pattern(engine_pattern(&pattern), tempo);
        } else {
            self.audio.play_pattern(engine_pattern(&pattern), tempo);
        }
        if self.audio.pattern_plays() {
            self.patterns.start(pattern);
        }
    }

    /// The Pattern whose pass sounds, alone or in the Song, or whose Count-in does, as the
    /// engine plays it.
    fn sounding(&self) -> Option<&Pattern> {
        self.patterns.sounding().or_else(|| self.song.sounding())
    }

    /// Where the playhead is in the pass that sounds, alone or in the Song; `None` while
    /// neither a Pattern nor the Song plays, and during the Count-in.
    pub(crate) fn playhead_tick(&self) -> Option<GridTick> {
        self.playhead_in(self.sounding()?)
    }

    /// Where the playhead is in the pass that sounds, one of `pattern`.
    fn playhead_in(&self, pattern: &Pattern) -> Option<GridTick> {
        let length = pattern.length();
        let time = self.audio.pattern_position(TickCount(length.0))?;
        // Whole ticks: bars, beats and Steps start on them.
        Some(GridTick(time.0 as u32))
    }

    /// The playhead as bar.beat.Step of the Pattern whose pass sounds, alone or in the Song, or
    /// the beats left of the Count-in, the one that sounds included.
    fn position(&self) -> String {
        if let Some(time) = self.audio.count_in_time()
            && let Some(pattern) = self.patterns.sounding()
        {
            let (bar, beat) = (pattern.time_signature.bar(), pattern.time_signature.beat());
            let left = (-time.0 / f64::from(beat.0)).ceil();
            return format!("COUNT-IN {}", left.clamp(1.0, f64::from(bar.0 / beat.0)));
        }
        self.sounding()
            .and_then(|pattern| {
                let tick = self.playhead_in(pattern)?;
                Some(grid_steps(pattern, self.quantize).position(tick))
            })
            .unwrap_or_else(|| START.to_owned())
    }

    /// Draws the transport bar and does what the user asks of it.
    pub(crate) fn transport_bar(&mut self, ui: &mut egui::Ui) {
        let kit = s4mpler_ui::active_kit(ui.ctx());
        let tokens = s4mpler_ui::tokens();
        let component = &tokens.component;
        let playing = self.audio.plays();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = tokens.space.s2;
            let between_groups = tokens.space.s4 - tokens.space.s2;
            let label = |ui: &mut egui::Ui, text| {
                ui.label(tokens.text.label.job(text, kit.colors.text_4));
            };
            let readout = |ui: &mut egui::Ui, width, readout: Readout<'_>| {
                ui.add_sized([width, tokens.size.control_h], readout)
            };

            let play = if playing {
                Button::new("STOP").glyph(Glyph::Stop)
            } else {
                Button::new("PLAY").glyph(Glyph::Play)
            };
            let play = play
                .shortcut("Space")
                .live(playing)
                .min_width(component.transport_play_w);
            if ui.add(play).clicked() {
                self.toggle_playback();
            }
            ui.add_space(tokens.space.s1 - tokens.space.s2);
            let mut overdub = self.overdub_on();
            let toggle = LedToggle::new(&mut overdub, "OVERDUB").shortcut("Return");
            if ui.add(toggle).clicked() {
                self.toggle_overdub();
            }

            ui.add_space(between_groups);
            label(ui, "POSITION");
            // Asked again: Play, Stop or Overdub may just have been clicked.
            let playing = self.audio.plays();
            let position = Readout::new("Position", self.position()).live(playing);
            readout(ui, component.transport_position_w, position);
            if playing {
                ui.ctx().request_repaint_after(PLAYHEAD_REFRESH);
            }

            let shown = self.transport_settings();
            let mut settings = shown;
            ui.add_space(between_groups);
            label(ui, "TEMPO");
            let in_bpm = |tempo: ProjectTempo| f32::from(tempo.tenths()) / 10.0;
            let mut bpm = in_bpm(shown.tempo);
            let range = in_bpm(ProjectTempo::MIN)..=in_bpm(ProjectTempo::MAX);
            let tempo = Readout::editable("Tempo", &mut bpm, Unit::Bpm, range)
                .adjustable(in_bpm(ProjectTempo::default()), 1.0);
            let tempo = readout(ui, component.transport_tempo_w, tempo);
            settings.tempo =
                ProjectTempo::from_tenths((bpm * 10.0).round() as u16).unwrap_or(shown.tempo);

            ui.add_space(between_groups);
            ui.add(LedToggle::new(&mut self.metronome, "METRONOME").shortcut("M"));
            let mut decibels = shown.metronome_volume.decibels();
            let range = f32::NEG_INFINITY..=Volume::MAX.decibels();
            let volume =
                Readout::editable("Metronome volume", &mut decibels, Unit::Decibels, range)
                    .adjustable(Volume::default().decibels(), 1.0)
                    .silent_below(VOLUME_FLOOR);
            let volume = readout(ui, component.transport_volume_w, volume);
            settings.metronome_volume = Volume::new(decibels).unwrap_or(shown.metronome_volume);

            if tempo.dragged() || volume.dragged() {
                self.transport_draft = Some(settings);
            } else if settings != shown {
                self.transport_draft = None;
                self.edit_transport_settings(settings);
            }

            ui.add_space(between_groups);
            label(ui, "QUANTIZE");
            let choices = [
                Choice::new(Quantize::Off, "OFF"),
                Choice::number(Quantize::Quarter, "1/4"),
                Choice::number(Quantize::Eighth, "1/8"),
                Choice::number(Quantize::Sixteenth, "1/16"),
                Choice::number(Quantize::ThirtySecond, "1/32"),
                Choice::number(Quantize::EighthTriplet, "1/8T"),
                Choice::number(Quantize::SixteenthTriplet, "1/16T"),
            ];
            ui.add(Segmented::new("Quantize", &mut self.quantize, &choices));
        });
    }
}
