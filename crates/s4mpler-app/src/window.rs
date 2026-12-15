//! The main window, frame by frame: the menu and key commands, the layout of the two
//! views, and what their input does.

use eframe::egui;
use s4mpler_project::{PadId, SourceFrames, SourceId};
use s4mpler_ui::PadSize;

use crate::chop_view::{self, ChopViewState, ShownSource, SourceWaveform};
use crate::menu::MenuCommand;
use crate::shortcuts::{CHOP_VIEW_KEYS, ChopKey, PLAY_VIEW_KEYS, PlayKey, UNDO, VIEW_KEYS};
use crate::{App, Transport, View, song_strip};

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Not in `ui`, which eframe skips while the window is minimized or covered: a
        // logout would wait for the answer until the window shows again.
        self.answer_termination_requests(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.audio.log_errors();
        self.audio.drop_released();
        self.convert_sources_to(self.audio.sample_rate());
        self.play_pad_changes_again();
        let ready: Vec<SourceId> = self
            .loaded
            .iter_mut()
            .filter_map(|(&id, loaded)| loaded.collect_peaks().then_some(id))
            .collect();
        if !ready.is_empty() {
            // The Pads of their Chops can draw their waveforms now.
            let project = self.project.project();
            let pads: Vec<PadId> = PadId::all()
                .filter(|&pad| {
                    project
                        .pad(pad)
                        .chop
                        .is_some_and(|chop| ready.contains(&chop.source))
                })
                .collect();
            self.show_pad_chops(|pad| pads.contains(&pad));
        }
        self.restore_untitled(&ctx);
        // A text field takes every key, its own undo included; a focused control takes
        // the arrows, and Space and Return if it can be pressed.
        let typing = ui.ctx().text_edit_focused();
        let control_focused = ui.ctx().memory(|memory| memory.focused().is_some());
        let focus_uses_press_keys = s4mpler_ui::focus_uses_press_keys(ui.ctx());
        let mut menu_commands: Vec<MenuCommand> = self.menu_commands.pending().collect();
        menu_commands.extend(ui.input_mut(key_commands));
        if !typing {
            menu_commands.extend(ui.input_mut(undo_keys));
        }
        if self.termination_question.is_some() {
            // Nothing else runs while the question is open on the window.
            menu_commands.clear();
        }
        self.follow_overdub();
        let dragging = self.drags_dropped_by_commands();
        for command in menu_commands {
            match command {
                MenuCommand::OpenSettings => self.open_settings(),
                MenuCommand::Import => {
                    let picked = (self.pick_sources)();
                    self.import(&picked);
                }
                MenuCommand::New => self.new_project(),
                MenuCommand::Open => self.open_project(),
                MenuCommand::Save => {
                    self.save_project();
                }
                MenuCommand::SaveAs => {
                    self.save_project_as();
                }
                MenuCommand::Quit => self.quit(&ctx),
                MenuCommand::Undo => self.undo_or_redo(false),
                MenuCommand::Redo => self.undo_or_redo(true),
                MenuCommand::ShowLog => self.show_log(),
                MenuCommand::Show(view) => {
                    if self.view != view {
                        // The focused control may go with the old view.
                        ctx.memory_mut(egui::Memory::stop_text_input);
                    }
                    self.view = view;
                }
            }
        }
        if dragging && !self.drags_dropped_by_commands() {
            // The command dropped the dragged value; the rest of the drag would set it again.
            ctx.stop_dragging();
        }
        if ctx.input(|input| input.viewport().close_requested()) && !self.quitting {
            if self.termination_question.is_none() && self.resolve_unsaved_changes() {
                self.start_quitting();
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
        }
        let dropped = ui.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .map(|file| file.path().to_owned())
                .collect::<Vec<_>>()
        });
        self.import(&dropped);
        self.keep_recovery_copy(ui.ctx());

        self.follow_playback(&ctx);
        self.play_patterns();
        self.follow_song();
        if !typing {
            // Before the keys of the transport: a Pad played together with Space still plays in
            // the pass that Space stops.
            for command in ui.input(|input| self.pad_area.handle_keys(input, !control_focused)) {
                self.play_pad(command);
            }
        }
        // After following playback, so a tap lands where the Source has played to.
        if self.view == View::Chop && !typing {
            for (key, _, _, action) in CHOP_VIEW_KEYS {
                if focus_uses_press_keys && matches!(key, egui::Key::Space | egui::Key::Enter) {
                    continue;
                }
                if ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key)) {
                    match action {
                        ChopKey::PlaySource => self.toggle_source(),
                        ChopKey::Tap => self.tap(),
                        ChopKey::MakeChop => self.make_chop(),
                    }
                }
            }
        }

        if self.view == View::Play && !typing {
            // A key held down acts once, also where it presses the focused control: its
            // repeats must not switch playback on and off.
            ui.input_mut(|input| {
                input.events.retain(|event| {
                    !matches!(event, egui::Event::Key { key, repeat: true, .. }
                        if PLAY_VIEW_KEYS.iter().any(|(own, ..)| own == key))
                });
            });
            for (key, _, _, action) in PLAY_VIEW_KEYS {
                if focus_uses_press_keys && matches!(key, egui::Key::Space | egui::Key::Enter) {
                    continue;
                }
                if ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key)) {
                    match action {
                        PlayKey::PlayPattern => self.toggle_playback(),
                        PlayKey::Overdub => self.toggle_overdub(),
                        PlayKey::Metronome => self.metronome = !self.metronome,
                        PlayKey::RightPanel => self.right_panel = self.right_panel.other(),
                    }
                }
            }
        }

        let mut commands = Vec::new();
        let kit = s4mpler_ui::active_kit(ui.ctx());
        let tokens = s4mpler_ui::tokens();
        let panel = egui::Frame::new()
            .fill(kit.colors.panel)
            .inner_margin(tokens.space.s4);
        // As tall as `design/screens/m1/chop-view.png`'s toolbar: a control and `space-2`
        // above and below it.
        let toolbar = panel.inner_margin(egui::vec2(tokens.space.s4, tokens.space.s2));
        egui::Panel::top("toolbar")
            .resizable(false)
            .frame(toolbar)
            .show(ui, |ui| self.toolbar(ui));
        if self.view == View::Play {
            egui::Panel::top("transport")
                .resizable(false)
                .frame(toolbar)
                .show(ui, |ui| self.transport_bar(ui));
        }
        let bar = egui::Frame::new()
            .fill(kit.colors.panel)
            .inner_margin(egui::vec2(tokens.space.s4, tokens.space.s2));
        egui::Panel::bottom("shortcuts")
            .resizable(false)
            .frame(bar)
            .show(ui, |ui| self.status_bar(ui));
        if self.view == View::Chop {
            egui::Panel::left("sources")
                .resizable(false)
                .exact_size(tokens.component.source_list_w)
                .frame(panel)
                .show(ui, |ui| self.source_list(ui));
        }
        let frame = egui::Frame::new()
            .fill(kit.colors.ground)
            .inner_margin(tokens.space.s4);
        let mut moved = None;
        egui::CentralPanel::default()
            .frame(frame)
            .show(ui, |ui| match self.view {
                View::Play => {
                    // The Pattern list on the left, then the Pads, then the Grid or the Pad
                    // Settings. The Song strip is under them, and drawn after them, so Tab
                    // visits it last.
                    let room = ui.available_rect_before_wrap();
                    let strip_top = room.bottom() - song_strip::height();
                    let above = room.with_max_y(strip_top - tokens.space.s4);
                    let list = tokens.component.pattern_list_w;
                    let width = tokens.component.pad_area_w;
                    let column = egui::Layout::top_down(egui::Align::LEFT);
                    let panels = egui::UiBuilder::new()
                        .max_rect(above)
                        .layout(egui::Layout::left_to_right(egui::Align::TOP));
                    ui.scope_builder(panels, |ui| {
                        let size = egui::vec2(list, ui.available_height());
                        ui.allocate_ui_with_layout(size, column, |ui| {
                            ui.set_width(list);
                            self.pattern_list(ui);
                        });
                        ui.add_space(tokens.space.s4 - ui.spacing().item_spacing.x);
                        let size = egui::vec2(width, ui.available_height());
                        ui.allocate_ui_with_layout(size, column, |ui| {
                            ui.set_width(width);
                            let marked = self.banks_with_hits();
                            self.pad_area.bank_buttons(ui, &marked);
                            let pads =
                                self.pad_area
                                    .show(ui, self.project.project(), PadSize::Large);
                            commands.extend(pads.commands);
                            moved = pads.moved;
                        });
                        ui.add_space(tokens.space.s4 - ui.spacing().item_spacing.x);
                        let size = ui.available_size();
                        ui.allocate_ui_with_layout(size, column, |ui| {
                            ui.set_width(size.x);
                            self.right_panel(ui);
                        });
                    });
                    let strip = egui::UiBuilder::new().max_rect(room.with_min_y(strip_top));
                    ui.scope_builder(strip, |ui| self.song_strip(ui));
                }
                View::Chop => {
                    let zoom_view = self.zoom_view();
                    let shown = self.shown_source.and_then(|id| {
                        let source = self.project.project().source(id)?;
                        let waveform = self.loaded.get(&id).and_then(|loaded| {
                            Some(SourceWaveform {
                                audio: &loaded.audio,
                                peaks: loaded.peaks.as_ref()?,
                            })
                        });
                        Some(ShownSource { source, waveform })
                    });
                    let state = ChopViewState {
                        project: self.project.project(),
                        shown,
                        playhead: self.playhead,
                        playing: self.transport == Transport::Playing,
                        range: self.range,
                        zoom: zoom_view.unwrap_or([SourceFrames(0); 2]),
                        dragged: self.dragged_chop,
                    };
                    let input = chop_view::show(ui, &state, &mut self.pad_area);
                    commands.extend(input.commands);
                    moved = input.moved;
                    if let Some(pad) = input.delete_chop {
                        self.delete_chop(pad);
                        ui.ctx().request_repaint();
                    }
                    if let Some(pad) = input.select {
                        self.pad_area.select(pad);
                        ui.ctx().request_repaint();
                    }
                    if let Some(range) = input.range {
                        self.range = Some(range);
                        ui.ctx().request_repaint();
                    }
                    if input.make_chop {
                        self.make_chop();
                        ui.ctx().request_repaint();
                    }
                    if let (Some(view), Some((on, _))) = (input.zoom, self.zoom) {
                        self.zoom = Some((on, view));
                        ui.ctx().request_repaint();
                    }
                    if let Some(drag) = input.edge {
                        self.drag_edge(drag);
                        ui.ctx().request_repaint();
                    }
                    if let Some(playhead) = input.playhead {
                        self.playhead = playhead;
                        if self.transport == Transport::Playing {
                            self.play_source();
                        }
                        ui.ctx().request_repaint();
                    }
                }
            });
        for command in commands {
            self.play_pad(command);
        }
        if let Some((from, to)) = moved {
            self.move_pad(from, to);
            ui.ctx().request_repaint();
        }
        // Not by the control's own response: it is gone if the view or the right panel
        // changed during the drag.
        if !ui.input(|input| input.pointer.any_down()) {
            self.end_drags();
        }
        self.play_transport_settings();
        self.play_patterns();
        self.follow_song();
        self.show_settings(ui.ctx());
    }
}

