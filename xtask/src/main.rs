//! Build, check and release commands for s4mpler. Run `cargo xtask --help`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const HELP: &str = "\
Usage: cargo xtask <command>

Commands:
  ci      Run what CI runs, in order: format check, clippy with warnings
          denied, all tests, cargo deny check. Stops at the first failure.
  bless   Run all tests and rewrite every golden WAV file and image snapshot
          from the current output. Review and commit the result, saying why.
  bundle  Build the release app, write an ad-hoc signed s4mpler.app to
          target/bundle/ and verify its signature.
  help    Print this help.
";

fn main() -> ExitCode {
    let command = std::env::args().nth(1);
    match command.as_deref() {
        Some("ci") => ci(),
        Some("bless") => bless(),
        Some("bundle") => bundle(),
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

/// Bundle identifier of the app (M0 spec, Implementation Decisions).
const BUNDLE_ID: &str = "io.github.f3r21.s4mpler";
/// Name of the bundle and of its executable.
const BUNDLE_NAME: &str = "s4mpler";
/// Oldest macOS the app runs on (ADR-0004).
const MINIMUM_MACOS: &str = "14.6";
/// Shown by macOS the first time the app asks for the microphone.
const MICROPHONE_USAGE: &str =
    "s4mpler records audio from your microphone or audio interface into Sources.";

/// Builds `s4mpler-app` in release mode, assembles `target/bundle/s4mpler.app`,
/// signs it and checks the signature with `codesign --verify --deep --strict`.
fn bundle() -> ExitCode {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map_or_else(|| workspace_root().join("target"), PathBuf::from);

    let build = ["build", "--release", "--locked", "--package", "s4mpler-app"];
    if !run("bundle", Command::new(&cargo).args(build)) {
        return ExitCode::FAILURE;
    }
    let version = app_version(&cargo);

    let app = target.join("bundle").join(format!("{BUNDLE_NAME}.app"));
    if app.exists() {
        fs::remove_dir_all(&app).expect("remove the previous bundle");
    }
    let macos = app.join("Contents/MacOS");
    fs::create_dir_all(&macos).expect("create the bundle directories");
    fs::copy(target.join("release/s4mpler-app"), macos.join(BUNDLE_NAME))
        .expect("copy the app executable into the bundle");
    fs::write(app.join("Contents/Info.plist"), info_plist(&version)).expect("write Info.plist");

    let verify = ["--verify", "--deep", "--strict", "--verbose=2"];
    if !sign(&app) || !run("bundle", Command::new("codesign").args(verify).arg(&app)) {
        return ExitCode::FAILURE;
    }
    eprintln!("xtask bundle: wrote {}", app.display());
    ExitCode::SUCCESS
}

/// Signs the bundle. Ad-hoc for now (ADR-0003); a Developer ID replaces only this function.
fn sign(app: &Path) -> bool {
    let args = ["--force", "--sign", "-"];
    run("bundle", Command::new("codesign").args(args).arg(app))
}

fn info_plist(version: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleDevelopmentRegion</key>
	<string>en</string>
	<key>CFBundleExecutable</key>
	<string>{BUNDLE_NAME}</string>
	<key>CFBundleIdentifier</key>
	<string>{BUNDLE_ID}</string>
	<key>CFBundleInfoDictionaryVersion</key>
	<string>6.0</string>
	<key>CFBundleName</key>
	<string>{BUNDLE_NAME}</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleShortVersionString</key>
	<string>{version}</string>
	<key>CFBundleVersion</key>
	<string>{version}</string>
	<key>LSMinimumSystemVersion</key>
	<string>{MINIMUM_MACOS}</string>
	<key>NSHighResolutionCapable</key>
	<true/>
	<key>NSMicrophoneUsageDescription</key>
	<string>{MICROPHONE_USAGE}</string>
</dict>
</plist>
"#
    )
}

/// The version of the `s4mpler-app` crate, read from `cargo pkgid`, which prints
/// `path+file:///…/s4mpler-app#0.1.0` or `path+file:///…#s4mpler-app@0.1.0`.
fn app_version(cargo: &str) -> String {
    let output = Command::new(cargo)
        .args(["pkgid", "--package", "s4mpler-app"])
        .output()
        .expect("run `cargo pkgid`");
    assert!(
        output.status.success(),
        "`cargo pkgid` failed: {}",
        output.status
    );
    let pkgid = String::from_utf8(output.stdout).expect("`cargo pkgid` prints UTF-8");
    let fragment = pkgid
        .trim()
        .rsplit('#')
        .next()
        .expect("rsplit yields one part or more");
    fragment
        .rsplit('@')
        .next()
        .expect("rsplit yields one part or more")
        .to_owned()
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives one level below the workspace root")
        .to_owned()
}

/// Runs `command`, echoing it first; returns whether it succeeded.
fn run(task: &str, command: &mut Command) -> bool {
    let shown = format!("{command:?}");
    eprintln!("xtask {task}: {shown}");
    let status = command
        .status()
        .unwrap_or_else(|err| panic!("failed to start {shown}: {err}"));
    if !status.success() {
        eprintln!("xtask {task}: {shown} failed ({status})");
    }
    status.success()
}
