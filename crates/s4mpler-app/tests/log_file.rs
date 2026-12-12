//! Seam 4 of ADR-0010: the app's log file, written to a temporary folder, and Help >
//! Show Log in Finder, in the app on a simulated audio device.

mod support;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::{Mutex, MutexGuard, PoisonError};

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use muda::{MenuEvent, MenuId};
use s4mpler_app::{App, ProjectDialogs, log_subscriber};
use support::{
    SimulatedDevice, show_play_view, start_app, start_app_on, start_app_with_dialogs,
    start_app_with_log,
};
use tempfile::TempDir;
use tracing_subscriber::util::SubscriberInitExt as _;

/// Held by each test that starts an app: menu events go to the app of the process that
/// started last, so another one must not start before a test picks its menu item.
static MENU: Mutex<()> = Mutex::new(());

fn own_menu() -> MutexGuard<'static, ()> {
    MENU.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Picks Help > Show Log in Finder in the app started last.
fn pick_show_log(harness: &mut Harness<'static, App>) {
    let app = MenuEvent::set_event_handler(None).expect("the app handles menu events");
    app(MenuEvent {
        id: MenuId::new("show-log"),
    });
    MenuEvent::set_event_handler(Some(app));
    harness.run();
}

/// The app with its log file at `log`, and the files it has shown in Finder.
fn start_with_log(log: &Path) -> (Harness<'static, App>, Rc<RefCell<Vec<PathBuf>>>) {
    let shown = Rc::new(RefCell::new(Vec::new()));
    let finder = Rc::clone(&shown);
    let show = Box::new(move |file: &Path| finder.borrow_mut().push(file.to_owned()));
    let harness = start_app_with_log(&SimulatedDevice::new(), log, show);
    (harness, shown)
}

const NO_LOG: &str = "The log can't be shown: there is no log file.";

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).expect("the log file is readable")
}

/// The time now in UTC as `YYYY-MM-DDTHH:MM:SS`, from the system's `date`.
fn utc_now() -> String {
    let date = Command::new("date")
        .args(["-u", "+%Y-%m-%dT%H:%M:%S"])
        .output()
        .expect("macOS has `date`");
    let date = String::from_utf8(date.stdout).expect("`date` prints ASCII");
    date.trim_end().to_owned()
}

#[test]
fn log_file_holds_info_of_s4mpler_and_warnings_of_dependencies_with_utc_time_and_level() {
    let temp = TempDir::new().expect("create a temporary folder");
    let log = temp.path().join("Logs/s4mpler/s4mpler.log");
    let _logging = log_subscriber(log.clone()).set_default();
    let before = utc_now();

    let _menu = own_menu();
    let _app = start_app(&SimulatedDevice::new());
    tracing::debug!(target: "s4mpler_engine", "own debug");
    tracing::error!(target: "s4mpler_project::untitled", "own error");
    tracing::info!(target: "some_dependency", "dependency info");
    tracing::warn!(target: "some_dependency", "dependency warning");
    log::info!(target: "wgpu_core::device", "log crate info");
    log::warn!(target: "wgpu_core::device", "log crate warning");

    let after = utc_now();
    let log = read(&log);
    let line = |message: &str| {
        log.lines()
            .find(|line| line.contains(message))
            .unwrap_or_else(|| panic!("no {message:?} in the log:\n{log}"))
    };
    assert!(line("opening ").contains(" INFO s4mpler_app::audio: "));
    assert!(line("own error").contains(" ERROR s4mpler_project::untitled: "));
    assert!(line("dependency warning").contains(" WARN some_dependency: "));
    assert!(line("log crate warning").contains(" WARN wgpu_core::device: "));
    for below in ["own debug", "dependency info", "log crate info"] {
        assert!(!log.contains(below), "{below:?} is in the log:\n{log}");
    }
    for line in log.lines() {
        let (time, _) = line.split_once(' ').expect("the time comes first");
        assert!(time.ends_with('Z'), "{time} is in UTC");
        let seconds = &time[..before.len()];
        assert!(
            (before.as_str()..=after.as_str()).contains(&seconds),
            "{time} is between {before} and {after}"
        );
    }
}

#[test]
fn log_file_keeps_what_it_holds_when_the_app_starts_again() {
    let temp = TempDir::new().expect("create a temporary folder");
    let log = temp.path().join("s4mpler.log");
    std::fs::write(&log, "from the last launch\n").expect("the log file is written");
    let _logging = log_subscriber(log.clone()).set_default();

    let _menu = own_menu();
    let _app = start_app(&SimulatedDevice::new());

    let log = read(&log);
    assert!(log.starts_with("from the last launch\n"), "{log}");
    assert!(log.contains("opening "), "{log}");
}