/// The menu commands whose shortcuts were pressed in the window this frame. The menu
/// bar takes them first in the real app; this lets the app answer them without it, as
/// in tests. ⇧⌘S is matched before ⌘S, which would also match it.
fn key_commands(input: &mut egui::InputState) -> Vec<MenuCommand> {
    let command = egui::Modifiers::COMMAND;
    let view_keys: Vec<MenuCommand> = VIEW_KEYS
        .into_iter()
        .filter(|&(key, ..)| input.consume_key(command, key))
        .map(|(_, _, view)| MenuCommand::Show(view))
        .collect();
    [
        (command, egui::Key::Comma, MenuCommand::OpenSettings),
        (
            command | egui::Modifiers::SHIFT,
            egui::Key::S,
            MenuCommand::SaveAs,
        ),
        (command, egui::Key::S, MenuCommand::Save),
        (command, egui::Key::N, MenuCommand::New),
        (command, egui::Key::O, MenuCommand::Open),
        (command, egui::Key::I, MenuCommand::Import),
        (command, egui::Key::Q, MenuCommand::Quit),
    ]
    .into_iter()
    .filter(|&(modifiers, key, _)| input.consume_key(modifiers, key))
    .map(|(_, _, command)| command)
    .chain(view_keys)
    .collect()
}

/// The undo and redo commands of the keys pressed this frame, taken out of `input`: the
/// native menu's accelerators take them in the app, egui gets them in tests.
fn undo_keys(input: &mut egui::InputState) -> Vec<MenuCommand> {
    // ⇧⌘Z first: matching ignores an extra ⇧.
    [
        (UNDO.modifiers | egui::Modifiers::SHIFT, MenuCommand::Redo),
        (UNDO.modifiers, MenuCommand::Undo),
    ]
    .into_iter()
    .filter(|&(modifiers, _)| input.consume_key(modifiers, UNDO.logical_key))
    .map(|(_, command)| command)
    .collect()
}
