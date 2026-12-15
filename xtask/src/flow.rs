//! `cargo xtask flow`: the weekly flow report (ADR-0014). The flow-report workflow
//! fetches the data with `flow.graphql` and posts the report to the "Flow" issue; a line
//! that starts with `Alarm:` makes it open a `needs-decision` issue.

use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

/// An alarm when the p85 cycle time of the week is over this many hours (ADR-0014).
const CYCLE_P85_LIMIT_HOURS: f64 = 8.0;
/// An alarm when the week's throughput is this share or more below the average of the
/// four weeks before.
const THROUGHPUT_DROP: f64 = 0.30;
/// An alarm when `master` was red for longer than this many hours.
const RED_LIMIT_HOURS: f64 = 1.0;

const HOUR: f64 = 3600.0;

pub fn run(file: &Path) -> ExitCode {
    let json =
        fs::read_to_string(file).unwrap_or_else(|err| panic!("read {}: {err}", file.display()));
    let response: Value =
        serde_json::from_str(&json).unwrap_or_else(|err| panic!("parse {}: {err}", file.display()));
    if let Some(errors) = response.get("errors") {
        eprintln!("xtask flow: the query returned errors: {errors}");
        return ExitCode::FAILURE;
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("the clock is after 1970")
        .as_secs();
    print!("{}", report(&response["data"], now as i64));
    ExitCode::SUCCESS
}

/// The report of `data`, the `data` of `flow.graphql`'s response, at `now` (Unix seconds).
fn report(data: &Value, now: i64) -> String {
    let weeks: Vec<u64> = (0..5)
        .map(|week| {
            data[format!("week{week}")]["issueCount"]
                .as_u64()
                .unwrap_or(0)
        })
        .collect();
    let tickets: Vec<Ticket> = nodes(&data["week0"]).filter_map(Ticket::new).collect();
    let cycle: Vec<f64> = tickets.iter().filter_map(|t| t.cycle).collect();
    let lead: Vec<f64> = tickets.iter().map(|t| t.lead).collect();
    let triage: Vec<f64> = tickets.iter().filter_map(|t| t.triage).collect();
    let first_runs: Vec<bool> = tickets.iter().filter_map(|t| t.first_ci_green).collect();
    let green = first_runs.iter().filter(|green| **green).count();
    let pushes: Vec<CiRun> = nodes(&data["merges"])
        .filter_map(|merge| ci_runs(&merge["mergeCommit"]).into_iter().next())
        .collect();
    let failed = pushes.iter().filter(|run| run.failed()).count();
    let red = longest_red(&pushes, now);

    let mut out = String::new();
    let mut line = |text: String| {
        out.push_str(&text);
        out.push('\n');
    };
    line("Flow of the last 7 days".to_owned());
    line(format!(
        "Throughput, ticket pull requests merged per week, newest first: {}",
        weeks
            .iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    ));
    line(format!(
        "Cycle time, ready-for-agent to merge: {}",
        percentiles(&cycle)
    ));
    line(format!(
        "Lead time, creation to merge: {}",
        percentiles(&lead)
    ));
    line(format!(
        "Triage wait, creation to ready-for-agent: {}",
        percentiles(&triage)
    ));
    line(in_progress(&data["repository"]["inProgress"], now));
    line(format!(
        "Green on their first ci run: {green} of {} pull requests{}",
        first_runs.len(),
        share(green, first_runs.len())
    ));
    line(format!(
        "Pushes to master with a failed ci: {failed} of {}; longest red: {:.1} h",
        pushes.len(),
        red
    ));

    if let Some(p85) = percentile(&cycle, 0.85)
        && p85 > CYCLE_P85_LIMIT_HOURS
    {
        line(format!(
            "Alarm: the p85 cycle time is {p85:.1} h, over {CYCLE_P85_LIMIT_HOURS} h."
        ));
    }
    let before = weeks[1..].iter().sum::<u64>() as f64 / 4.0;
    if before > 0.0 && weeks[0] as f64 <= before * (1.0 - THROUGHPUT_DROP) {
        line(format!(
            "Alarm: {} ticket pull requests merged this week, {:.0} % below the {before:.1} a week of the four weeks before.",
            weeks[0],
            (1.0 - weeks[0] as f64 / before) * 100.0
        ));
    }
    if red > RED_LIMIT_HOURS {
        line(format!(
            "Alarm: master was red for {red:.1} h, over {RED_LIMIT_HOURS} h."
        ));
    }
    out
}

/// A ticket pull request merged in the week, with the first issue it closes.
struct Ticket {
    /// Hours from the issue's last `ready-for-agent` before the merge to the merge.
    cycle: Option<f64>,
    /// Hours from the issue's creation to the merge.
    lead: f64,
    /// Hours from the issue's creation to its first `ready-for-agent`.
    triage: Option<f64>,
    /// Whether the earliest `ci` run of the pull request's first commits passed.
    first_ci_green: Option<bool>,
}

impl Ticket {
    fn new(pull_request: &Value) -> Option<Self> {
        let merged = time(&pull_request["mergedAt"])?;
        let issue = nodes(&pull_request["closingIssuesReferences"]).next()?;
        let created = time(&issue["createdAt"])?;
        let ready: Vec<i64> = nodes(&issue["timelineItems"])
            .filter(|event| event["label"]["name"] == "ready-for-agent")
            .filter_map(|event| time(&event["createdAt"]))
            .collect();
        let first_ci_green = nodes(&pull_request["commits"])
            .flat_map(|commit| ci_runs(&commit["commit"]))
            .min_by_key(|run| run.started)
            .map(|run| run.conclusion == "SUCCESS");
        Some(Self {
            cycle: ready
                .iter()
                .filter(|ready| **ready <= merged)
                .max()
                .map(|ready| hours(merged - ready)),
            lead: hours(merged - created),
            triage: ready.iter().min().map(|ready| hours(ready - created)),
            first_ci_green,
        })
    }
}

/// One run of the `ci` check.
struct CiRun {
    conclusion: String,
    started: i64,
    completed: Option<i64>,
}

impl CiRun {
    fn failed(&self) -> bool {
        matches!(
            self.conclusion.as_str(),
            "FAILURE" | "TIMED_OUT" | "STARTUP_FAILURE"
        )
    }
}

/// The `ci` runs of a commit's status check rollup, earliest first.
fn ci_runs(commit: &Value) -> Vec<CiRun> {
    let mut runs: Vec<CiRun> = nodes(&commit["statusCheckRollup"]["contexts"])
        .filter(|context| context["name"] == "ci")
        .filter_map(|run| {
            Some(CiRun {
                conclusion: run["conclusion"].as_str().unwrap_or_default().to_owned(),
                started: time(&run["startedAt"])?,
                completed: time(&run["completedAt"]),
            })
        })
        .collect();
    runs.sort_by_key(|run| run.started);
    runs
}

/// The longest time, in hours, from a failed `ci` run on `master` to the next one that
/// passed, or to `now` if none has passed since. Cancelled runs change nothing.
fn longest_red(pushes: &[CiRun], now: i64) -> f64 {
    let mut runs: Vec<&CiRun> = pushes
        .iter()
        .filter(|run| run.completed.is_some())
        .collect();
    runs.sort_by_key(|run| run.completed);
    let mut longest = 0;
    let mut red_since = None;
    for run in runs {
        let completed = run.completed.expect("filtered above");
        if run.failed() {
            red_since.get_or_insert(completed);
        } else if run.conclusion == "SUCCESS"
            && let Some(since) = red_since.take()
        {
            longest = longest.max(completed - since);
        }
    }
    if let Some(since) = red_since {
        longest = longest.max(now - since);
    }
    hours(longest)
}

fn in_progress(issues: &Value, now: i64) -> String {
    let tickets: Vec<String> = nodes(issues)
        .map(|issue| {
            let number = issue["number"].as_u64().unwrap_or(0);
            let since = nodes(&issue["timelineItems"])
                .filter(|event| event["label"]["name"] == "in-progress")
                .filter_map(|event| time(&event["createdAt"]))
                .max();
            match since {
                Some(since) => format!("#{number} for {:.1} h", hours(now - since)),
                None => format!("#{number}"),
            }
        })
        .collect();
    if tickets.is_empty() {
        "In progress: none".to_owned()
    } else {
        format!("In progress: {}", tickets.join(", "))
    }
}

fn percentiles(values: &[f64]) -> String {
    match (percentile(values, 0.5), percentile(values, 0.85)) {
        (Some(p50), Some(p85)) => {
            format!("p50 {p50:.1} h, p85 {p85:.1} h, of {}", values.len())
        }
        _ => "no ticket".to_owned(),
    }
}

/// The nearest-rank percentile: the smallest value with at least `rank` of the values
/// at or below it.
fn percentile(values: &[f64], rank: f64) -> Option<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let index = ((rank * sorted.len() as f64).ceil() as usize).max(1);
    sorted.get(index - 1).copied()
}