#[test]
fn log_file_names_the_folder_of_an_untitled_project_that_cant_be_restored_and_the_reason() {
    let temp = TempDir::new().expect("create a temporary folder");
    let log = temp.path().join("s4mpler.log");
    let untitled = temp.path().join("Untitled");
    let recovery = untitled.join("Untitled 7.s4mpler/.recovery");
    std::fs::create_dir_all(&recovery).expect("the recovery folder is created");
    std::fs::write(recovery.join("project.json"), "{").expect("the copy is written");
    let _logging = log_subscriber(log.clone()).set_default();

    let _menu = own_menu();
    let _app = start_app_with_dialogs(
        &SimulatedDevice::new(),
        &untitled,
        Vec::new(),
        |_| ProjectDialogs::default(),
        Box::new(|_| Ok(())),
    );

    let log = read(&log);
    assert!(
        log.lines().any(|line| line.contains("Untitled 7.s4mpler")
            && line.contains("its project.json is damaged")),
        "{log}"
    );
}

#[test]
fn log_file_past_1_mb_starts_anew_and_the_3_newest_old_ones_are_kept() {
    let temp = TempDir::new().expect("create a temporary folder");
    let file = |name: &str| temp.path().join(name);
    let full = "x".repeat(999_990);
    for (name, text) in [
        ("s4mpler.log", full.as_str()),
        ("s4mpler.1.log", "newest old one"),
        ("s4mpler.2.log", "second old one"),
        ("s4mpler.3.log", "oldest one"),
    ] {
        std::fs::write(file(name), text).expect("the log file is written");
    }
    let _logging = log_subscriber(file("s4mpler.log")).set_default();

    tracing::warn!("first message of the new file");
    tracing::warn!("second message of the new file");

    let new = read(&file("s4mpler.log"));
    assert_eq!(new.lines().count(), 2, "{new}");
    assert!(new.contains("first message of the new file"), "{new}");
    assert!(
        read(&file("s4mpler.1.log")) == full,
        "the full one is kept whole"
    );
    assert_eq!(read(&file("s4mpler.2.log")), "newest old one");
    assert_eq!(read(&file("s4mpler.3.log")), "second old one");
    let files = std::fs::read_dir(temp.path()).expect("the folder is readable");
    assert_eq!(files.count(), 4, "the oldest one is gone");
}

#[test]
fn help_show_log_in_finder_shows_the_log_file() {
    let temp = TempDir::new().expect("create a temporary folder");
    let log = temp.path().join("s4mpler.log");
    let _logging = log_subscriber(log.clone()).set_default();
    let _menu = own_menu();
    let (mut harness, shown) = start_with_log(&log);

    pick_show_log(&mut harness);

    assert_eq!(*shown.borrow(), [log]);
    assert!(harness.query_by_label(NO_LOG).is_none());
}

#[test]
fn log_file_says_why_audio_cant_start_at_launch() {
    let temp = TempDir::new().expect("create a temporary folder");
    let log = temp.path().join("s4mpler.log");
    let _logging = log_subscriber(log.clone()).set_default();
    let _menu = own_menu();

    let start = || start_app_on(SimulatedDevice::host_of(&[]), None);
    let started = std::panic::catch_unwind(start);

    assert!(started.is_err(), "the app has no device to play on");
    let log = read(&log);
    assert!(log.contains("there is no output device"), "{log}");
}

#[test]
fn help_show_log_in_finder_says_while_there_is_no_log_file() {
    let temp = TempDir::new().expect("create a temporary folder");
    let log = temp.path().join("s4mpler.log");
    let _menu = own_menu();
    let (mut harness, shown) = start_with_log(&log);

    pick_show_log(&mut harness);
    pick_show_log(&mut harness);

    assert_eq!(harness.query_all_by_label(NO_LOG).count(), 1, "said once");
    assert!(shown.borrow().is_empty());

    std::fs::write(&log, "a message").expect("the log file is written");
    pick_show_log(&mut harness);

    assert!(harness.query_by_label(NO_LOG).is_none());
    assert_eq!(*shown.borrow(), [log]);
}

#[test]
fn app_starts_and_works_when_the_log_file_cant_be_created() {
    let temp = TempDir::new().expect("create a temporary folder");
    let blocked = temp.path().join("Logs");
    std::fs::write(&blocked, "not a folder").expect("the file is written");
    let log = blocked.join("s4mpler.log");
    let _logging = log_subscriber(log.clone()).set_default();
    let _menu = own_menu();

    let (mut harness, shown) = start_with_log(&log);
    tracing::warn!("a message with nowhere to go");
    pick_show_log(&mut harness);

    assert!(harness.query_by_label(NO_LOG).is_some());
    assert!(shown.borrow().is_empty());
    show_play_view(&mut harness);
    assert!(
        harness.query_by_label(NO_LOG).is_none(),
        "the Play View shows"
    );
}
