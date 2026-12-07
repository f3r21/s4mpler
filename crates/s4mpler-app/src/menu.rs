//! The native menu bar (muda, ADR-0002). Each command is a menu item with an id; a
//! chosen item reaches the app as a [`Command`] on the next frame.

use std::sync::{Arc, mpsc};

use anyhow::Context as _;
use eframe::egui;
use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

/// Id of the Settings… item.
const SETTINGS: &str = "settings";

/// What a menu item asks of the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Open the Settings window (⌘,).
    OpenSettings,
}

/// The app's menu bar, installed in the macOS menu bar while it lives.
pub struct MenuBar {
    _menu: Menu,
    chosen: mpsc::Receiver<Command>,
}

impl MenuBar {
    /// Builds the menu bar and makes it the app's. Choosing an item wakes `ctx` for a
    /// new frame. Call it on the main thread, once the app has started.
    pub fn install(ctx: &egui::Context) -> anyhow::Result<Self> {
        let settings = MenuItem::with_id(
            SETTINGS,
            "Settings…",
            true,
            Some(Accelerator::new(Modifiers::META, Code::Comma)),
        );
        let app_menu = Submenu::with_items(
            crate::APP_NAME,
            true,
            &[
                &PredefinedMenuItem::about(None, None),
                &PredefinedMenuItem::separator(),
                &settings,
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::services(None),
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::hide(None),
                &PredefinedMenuItem::hide_others(None),
                &PredefinedMenuItem::show_all(None),
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::quit(None),
            ],
        )
        .context("build the app menu")?;
        let menu = Menu::with_items(&[&app_menu]).context("build the menu bar")?;
        #[cfg(target_os = "macos")]
        menu.init_for_nsapp();

        let (send, chosen) = mpsc::channel();
        let ctx = ctx.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let command = match event.id().as_ref() {
                SETTINGS => Command::OpenSettings,
                _ => return,
            };
            // The app has quit when nothing receives any more.
            let _ = send.send(command);
            ctx.request_repaint();
        })));
        Ok(Self {
            _menu: menu,
            chosen,
        })
    }

    /// The commands chosen since the last call, in order.
    pub fn chosen(&self) -> Vec<Command> {
        self.chosen.try_iter().collect()
    }
}
