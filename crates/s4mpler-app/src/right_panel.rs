//! The right panel of the Play View (`design/screens/m2/play-view.png`): the Grid of the
//! current Pattern or the Pad Settings of the selected Pad, as its tabs or `G` choose.

use eframe::egui::{self, Stroke};
use s4mpler_project::{
    Bank, Bars, Edit, Hit, PadId, Pattern, PatternId, Quantize, Swing, SwingAmount,
    SwingResolution, Ticks, TimeSignature, TriggerMode, Velocity,
};
use s4mpler_ui::{
    Choice, GestureLegend, Grid, GridEdit, GridHit, GridRow, GridState, GridSteps, GridTick,
    HitChange, HitValue, KeyCap, LaneHit, Readout, Segmented, Unit, VelocityLane,
};

use crate::App;
use crate::pad_area::{bank_name, key_label, pad_name, pad_of, pad_position};
use crate::pattern_list::numbered;

/// Pads, and so rows of the Grid, in a Bank.
const BANK_PADS: usize = 16;

/// What the legend under the Grid says.
const GRID_GESTURES: [(&str, &str); 5] = [
    ("CLICK STEP", "ADD OR REMOVE HIT"),
    ("DRAG HIT ↕", "VELOCITY"),
    ("DRAG HIT'S RIGHT EDGE", "LENGTH (GATE)"),
    ("⇧", "FINE"),
    ("CLICK ROW", "SELECT PAD"),
];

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

/// A Hit's new velocity or length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct HitDraft {
    pattern: PatternId,
    pad: PadId,
    tick: Ticks,
    value: HitValue,
}

/// `hit` with `value` as its velocity or its length.
fn with_value(hit: Hit, value: HitValue) -> Hit {
    match value {
        HitValue::Velocity(velocity) => Hit {
            velocity: Velocity::new(velocity).unwrap_or(hit.velocity),
            ..hit
        },
        HitValue::Length(length) => Hit {
            length: Ticks(length.0),
            ..hit
        },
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
                            numbered(self.current_pattern_index()),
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
                    self.grid(ui);
                    // A low window has no room for its two lines over the Song strip.
                    let lines = 2.0 * tokens.text.label.line_height + tokens.space.s1;
                    if ui.available_height() >= lines {
                        ui.add(GestureLegend::new(&GRID_GESTURES));
                    }
                }
                RightPanel::PadSettings => self.pad_settings(ui),
            }
        });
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
            .edit(edit)
            .expect("the Grid asks only for what the current Pattern takes");
        let number = numbered(self.current_pattern_index());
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

    /// Makes the velocity or the length of the Hit dragged in the Grid, if any, an edit.
    pub(crate) fn end_hit_drag(&mut self) {
        if let Some(draft) = self.hit_draft.take() {
            self.set_hit(draft);
        }
    }

    /// Gives a Hit its new velocity or length as one undoable edit, unless it has it or is
    /// gone.
    fn set_hit(&mut self, draft: HitDraft) {
        if let Some(edit) = self.hit_edit(draft) {
            self.edit(edit)
                .expect("the Hit exists, and no Pattern is longer than a Hit may be");
        }
    }

    /// The edit that gives a Hit its new velocity or length; `None` when it has it or is gone.
    pub(crate) fn hit_edit(&self, draft: HitDraft) -> Option<Edit> {
        let HitDraft {
            pattern, pad, tick, ..
        } = draft;
        let before = self.project.project().pattern(pattern)?;
        let mut hits = before.hits.iter();
        let &stored = hits.find(|hit| (hit.pad, hit.tick) == (pad, tick))?;
        let hit = with_value(stored, draft.value);
        // Overdub may record a Hit longer than that: the Grid shows and drags it cut there.
        let room = Ticks(before.length().0 - tick.0);
        if hit == stored || hit.length == stored.length.min(room) && hit.velocity == stored.velocity
        {
            return None;
        }
        Some(match draft.value {
            HitValue::Velocity(_) => Edit::SetHitVelocity {
                pattern,
                pad,
                tick,
                velocity: hit.velocity,
            },
            HitValue::Length(_) => Edit::SetHitLength {
                pattern,
                pad,
                tick,
                // The Pattern may have got shorter during the drag.
                length: hit.length.min(room),
            },
        })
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
            if readout.dragged() {
                self.swing_draft = Some((pattern, swing));
            } else if swing != shown_swing {
                self.swing_draft = None;
                self.set_swing(pattern, swing);
            }
        });
    }

    /// The Grid of the current Pattern, with the Pads of the shown Bank.
    fn grid(&mut self, ui: &mut egui::Ui) {
        let project = self.project.project();
        let pattern = self.current_pattern();
        let steps = grid_steps(pattern, self.quantize);
        let selected = self.pad_area.selected();
        let bank = self.pad_area.bank();
        let pads: Vec<PadId> = (0..BANK_PADS).map(|index| pad_of(bank, index)).collect();
        let rows = pads
            .iter()
            .map(|&pad| GridRow {
                pad: pad_name(pad),
                key: key_label(pad).to_owned(),
                position: pad_position(pad),
                filled: project.pad(pad).chop.is_some(),
                selected: pad == selected,
            })
            .collect();
        // As dragged, until the drag ends.
        let shown: Vec<Hit> = pattern
            .hits
            .iter()
            .map(|&hit| match self.hit_draft {
                Some(draft)
                    if (draft.pattern, draft.pad, draft.tick)
                        == (pattern.id, hit.pad, hit.tick) =>
                {
                    with_value(hit, draft.value)
                }
                _ => hit,
            })
            .collect();
        let hits = shown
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
        // The pass that sounds may be longer than the Pattern since an edit, or be one of a
        // Pattern deleted since.
        let playhead = self
            .playhead_tick()
            .filter(|_| self.patterns.sounding_in_list() == Some(pattern.id))
            .filter(|&tick| tick < steps.length);
        let state = GridState {
            steps,
            rows,
            hits,
            playhead,
            lane: Some(VelocityLane {
                pad: pad_name(selected),
                position: pad_position(selected),
                hits: shown
                    .iter()
                    .filter(|hit| hit.pad == selected)
                    .map(|hit| LaneHit {
                        tick: GridTick(hit.tick.0),
                        velocity: hit.velocity.get(),
                    })
                    .collect(),
                default: Velocity::default().get(),
            }),
        };
        let pattern = pattern.id;
        let changed = |change: HitChange| HitDraft {
            pattern,
            pad: change.row.map_or(selected, |row| pads[row]),
            tick: Ticks(change.tick.0),
            value: change.value,
        };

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
            Some(GridEdit::Change(change)) => self.set_hit(changed(change)),
            None => {}
        }
        if let Some(drag) = response.drag {
            // The Hit the drag began on, whatever Pattern, Bank or Pad a key chose since.
            let draft = HitDraft {
                value: drag.value,
                ..self.hit_draft.unwrap_or_else(|| changed(drag))
            };
            if self.hit_draft != Some(draft) {
                self.hit_draft = Some(draft);
                ui.ctx().request_repaint();
            }
        }
        if response.selected.is_some() || response.edit.is_some() {
            // The Pads and the Grid were drawn as before.
            ui.ctx().request_repaint();
        }
    }
}
