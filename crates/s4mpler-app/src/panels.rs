//! The toolbar, the Sources list and the Pad Settings panel of the main window.

use eframe::egui;
use s4mpler_ui::{Button, Choice, Glyph, KeyCap, Readout, Segmented, SourceItem, SourceItemState};

use crate::{App, Transport, View, import, pad_settings};

impl App {
    /// The Pad Settings panel of the selected Pad, right of the Pad area: an edit takes
    /// effect from the engine's next buffer; a dragged Fader's value is one edit when
    /// the drag ends.
    pub(crate) fn pad_settings(&mut self, ui: &mut egui::Ui) {
        let pad = self.pad_area.selected();
        let project = self.project.project();
        let content = project.pad(pad).clone();
        let source = content
            .chop
            .and_then(|chop| project.source(chop.source))
            .map(|source| source.file_name.clone());
        let shown = match self.draft {
            Some((draft_pad, settings)) if draft_pad == pad => settings,
            _ => content.settings,
        };
        let mut settings = shown;
        let interaction = pad_settings::show(
            ui,
            pad,
            &content,
            self.pad_area.chop_length(pad),
            source.as_deref(),
            &mut settings,
        );
        if settings != shown {
            if interaction.dragging {
                self.draft = Some((pad, settings));
                self.play_settings(pad, &settings);
            } else {
                self.draft = None;
                self.edit_pad_settings(pad, settings);
            }
        }
        if interaction.drag_stopped
            && let Some((pad, settings)) = self.draft.take()
        {
            self.edit_pad_settings(pad, settings);
        }
    }

    /// The toolbar: the wordmark, the view switch and, in the Chop View, the transport,
    /// the playhead's time, Tap Chop and Snap.
    pub(crate) fn toolbar(&mut self, ui: &mut egui::Ui) {
        let kit = s4mpler_ui::active_kit(ui.ctx());
        let tokens = s4mpler_ui::tokens();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = tokens.space.s2;
            ui.label(tokens.text.label_strong.job("S4MPLER", kit.colors.text));
            ui.add_space(tokens.space.s4);
            let views = [
                Choice::new(View::Chop, "CHOP"),
                Choice::new(View::Play, "PLAY"),
            ];
            ui.add(Segmented::new("View", &mut self.view, &views));
            ui.add(KeyCap::new("Tab"));
            if self.view != View::Chop {
                return;
            }
            let Some(source) = self
                .shown_source
                .and_then(|id| self.project.project().source(id))
            else {
                return;
            };
            let length = format!(
                " / {}",
                import::format_time(source.length.0, source.sample_rate)
            );
            let time = import::format_time(self.playhead.0, source.sample_rate);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let snap = ui
                    .add(Button::new("SNAP").latched(self.snap))
                    .on_hover_text(
                        "Snap to zero crossing · moves edges to the nearest zero crossing \
                         within 5 ms",
                    );
                if snap.clicked() {
                    self.snap = !self.snap;
                }
                let playing = self.transport == Transport::Playing;
                let tap = Button::new("TAP CHOP").shortcut("T").enabled(playing);
                if ui.add(tap).clicked() {
                    self.tap();
                }
                // As wide as its text, so it sits at the right of the toolbar.
                let shown = tokens
                    .text
                    .value
                    .job(&format!("{time}{length}"), kit.colors.text);
                let width = ui.fonts_mut(|fonts| fonts.layout_job(shown)).size().x;
                let size = egui::vec2(width + 2.0 * tokens.space.s2, tokens.size.control_h);
                ui.add_sized(size, Readout::new("Playhead", time).suffix(length));
                let button = if playing {
                    Button::icon("Stop", Glyph::Stop)
                } else {
                    Button::icon("Play", Glyph::Play)
                };
                if ui.add(button.shortcut("Space").live(playing)).clicked() {
                    self.toggle_source();
                }
            });
        });
    }

    /// The Sources list on the left (`design/screens/m1/chop-view.png`): every Source of
    /// the Project, a click shows one, then the messages of the last import.
    pub(crate) fn source_list(&mut self, ui: &mut egui::Ui) {
        let kit = s4mpler_ui::active_kit(ui.ctx());
        let tokens = s4mpler_ui::tokens();
        ui.label(tokens.text.label.job("SOURCES", kit.colors.text_4));
        ui.add_space(tokens.space.s3);
        let project = self.project.project();
        let mut clicked = None;
        for source in project.sources() {
            let chops = s4mpler_project::PadId::all()
                .filter(|&pad| {
                    project
                        .pad(pad)
                        .chop
                        .is_some_and(|chop| chop.source == source.id)
                })
                .count();
            let channels = match source.channels {
                s4mpler_project::Channels::Mono => "mono",
                s4mpler_project::Channels::Stereo => "stereo",
            };
            let missing = self.missing.get(&source.id);
            let state = SourceItemState {
                name: source.file_name.clone(),
                details: missing
                    .map(|missing| missing.details().to_owned())
                    .unwrap_or_else(|| {
                        format!(
                            "{} · {} · {channels} · {chops} {}",
                            import::format_minutes(source.length.0, source.sample_rate),
                            import::format_rate(source.sample_rate),
                            if chops == 1 { "Chop" } else { "Chops" },
                        )
                    }),
                shown: self.shown_source == Some(source.id),
                missing: missing.is_some(),
            };
            if ui.add(SourceItem::new(&state)).clicked() {
                clicked = Some(source.id);
            }
        }
        for message in self
            .project_messages
            .iter()
            .chain(&self.import_messages)
            .chain(&self.chop_message)
        {
            ui.add_space(tokens.space.s3);
            ui.label(tokens.text.body.job(message, kit.colors.danger));
        }
        if let Some(id) = clicked {
            self.show_source(id);
        }
    }
}
