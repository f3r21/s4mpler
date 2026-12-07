//! The native menu bar (muda, ADR-0002) and the commands its items send to the app.

use std::sync::{Arc, mpsc};

use eframe::egui;
use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

use crate::APP_NAME;

/// The id of File > Import….
const IMPORT: &str = "import";

/// What a menu item asks of the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuCommand {
    /// Import Sources from files the user picks (⌘I).
    Import,
}

/// Builds the menu bar and makes it the app's. Call it once, on the main thread, after
/// the window opens; keep the returned menu alive for as long as the app runs.
///
/// # Errors
///
/// When muda can't build a menu item.
pub fn install_menu_bar() -> anyhow::Result<Menu> {
    let app = Submenu::with_items(
        APP_NAME,
        true,
        &[
            &PredefinedMenuItem::about(None, None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::services(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::hide(None),
            &PredefinedMenuItem::hide_others(None),
            &PredefinedMenuItem::show_all(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::quit(None),
        ],
    )?;
    let file = Submenu::with_items(
        "File",
        true,
        &[&MenuItem::with_id(
            IMPORT,
            "Import…",
            true,
            Some(Accelerator::new(Modifiers::META, Code::KeyI)),
        )],
    )?;
    let menu = Menu::with_items(&[&app, &file])?;
    menu.init_for_nsapp();
    Ok(menu)
}

/// Receives the commands of the menu bar's items. Creating it routes every menu event
/// here and wakes `ctx` for each, so the app handles it in its next frame.
pub struct MenuCommands(mpsc::Receiver<MenuCommand>);

impl MenuCommands {
    pub fn new(ctx: &egui::Context) -> Self {
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            if event.id() == IMPORT {
                let _ = sender.send(MenuCommand::Import);
                ctx.request_repaint();
            }
        })));
        Self(receiver)
    }

    /// The commands sent since the last call, in order.
    pub fn pending(&self) -> impl Iterator<Item = MenuCommand> + '_ {
        self.0.try_iter()
    }
}
