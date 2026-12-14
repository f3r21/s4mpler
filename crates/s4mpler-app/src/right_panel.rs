//! The right panel of the Play View (`design/screens/m2/play-view.png`): the Grid of the
//! current Pattern or the Pad Settings of the selected Pad, as its tabs or `G` choose.

use eframe::egui::{self, Stroke};
use s4mpler_project::{
    Bank, Bars, Edit, Hit, PadId, Pattern, PatternId, Quantize, Swing, SwingAmount,
    SwingResolution, Ticks, TimeSignature, TriggerMode, Velocity,
};
use s4mpler_ui::{
    Choice, Grid, GridEdit, GridHit, GridRow, GridState, GridSteps, GridTick, KeyCap, Readout,
    Segmented, Unit,
};

use crate::App;
use crate::pad_area::{bank_name, key_label, pad_name, pad_of, pad_position};

/// Pads, and so rows of the Grid, in a Bank.
const BANK_PADS: usize = 16;

/// What the right panel shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RightPanel {
    Grid,
    PadSettings,
}

impl RightPanel {
    /// The one that `G` switches to.
    pub(crate) fn other(self) -> Self {
        match self {
            Self::Grid => Self::PadSettings,
            Self::PadSettings => Self::Grid,
        }
    }
}

/// How the Grid divides `pattern`, with the Steps of `quantize`, or sixteenths while it is off.
pub(crate) fn grid_steps(pattern: &Pattern, quantize: Quantize) -> GridSteps {
    let ticks = |Ticks(ticks)| GridTick(ticks);
    let step = quantize.step().or(Quantize::Sixteenth.step());
    GridSteps {
        length: ticks(pattern.length()),
        bar: ticks(pattern.time_signature.bar()),
        beat: ticks(pattern.time_signature.beat()),
        step: ticks(step.expect("1/16 has Steps")),
    }
}

