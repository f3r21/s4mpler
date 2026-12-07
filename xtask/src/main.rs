//! Build, check and release commands for s4mpler. Run `cargo xtask --help`.

use std::process::{Command, ExitCode};

const HELP: &str = "\
Usage: cargo xtask <command>

Commands:
  ci      Run what CI runs, in order: format check, clippy with warnings
          denied, all tests, cargo deny check. Stops at the first failure.
  bless   Run all tests and rewrite every golden WAV file and image snapshot
          from the current output. Review and commit the result, saying why.
  help    Print this help.
";

fn main() -> ExitCode {
    let command = std::env::args().nth(1);
    match command.as_deref() {
        Some("ci") => ci(),
        Some("bless") => bless(),
        None | Some("help" | "--help" | "-h") => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("xtask: unknown command `{other}`\n\n{HELP}");
            ExitCode::FAILURE
        }
    }
}

/// The steps of `cargo xtask ci`, in the order M0-AC-01 requires.
const CI_STEPS: &[&[&str]] = &[
    &["fmt", "--all", "--check"],
    &[
        "clippy",
        "--workspace",
        "--all-targets",
        "--locked",
        "--",
        "-D",
        "warnings",
    ],
    &["test", "--workspace", "--locked"],
    &["deny", "--locked", "check"],
];

fn ci() -> ExitCode {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    for args in CI_STEPS {
        let shown = args.join(" ");
        eprintln!("xtask ci: cargo {shown}");
        let status = Command::new(&cargo)
            .args(*args)
            .status()
            .unwrap_or_else(|err| panic!("failed to start `cargo {shown}`: {err}"));
        if !status.success() {
            eprintln!("xtask ci: `cargo {shown}` failed ({status})");
            return ExitCode::FAILURE;
        }
    }
    eprintln!("xtask ci: all checks passed");
    ExitCode::SUCCESS
}

/// Runs the tests with the variables that make them write their golden files:
/// `S4MPLER_BLESS` for golden WAVs, `UPDATE_SNAPSHOTS` for egui_kittest image snapshots.
fn bless() -> ExitCode {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    eprintln!("xtask bless: cargo test --workspace --locked");
    let status = Command::new(&cargo)
        .args(["test", "--workspace", "--locked"])
        .env("S4MPLER_BLESS", "1")
        .env("UPDATE_SNAPSHOTS", "1")
        .status()
        .unwrap_or_else(|err| panic!("failed to start `cargo test`: {err}"));
    if !status.success() {
        eprintln!("xtask bless: `cargo test` failed ({status})");
        return ExitCode::FAILURE;
    }
    eprintln!("xtask bless: golden files written; review the diff before committing");
    ExitCode::SUCCESS
}