fn share(part: usize, whole: usize) -> String {
    if whole == 0 {
        String::new()
    } else {
        format!(" ({:.0} %)", part as f64 * 100.0 / whole as f64)
    }
}

fn hours(seconds: i64) -> f64 {
    seconds as f64 / HOUR
}

/// The nodes of a GraphQL connection; none when it is missing.
fn nodes(connection: &Value) -> impl Iterator<Item = &Value> {
    connection["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|node| !node.is_null())
}

/// Unix seconds of a GitHub time, `2026-12-14T20:35:57Z`.
fn time(value: &Value) -> Option<i64> {
    let text = value.as_str()?;
    let number = |range: std::ops::Range<usize>| text.get(range)?.parse::<i64>().ok();
    if text.len() != 20 || !text.ends_with('Z') {
        return None;
    }
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    // Days from 1970-01-01 to the date, by Howard Hinnant's `days_from_civil`.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up week, at [`NOW`], whose answers were worked out by hand:
    /// - #10 closes #1: created 05:00, ready 08:00, merged 10:00 on 12-14: lead 5 h,
    ///   cycle 2 h, triage 3 h. Its first `ci` run, on its second commit, failed.
    /// - #11 closes #2: created 12-13 00:00, ready 14:00, merged 12-14 00:00: lead
    ///   24 h, cycle 10 h, triage 14 h; first `ci` run green.
    /// - #12 closes #3: created 10:00, ready 10:30 and again 13:00 and 20:00, merged
    ///   14:00 on 12-12: lead 4 h, cycle 1 h (from 13:00), triage 0.5 h. Its first `ci`
    ///   run, on its second commit but started first, was green.
    /// - #13 closes #4, never ready, merged 6 h after creation: lead 6 h only; no `ci` run.
    /// - Cycle 1, 2, 10; lead 4, 5, 6, 24; triage 0.5, 3, 14: nearest-rank p50 and p85.
    /// - Pushes on 12-14: green 01:00, failed 02:00, cancelled 02:30, green 03:30,
    ///   failed 23:00: 2 of 5 failed; red 1.5 h, then 1 h up to [`NOW`].
    /// - #20 in progress since 12-14 21:00: 3 h. #21 has no `in-progress` event.
    /// - Throughput 4 against 8 a week before: 50 % below.
    const FIXTURE: &str = include_str!("../fixtures/flow.json");

    fn fixture() -> Value {
        serde_json::from_str::<Value>(FIXTURE).expect("the fixture is JSON")["data"].clone()
    }

    /// 2026-12-15T00:00:00Z.
    const NOW: i64 = 1_797_292_800;

    #[test]
    fn times_are_unix_seconds() {
        assert_eq!(time(&Value::from("1970-01-01T00:00:00Z")), Some(0));
        assert_eq!(time(&Value::from("2026-12-15T00:00:00Z")), Some(NOW));
        assert_eq!(
            time(&Value::from("2000-03-01T01:02:03Z")),
            Some(951_872_523)
        );
        assert_eq!(time(&Value::Null), None);
    }

    #[test]
    fn the_report_of_a_known_week() {
        assert_eq!(
            report(&fixture(), NOW),
            "\
Flow of the last 7 days
Throughput, ticket pull requests merged per week, newest first: 4, 10, 8, 6, 8
Cycle time, ready-for-agent to merge: p50 2.0 h, p85 10.0 h, of 3
Lead time, creation to merge: p50 5.0 h, p85 24.0 h, of 4
Triage wait, creation to ready-for-agent: p50 3.0 h, p85 14.0 h, of 3
In progress: #20 for 3.0 h, #21
Green on their first ci run: 2 of 3 pull requests (67 %)
Pushes to master with a failed ci: 2 of 5; longest red: 1.5 h
Alarm: the p85 cycle time is 10.0 h, over 8 h.
Alarm: 4 ticket pull requests merged this week, 50 % below the 8.0 a week of the four weeks before.
Alarm: master was red for 1.5 h, over 1 h.
"
        );
    }

    #[test]
    fn a_quiet_week_raises_no_alarm() {
        let data = serde_json::json!({
            "week0": {"issueCount": 6, "nodes": []},
            "week1": {"issueCount": 8},
            "week2": {"issueCount": 8},
            "week3": {"issueCount": 8},
            "week4": {"issueCount": 8},
            "merges": {"nodes": []},
            "repository": {"inProgress": {"nodes": []}},
        });
        let report = report(&data, NOW);
        assert!(!report.contains("Alarm"), "{report}");
        assert!(report.lines().count() <= 20);
    }

    #[test]
    fn nearest_rank_percentiles() {
        let values = [5.0, 1.0, 4.0, 2.0, 3.0];
        assert_eq!(percentile(&values, 0.5), Some(3.0));
        assert_eq!(percentile(&values, 0.85), Some(5.0));
        assert_eq!(percentile(&[7.0], 0.85), Some(7.0));
        assert_eq!(percentile(&[], 0.5), None);
    }
}
