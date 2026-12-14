//! The bar at the bottom of the window: the keys of the shown view, or a message in their
//! place, and the output audio plays at.

use std::time::Duration;

use eframe::egui;
use s4mpler_ui::KeyLegend;

use crate::App;
use crate::shortcuts::shortcuts;

/// How long a message stays, in seconds.
const MESSAGE_SECONDS: f64 = 6.0;

/// A message in the status bar.
pub(crate) struct StatusMessage {
    text: String,
    /// When it goes away, on egui's clock; set when it first shows.
    until: Option<f64>,
}

impl App {
    /// Says `text` in the status bar for a few seconds, in place of any message there.
    pub(crate) fn say(&mut self, text: String) {
        self.status_message = Some(StatusMessage { text, until: None });
        self.egui_ctx.request_repaint();
    }

    /// The message the status bar shows now, if any: the last one said, or that a Pattern
    /// waits for the end of the pass.
    fn shown_message(&mut self, ctx: &egui::Context) -> Option<String> {
        if let Some(message) = &mut self.status_message {
            let now = ctx.input(|input| input.time);
            let left = *message.until.get_or_insert(now + MESSAGE_SECONDS) - now;
            if left > 0.0 {
                ctx.request_repaint_after(Duration::from_secs_f64(left));
                return Some(message.text.clone());
            }
            self.status_message = None;
        }
        self.next_pattern_message()
    }

    /// Draws the status bar: a message, or the keys of the shown view, on the left and the
    /// output audio plays at on the right.
    pub(crate) fn status_bar(&mut self, ui: &mut egui::Ui) {
        let kit = s4mpler_ui::active_kit(ui.ctx());
        let tokens = s4mpler_ui::tokens();
        let message = self.shown_message(ui.ctx());
        let keys = shortcuts(self.view);
        let keys: Vec<(&str, &str)> = keys
            .iter()
            .map(|(cap, action)| (cap.as_str(), *action))
            .collect();
        ui.horizontal(|ui| {
            match message {
                Some(message) => ui.label(tokens.text.body.job(&message, kit.colors.text)),
                None => ui.add(KeyLegend::new(&keys)),
            };
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let status = self.audio.status();
                ui.label(tokens.text.value_sm.job(&status, kit.colors.text_3));
            });
        });
    }
}
