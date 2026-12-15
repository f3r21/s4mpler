//! Runs `scripts/ticket-ready.sh` against a stand-in `gh` that serves made-up issues, to
//! check the Definition of Ready (docs/agents/issue-tracker.md) it applies to spec
//! tickets and to other tickets. Needs `bash`, `jq` and `git`, as the workflow does.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

const REPO: &str = "f3r21/s4mpler";
/// The ticket the pull request closes.
const TICKET: u64 = 200;
const SPEC: u64 = 161;
/// The one approved screen the pull request's head holds: M2 has screens, other
/// milestones have none.
const SCREEN: &str = "design/screens/m2/play-view.png";

/// Serves `gh pr view` from `$FIXTURES/pr` and `gh api <path>` from `$FIXTURES/<path>`,
/// through the `--jq` filter when there is one, as `gh` does. A missing file is a 404.
const FAKE_GH: &str = r#"#!/usr/bin/env bash
set -euo pipefail
if [ "$1" = pr ]; then file=pr; else file="$2"; fi
filter=.
while [ $# -gt 0 ]; do
  if [ "$1" = --jq ]; then filter="$2"; fi
  shift
done
if [ ! -f "$FIXTURES/$file" ]; then echo "gh: Not Found (HTTP 404)" >&2; exit 1; fi
jq -r "$filter" "$FIXTURES/$file"
"#;

/// How the ticket finds its spec issue, if it has one.
enum Parent {
    None,
    /// GitHub's sub-issue link.
    SubIssue,
    /// A `Part of #<n>` line at the top of the body.
    PartOf,
    /// A `Part of #<n>` line naming an issue that cannot be read.
    Unreadable,
}

/// Runs the script on a pull request that closes [`TICKET`] with `body`; returns
/// whether it passed and what it printed.
fn ticket_ready(test: &str, body: &str, parent: Parent) -> (bool, String) {
    let dir = std::env::temp_dir().join(format!("ticket-ready-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let issues = dir.join("repos").join(REPO).join("issues");
    fs::create_dir_all(&issues).expect("create the fixture directories");

    let (owner, name) = REPO.split_once('/').expect("REPO is owner/name");
    let pr = json!({"closingIssuesReferences": [
        {"number": TICKET, "repository": {"name": name, "owner": {"login": owner}}},
    ]});
    write(&dir.join("pr"), &pr);
    let body = match parent {
        Parent::PartOf => format!("Part of #{SPEC}.\n\n{body}"),
        Parent::Unreadable => format!("Part of #9999.\n\n{body}"),
        Parent::None | Parent::SubIssue => body.to_owned(),
    };
    let parent_url = match parent {
        Parent::SubIssue => json!(format!("https://api.github.com/repos/{REPO}/issues/{SPEC}")),
        Parent::None | Parent::PartOf | Parent::Unreadable => Value::Null,
    };
    let ticket = json!({
        "number": TICKET,
        "body": body,
        "labels": [{"name": "ready-for-agent"}],
        "issue_dependencies_summary": {"blocked_by": 0},
        "parent_issue_url": parent_url,
    });
    write(&issues.join(TICKET.to_string()), &ticket);
    let spec = json!({"number": SPEC, "title": "Spec: M3 Export", "body": ""});
    write(&issues.join(SPEC.to_string()), &spec);

    let bin = dir.join("bin");
    fs::create_dir_all(&bin).expect("create the bin directory");
    fs::write(bin.join("gh"), FAKE_GH).expect("write the stand-in gh");
    fs::set_permissions(bin.join("gh"), fs::Permissions::from_mode(0o755))
        .expect("make the stand-in gh executable");
    let head = head_with_screens(&dir);

    let path = std::env::var("PATH").unwrap_or_default();
    let output = without_git_env(&mut Command::new("bash"))
        .arg(script())
        .args(["1", "base", &head])
        .current_dir(&dir)
        .env("PATH", format!("{}:{path}", bin.display()))
        .env("FIXTURES", &dir)
        .env("GH_REPO", REPO)
        .output()
        .expect("run scripts/ticket-ready.sh");
    let _ = fs::remove_dir_all(&dir);
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.success(), printed)
}

fn write(path: &Path, value: &Value) {
    fs::write(path, value.to_string()).expect("write a fixture");
}

/// Makes `dir` a git repository whose index holds [`SCREEN`], and returns the tree of
/// that index: the head the script lists screens from.
fn head_with_screens(dir: &Path) -> String {
    let screen = dir.join(SCREEN);
    fs::create_dir_all(screen.parent().expect("SCREEN is in a folder"))
        .expect("create the screens folder");
    fs::write(&screen, b"").expect("write a screen");
    git(dir, &["init", "--quiet"]);
    git(dir, &["add", SCREEN]);
    git(dir, &["write-tree"]).trim().to_owned()
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = without_git_env(&mut Command::new("git"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("git prints UTF-8")
}

/// Leaves out the `GIT_*` variables a git hook sets (`GIT_DIR`, `GIT_INDEX_FILE`, ...),
/// so that git in the fixture never reaches the repository the tests run in.
fn without_git_env(command: &mut Command) -> &mut Command {
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("GIT_") {
            command.env_remove(key);
        }
    }
    command
}

fn script() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/ticket-ready.sh")
}

#[test]
fn a_spec_ticket_with_ids_and_seams_passes() {
    let body = "Touches: `s4mpler-engine`\n\n\
        - [ ] M3-AC-07 The Song renders to a WAV file (seam 3).\n\
        - [ ] M3-AC-08 Export stops at the Song's end (seam 3).\n";
    let (passed, printed) = ticket_ready("spec-passes", body, Parent::SubIssue);
    assert!(passed, "{printed}");
}

#[test]
fn a_spec_ticket_with_a_criterion_without_an_id_or_seam_fails() {
    let body = "Touches: `s4mpler-engine`\n\n\
        - [ ] M3-AC-07 The Song renders to a WAV file (seam 3).\n\
        - [ ] Export stops at the Song's end.\n";
    // Through the sub-issue link and through the `Part of` fallback alike.
    for (test, parent) in [
        ("spec-fails-sub-issue", Parent::SubIssue),
        ("spec-fails-part-of", Parent::PartOf),
    ] {
        let (passed, printed) = ticket_ready(test, body, parent);
        assert!(!passed, "{test}: {printed}");
        assert!(
            printed.contains("1 acceptance criteria without an ID"),
            "{test}: {printed}"
        );
        assert!(
            printed.contains("1 acceptance criteria that name no seam"),
            "{test}: {printed}"
        );
    }
}

#[test]
fn a_ticket_outside_a_spec_with_plain_criteria_and_touches_passes() {
    let body = "Touches: `scripts/ticket-ready.sh`\n\n\
        - [ ] The check fails a ticket without a `Touches:` line.\n";
    let (passed, printed) = ticket_ready("plain-passes", body, Parent::None);
    assert!(passed, "{printed}");
}

#[test]
fn a_ticket_outside_a_spec_without_touches_fails() {
    let body = "- [ ] The check fails a ticket without a `Touches:` line.\n";
    let (passed, printed) = ticket_ready("plain-fails", body, Parent::None);
    assert!(!passed, "{printed}");
    assert!(printed.contains("has no `Touches:` line"), "{printed}");
}

#[test]
fn a_ticket_whose_parent_cannot_be_read_fails() {
    let body = "Touches: `s4mpler-engine`\n\n- [ ] Export stops at the Song's end.\n";
    let (passed, printed) = ticket_ready("unreadable-parent", body, Parent::Unreadable);
    assert!(!passed, "{printed}");
    assert!(
        printed.contains("names a parent issue that cannot be read"),
        "{printed}"
    );
}

#[test]
fn a_ui_ticket_outside_a_spec_with_a_milestone_line_passes() {
    let body = "Touches: `s4mpler-ui`, Play View\n\
        Milestone: M2\n\n\
        - [ ] A Pad shows its Chop's name.\n";
    let (passed, printed) = ticket_ready("ui-milestone-passes", body, Parent::None);
    assert!(passed, "{printed}");
}

#[test]
fn a_ui_ticket_outside_a_spec_without_a_milestone_line_fails() {
    let body = "Touches: `s4mpler-ui`, Play View\n\n\
        - [ ] A Pad shows its Chop's name.\n";
    let (passed, printed) = ticket_ready("ui-no-milestone", body, Parent::None);
    assert!(!passed, "{printed}");
    assert!(
        printed.contains("is a UI ticket outside a spec without a `Milestone: M<n>` line"),
        "{printed}"
    );
}

#[test]
fn a_ui_ticket_outside_a_spec_whose_milestone_has_no_screens_fails() {
    let body = "Touches: `s4mpler-ui`, Play View\n\
        Milestone: M3\n\n\
        - [ ] A Pad shows its Chop's name.\n";
    let (passed, printed) = ticket_ready("ui-milestone-no-screens", body, Parent::None);
    assert!(!passed, "{printed}");
    assert!(
        printed.contains("design/screens/m3/ holds no approved screen"),
        "{printed}"
    );
}
