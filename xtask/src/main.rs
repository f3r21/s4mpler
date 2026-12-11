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
          target/bundle/ with the licence of every bundled font, and verify
          its licences and signature.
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
    // The benchmarks are the ignored tests; they need optimised code. `--show-output`
    // puts the times they print in the log when they pass, too.
    &[
        "test",
        "--workspace",
        "--locked",
        "--profile",
        "benchmark",
        "--",
        "--ignored",
        "--show-output",
    ],
    &["deny", "--locked", "check"],
];

fn ci() -> ExitCode {
    let cargo = cargo();
    for args in CI_STEPS {
        if !run("ci", Command::new(&cargo).args(*args)) {
            return ExitCode::FAILURE;
        }
    }
    eprintln!("xtask ci: all checks passed");
    ExitCode::SUCCESS
}

/// Runs the tests with the variables that make them write their golden files:
/// `S4MPLER_BLESS` for golden WAVs, `UPDATE_SNAPSHOTS` for egui_kittest image snapshots.
fn bless() -> ExitCode {
    let mut test = Command::new(cargo());
    test.args(["test", "--workspace", "--locked"])
        .env("S4MPLER_BLESS", "1")
        .env("UPDATE_SNAPSHOTS", "1");
    if !run("bless", &mut test) {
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

/// The fonts the app embeds (`s4mpler-ui`) and their licence files.
const FONTS: &str = "design/fonts";
/// The licence of each font in [`FONTS`], by the start of the font's file name: the
/// licence file there and the name it ships under in `Contents/Resources/`. SIL OFL 1.1
/// requires every copy of a font to carry its licence (ADR-0008).
const FONT_LICENCES: &[(&str, &str, &str)] = &[
    ("B612", "OFL.txt", "OFL-B612.txt"),
    (
        "NotoSansSymbols2",
        "OFL-NotoSansSymbols2.txt",
        "OFL-NotoSansSymbols2.txt",
    ),
];

/// Builds `s4mpler-app` in release mode, assembles `target/bundle/s4mpler.app` with
/// the licence of every bundled font, checks the licences are there, signs it and
/// checks the signature with `codesign --verify --deep --strict`.
fn bundle() -> ExitCode {
    let cargo = cargo();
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
    let resources = app.join("Contents/Resources");
    fs::create_dir_all(&resources).expect("create the bundle's Resources");
    let fonts = workspace_root().join(FONTS);
    for (_, licence, shipped) in FONT_LICENCES {
        fs::copy(fonts.join(licence), resources.join(shipped))
            .expect("copy a font licence into the bundle");
    }
    if let Err(problems) = check_font_licences(&fonts, &resources) {
        eprintln!("xtask bundle: {problems}");
        return ExitCode::FAILURE;
    }

    let verify = ["--verify", "--deep", "--strict", "--verbose=2"];
    if !sign(&app) || !run("bundle", Command::new("codesign").args(verify).arg(&app)) {
        return ExitCode::FAILURE;
    }
    eprintln!("xtask bundle: wrote {}", app.display());
    ExitCode::SUCCESS
}

/// Checks that `resources` holds, unchanged, the licence of every font file in
/// `fonts`, so no font ships without it.
fn check_font_licences(fonts: &Path, resources: &Path) -> Result<(), String> {
    let mut problems = Vec::new();
    let entries = fs::read_dir(fonts).map_err(|err| format!("read {}: {err}", fonts.display()))?;
    for entry in entries {
        let path = entry.map_err(|err| err.to_string())?.path();
        let is_font = path
            .extension()
            .is_some_and(|extension| extension == "ttf" || extension == "otf");
        if !is_font {
            continue;
        }
        let font = path
            .file_name()
            .expect("a directory entry has a name")
            .to_string_lossy();
        let Some((_, licence, shipped)) = FONT_LICENCES
            .iter()
            .find(|(prefix, _, _)| font.starts_with(prefix))
        else {
            problems.push(format!("{font} has no licence in FONT_LICENCES"));
            continue;
        };
        let expected =
            fs::read(fonts.join(licence)).map_err(|err| format!("read {licence}: {err}"))?;
        if fs::read(resources.join(shipped)).ok() != Some(expected) {
            problems.push(format!(
                "Contents/Resources/{shipped}, the licence of {font}, is missing \
                 or differs from {FONTS}/{licence}"
            ));
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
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

/// The cargo that runs xtask, so every step uses the same toolchain.
fn cargo() -> String {
    std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned())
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
