//! The component gallery, native: pick a story on the left, edit its inputs on the right.

use eframe::egui;
use s4mpler_gallery::{STORY_SIZE, Story, stories};

struct Gallery {
    stories: Vec<Story>,
    shown: usize,
}

impl eframe::App for Gallery {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::left("stories").show(ui, |ui| {
            for (index, story) in self.stories.iter().enumerate() {
                ui.selectable_value(&mut self.shown, index, story.name);
            }
        });
        let story = &mut self.stories[self.shown];
        egui::Panel::right("inputs").show(ui, |ui| {
            ui.label(format!(
                "{} · design/components/{}.md",
                story.name, story.component
            ));
            story.edit(ui);
        });
        egui::CentralPanel::default().show(ui, |ui| {
            ui.allocate_ui(STORY_SIZE, |ui| story.show(ui));
        });
    }
}

fn main() -> eframe::Result {
    eframe::run_native(
        "s4mpler gallery",
        eframe::NativeOptions::default(),
        Box::new(|cc| {
            s4mpler_ui::install(&cc.egui_ctx);
            Ok(Box::new(Gallery {
                stories: stories(),
                shown: 0,
            }))
        }),
    )
}