impl App {
    /// Draws the right panel and does what the user asks of it.
    pub(crate) fn right_panel(&mut self, ui: &mut egui::Ui) {
        let kit = s4mpler_ui::active_kit(ui.ctx());
        let tokens = s4mpler_ui::tokens();
        let frame = egui::Frame::new()
            .fill(kit.colors.panel)
            .stroke(Stroke::new(tokens.size.stroke, kit.colors.line))
            .corner_radius(tokens.radius.r1)
            .inner_margin(tokens.space.s4);
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = egui::Vec2::splat(tokens.space.s2);
            ui.horizontal(|ui| {
                let tabs = [
                    Choice::new(RightPanel::Grid, "GRID"),
                    Choice::new(RightPanel::PadSettings, "PAD SETTINGS"),
                ];
                ui.add(Segmented::new("Right panel", &mut self.right_panel, &tabs));
                ui.add(KeyCap::new("G"));
                ui.add_space(tokens.space.s2);
                match self.right_panel {
                    RightPanel::Grid => {
                        let title = format!(
                            "{} · {} · Bank {}",
                            self.current_pattern_number(),
                            self.current_pattern().name,
                            bank_name(self.pad_area.bank()),
                        );
                        let title = tokens.text.body.job(&title, kit.colors.text);
                        ui.add(egui::Label::new(title).truncate());
                    }
                    RightPanel::PadSettings => self.pad_settings_header(ui),
                }
            });
            match self.right_panel {
                RightPanel::Grid => {
                    self.pattern_settings(ui);
                    ui.add_space(tokens.space.s1);
                    self.grid(ui);
                }
                RightPanel::PadSettings => self.pad_settings(ui),
            }
        });
    }

    /// The current Pattern as messages name it, by its place in the list, e.g. `Pattern 01`.
    fn current_pattern_number(&self) -> String {
        format!("Pattern {:02}", self.current_pattern_index() + 1)
    }

    /// The Banks whose Pads have Hits in the current Pattern (M2-AC-22).
    pub(crate) fn banks_with_hits(&self) -> Vec<Bank> {
        let hits = &self.current_pattern().hits;
        Bank::ALL
            .into_iter()
            .filter(|&bank| hits.iter().any(|hit| hit.pad.bank() == bank))
            .collect()
    }

    /// Makes `edit`, of the current Pattern, one undoable edit, and says how many Hits it
    /// removed past the Pattern's new end (M2-AC-16). [`App::play_patterns`] gives the engine
    /// the result.
    fn edit_pattern(&mut self, edit: Edit) {
        let applied = self
            .project
            .apply(edit)
            .expect("the Grid asks only for what the current Pattern takes");
        // It may tell of an edit that ⌘Z does not undo next any more.
        self.status_message = None;
        let number = self.current_pattern_number();
        match applied.hits_past_end {
            0 => {}
            1 => self.say(format!(
                "{number}: 1 Hit past the new end removed. ⌘Z restores it."
            )),
            hits => self.say(format!(
                "{number}: {hits} Hits past the new end removed. ⌘Z restores them."
            )),
        }
    }

    /// Makes the Swing dragged above the Grid, if any, an edit.
    pub(crate) fn end_swing_drag(&mut self) {
        if let Some((pattern, swing)) = self.swing_draft.take() {
            self.set_swing(pattern, swing);
        }
    }

    fn set_swing(&mut self, pattern: PatternId, swing: Swing) {
        let before = self.project.project().pattern(pattern);
        if before.is_some_and(|before| before.swing != swing) {
            self.edit_pattern(Edit::SetSwing { pattern, swing });
        }
    }

    /// Bars, Time Signature and Swing of the current Pattern.
    fn pattern_settings(&mut self, ui: &mut egui::Ui) {
        let kit = s4mpler_ui::active_kit(ui.ctx());
        let tokens = s4mpler_ui::tokens();
        let label = |ui: &mut egui::Ui, text| {
            ui.label(tokens.text.label.job(text, kit.colors.text_4));
        };
        let between_groups = tokens.space.s4 - tokens.space.s2;
        let shown = self.current_pattern();
        let (pattern, shown_bars) = (shown.id, shown.bars);
        let shown_signature = shown.time_signature;
        let shown_swing = match self.swing_draft {
            Some((dragged, swing)) if dragged == pattern => swing,
            _ => shown.swing,
        };
        ui.horizontal(|ui| {
            label(ui, "BARS");
            let choices: Vec<Choice<u8>> = (Bars::MIN.get()..=Bars::MAX.get())
                .map(|bars| Choice::number(bars, bars.to_string()))
                .collect();
            let mut bars = shown_bars.get();
            ui.add(Segmented::new("Bars", &mut bars, &choices));
            if bars != shown_bars.get()
                && let Ok(bars) = Bars::new(bars)
            {
                self.edit_pattern(Edit::SetPatternBars { pattern, bars });
            }

            ui.add_space(between_groups);
            label(ui, "TIME SIG");
            let choices = [
                Choice::number(TimeSignature::ThreeFour, "3/4"),
                Choice::number(TimeSignature::FourFour, "4/4"),
                Choice::number(TimeSignature::FiveFour, "5/4"),
                Choice::number(TimeSignature::SixEight, "6/8"),
                Choice::number(TimeSignature::SevenEight, "7/8"),
            ];
            let mut time_signature = shown_signature;
            ui.add(Segmented::new(
                "Time Signature",
                &mut time_signature,
                &choices,
            ));
            if time_signature != shown_signature {
                self.edit_pattern(Edit::SetTimeSignature {
                    pattern,
                    time_signature,
                });
            }

            ui.add_space(between_groups);
            label(ui, "SWING");
            let mut swing = shown_swing;
            let mut percent = f32::from(shown_swing.amount.get());
            let range = f32::from(SwingAmount::MIN.get())..=f32::from(SwingAmount::MAX.get());
            let readout = Readout::editable("Swing", &mut percent, Unit::Percent, range)
                .adjustable(f32::from(SwingAmount::default().get()), 1.0);
            let size = [tokens.component.swing_w, tokens.size.control_h];
            let readout = ui.add_sized(size, readout);
            // Whole percent, where the Readout's finest step is a tenth.
            swing.amount = SwingAmount::new(percent.round() as u8).unwrap_or(swing.amount);
            let choices = [
                Choice::number(SwingResolution::Eighth, "1/8"),
                Choice::number(SwingResolution::Sixteenth, "1/16"),
            ];
            ui.add(Segmented::new(
                "Swing resolution",
                &mut swing.resolution,
                &choices,
            ));
            if swing != shown_swing {
                if readout.dragged() {
                    self.swing_draft = Some((pattern, swing));
                } else {
                    self.swing_draft = None;
                    self.set_swing(pattern, swing);
                }
            }
        });
    }

    /// The Grid of the current Pattern, with the Pads of the shown Bank.
    fn grid(&mut self, ui: &mut egui::Ui) {
        let project = self.project.project();
        let pattern = self.current_pattern();
        let steps = grid_steps(pattern, self.quantize);
        let bank = self.pad_area.bank();
        let pads: Vec<PadId> = (0..BANK_PADS).map(|index| pad_of(bank, index)).collect();
        let rows = pads
            .iter()
            .map(|&pad| GridRow {
                pad: pad_name(pad),
                key: key_label(pad).to_owned(),
                position: pad_position(pad),
                filled: project.pad(pad).chop.is_some(),
                selected: pad == self.pad_area.selected(),
            })
            .collect();
        let hits = pattern
            .hits
            .iter()
            .filter_map(|hit| {
                let row = pads.iter().position(|&pad| pad == hit.pad)?;
                let gate = project.pad(hit.pad).settings.trigger_mode == TriggerMode::Gate;
                Some(GridHit {
                    row,
                    tick: GridTick(hit.tick.0),
                    length: gate.then_some(GridTick(hit.length.0)),
                    velocity: hit.velocity.get(),
                })
            })
            .collect();
        // The pass that sounds may be longer than the Pattern since an edit.
        let playhead = self.playhead_tick().filter(|&tick| tick < steps.length);
        let state = GridState {
            steps,
            rows,
            hits,
            playhead,
        };
        let pattern = pattern.id;

        let response = Grid::new(&state).show(ui);
        if let Some(row) = response.selected {
            self.pad_area.select(pads[row]);
        }
        match response.edit {
            Some(GridEdit::Add { row, tick }) => self.edit_pattern(Edit::AddHit {
                pattern,
                hit: Hit {
                    tick: Ticks(tick.0),
                    pad: pads[row],
                    velocity: Velocity::default(),
                    length: Ticks(steps.step.0),
                },
            }),
            Some(GridEdit::Remove { row, tick }) => self.edit_pattern(Edit::RemoveHit {
                pattern,
                pad: pads[row],
                tick: Ticks(tick.0),
            }),
            None => {}
        }
        if response.selected.is_some() || response.edit.is_some() {
            // The Pads and the Grid were drawn as before.
            ui.ctx().request_repaint();
        }
    }
}
