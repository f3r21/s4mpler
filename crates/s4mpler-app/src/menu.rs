//! The native menu bar (muda, ADR-0002) and the commands its items send to the app.

use std::sync::{Arc, mpsc};

use eframe::egui;
use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

use crate::{APP_NAME, View};

/// The id of File > Import….
const IMPORT: &str = "import";
/// The id of s4mpler > Settings….
const SETTINGS: &str = "settings";
/// The ids of File > New, Open…, Save and Save As….
const NEW: &str = "new";
const OPEN: &str = "open";
const SAVE: &str = "save";
const SAVE_AS: &str = "save-as";
/// The id of s4mpler > Quit s4mpler.
const QUIT: &str = "quit";
/// The id of Edit > Undo.
const UNDO: &str = "undo";
/// The id of Edit > Redo.
const REDO: &str = "redo";

/// The ids of View > Play View and Chop View.
const PLAY_VIEW: &str = "play-view";
const CHOP_VIEW: &str = "chop-view";
/// The id of Help > Show Log in Finder.
const SHOW_LOG: &str = "show-log";

/// What a menu item asks of the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuCommand {
    /// Import Sources from files the user picks (⌘I).
    Import,
    /// Open the Settings window (⌘,).
    OpenSettings,
    /// Start a new, empty Project (⌘N).
    New,
    /// Open a Project folder the user picks (⌘O).
    Open,
    /// Save the Project where it was last saved, or ask where (⌘S).
    Save,
    /// Save the Project into a folder the user picks (⇧⌘S).
    SaveAs,
    /// Quit the app (⌘Q).
    Quit,
    /// Undo the last Project edit (⌘Z).
    Undo,
    /// Redo the last Project edit undone (⇧⌘Z).
    Redo,
    /// Show this view (⌘1 the Play View, ⌘2 the Chop View).
    Show(View),
    /// Show the log file selected in Finder.
    ShowLog,
}

impl MenuCommand {
    /// The command of the menu item with `id`, if it is one of the app's.
    fn from_id(id: &str) -> Option<Self> {
        match id {
            IMPORT => Some(Self::Import),
            SETTINGS => Some(Self::OpenSettings),
            NEW => Some(Self::New),
            OPEN => Some(Self::Open),
            SAVE => Some(Self::Save),
            SAVE_AS => Some(Self::SaveAs),
            QUIT => Some(Self::Quit),
            UNDO => Some(Self::Undo),
            REDO => Some(Self::Redo),
            PLAY_VIEW => Some(Self::Show(View::Play)),
            CHOP_VIEW => Some(Self::Show(View::Chop)),
            SHOW_LOG => Some(Self::ShowLog),
            _ => None,
        }
    }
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
            // Not the predefined Quit, which ends the app without asking to save.
            &MenuItem::with_id(
                QUIT,
                format!("Quit {APP_NAME}"),
                true,
                Some(Accelerator::new(Modifiers::META, Code::KeyQ)),
            ),
        ],
    )?;
    let item = |id: &str, label: &str, modifiers: Modifiers, key: Code| {
        MenuItem::with_id(id, label, true, Some(Accelerator::new(modifiers, key)))
    };
    let file = Submenu::with_items(
        "File",
        true,
        &[
            &item(NEW, "New", Modifiers::META, Code::KeyN),
            &item(OPEN, "Open…", Modifiers::META, Code::KeyO),
            &PredefinedMenuItem::separator(),
            &item(SAVE, "Save", Modifiers::META, Code::KeyS),
            &item(
                SAVE_AS,
                "Save As…",
                Modifiers::META | Modifiers::SHIFT,
                Code::KeyS,
            ),
            &PredefinedMenuItem::separator(),
            &item(IMPORT, "Import…", Modifiers::META, Code::KeyI),
        ],
    )?;
    let edit = Submenu::with_items(
        "Edit",
        true,
        &[
            &item(UNDO, "Undo", Modifiers::META, Code::KeyZ),
            &item(REDO, "Redo", Modifiers::META | Modifiers::SHIFT, Code::KeyZ),
        ],
    )?;
    let view = Submenu::with_items(
        "View",
        true,
        &[
            &item(PLAY_VIEW, "Play View", Modifiers::META, Code::Digit1),
            &item(CHOP_VIEW, "Chop View", Modifiers::META, Code::Digit2),
        ],
    )?;
    let help = Submenu::with_items(
        "Help",
        true,
        &[&MenuItem::with_id(
            SHOW_LOG,
            "Show Log in Finder",
            true,
            None,
        )],
    )?;
    let menu = Menu::with_items(&[&app, &file, &edit, &view, &help])?;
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
            if let Some(command) = MenuCommand::from_id(event.id().as_ref()) {
                let _ = sender.send(command);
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
