//! The s4mpler app: opens the main window.

fn main() -> eframe::Result {
    eframe::run_ui_native("s4mpler", eframe::NativeOptions::default(), |ui, _frame| {
        eframe::egui::CentralPanel::default().show(ui, |_ui| {});
    })
}
