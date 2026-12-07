//! The native menu bar (muda, ADR-0002) and the commands its items send to the app.

use std::sync::{Arc, mpsc};

use eframe::egui;
use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

use crate::APP_NAME;

/// The id of File > Import….
const IMPORT: &str = "import";
/// The id of s4mpler > Settings….
const SETTINGS: &str = "settings";
/// The id of Edit > Undo.
const UNDO: &str = "undo";
/// The id of Edit > Redo.
const REDO: &str = "redo";

/// What a menu item asks of the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuCommand {
    /// Import Sources from files the user picks (⌘I).
    Import,
    /// Open the Settings window (⌘,).
    OpenSettings,
    /// Undo the last Project edit (⌘Z).
    Undo,
    /// Redo the last Project edit undone (⇧⌘Z).
    Redo,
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
            &MenuItem::with_id(
                SETTINGS,
                "Settings…",
                true,
                Some(Accelerator::new(Modifiers::META, Code::Comma)),
            ),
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
    let edit = Submenu::with_items(
        "Edit",
        true,
        &[
            &MenuItem::with_id(
                UNDO,
                "Undo",
                true,
                Some(Accelerator::new(Modifiers::META, Code::KeyZ)),
            ),
            &MenuItem::with_id(
                REDO,
                "Redo",
                true,
                Some(Accelerator::new(
                    Modifiers::META | Modifiers::SHIFT,
                    Code::KeyZ,
                )),
            ),
        ],
    )?;
    let menu = Menu::with_items(&[&app, &file, &edit])?;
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
            let command = if event.id() == IMPORT {
                MenuCommand::Import
            } else if event.id() == SETTINGS {
                MenuCommand::OpenSettings
            } else if event.id() == UNDO {
                MenuCommand::Undo
            } else if event.id() == REDO {
                MenuCommand::Redo
            } else {
                return;
            };
            let _ = sender.send(command);
            ctx.request_repaint();
        })));
        Self(receiver)
    }

    /// The commands sent since the last call, in order.
    pub fn pending(&self) -> impl Iterator<Item = MenuCommand> + '_ {
        self.0.try_iter()
    }
}
