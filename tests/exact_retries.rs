use repeat_receipt::{exact_retries::exact_retries, Event, EventKind};
use std::process::Command;

fn tool(at_ms: u64, command: &str, output: &str, success: bool) -> Event {
    Event {
        at_ms,
        kind: EventKind::ToolOutput {
            command: command.into(),
            output: output.into(),
            success,
        },
    }
}
fn stream(at: &[u64], output: &str, success: bool) -> Vec<Event> {
    at.iter()
        .map(|&i| tool(i, "synthetic", output, success))
        .collect()
}
#[test]
fn confirms_four_successful_sparse_attempts_including_seed() {
    let got = exact_retries(&stream(&[999, 1100, 1200, 1300], "still pending", true));
    assert_eq!(
        (
            got[0].attempts,
            got[0].start_offset_ms,
            got[0].end_offset_ms,
            got[0].outcome
        ),
        (4, 0, 301, "successful_sparse_output")
    );
}
#[test]
fn records_failed_exact_observations_without_marking_successful_episode() {
    let events = stream(&[1, 2, 3, 4, 5], "synthetic failure", false);
    let got = exact_retries(&events);
    assert_eq!((got[0].outcome, got[0].attempts), ("failed", 5));
    assert!(repeat_receipt::analyze(&events).episodes.is_empty());
}
#[test]
fn three_attempts_do_not_pass_minimum() {
    assert!(exact_retries(&stream(&[10, 20, 30], "still pending", true)).is_empty());
}
#[test]
fn truly_empty_or_blank_output_is_not_evidence() {
    assert!(exact_retries(&stream(&[10, 20, 30, 40], " \n\t", false)).is_empty());
}
#[test]
fn changed_command_text_breaks_streak_even_when_output_equal() {
    let mut events = stream(&[1, 2, 3, 4, 5], "pending", true);
    events[2] = tool(3, "sibling synthetic", "pending", true);
    assert!(exact_retries(&events).is_empty());
}
#[test]
fn changed_output_prevents_false_same_command_streak() {
    let mut events = stream(&[1, 2, 3, 4, 5], "pending", true);
    events[2] = tool(3, "synthetic", "step advanced", true);
    assert!(exact_retries(&events).is_empty());
}
#[test]
fn failed_to_success_status_transition_breaks_streak() {
    let mut events = stream(&[1, 2, 3, 4, 5], "pending", true);
    events[2] = tool(3, "synthetic", "pending", false);
    assert!(exact_retries(&events).is_empty());
}
#[test]
fn progress_flushes_exact_streaks() {
    let mut events = stream(&[1, 2, 4, 5], "quiet", true);
    events.insert(
        2,
        Event {
            at_ms: 3,
            kind: EventKind::Progress,
        },
    );
    assert!(exact_retries(&events).is_empty());
}
#[test]
fn quota_snapshot_is_not_progress_and_not_attributed() {
    let mut events = stream(&[1, 2, 4, 5], "quiet", true);
    events.insert(
        2,
        Event {
            at_ms: 3,
            kind: EventKind::Quota { used_percent: 23.0 },
        },
    );
    let got = exact_retries(&events);
    assert_eq!(got[0].attempts, 4);
    let report = serde_json::to_string(&got).unwrap();
    assert!(!report.contains("23.0"));
}
#[test]
fn exact_adjacent_time_boundary_includes_inclusive_max_only() {
    assert_eq!(
        exact_retries(&stream(&[1, 2, 300002, 300003], "pending", true)).len(),
        1
    );
    assert!(exact_retries(&stream(&[1, 2, 300003, 300004], "pending", true)).is_empty());
}
#[test]
fn output_aliases_cannot_prove_original_byte_equality() {
    let events = (1..5)
        .map(|i| {
            tool(
                i,
                "opaque-command-0000000001",
                "opaque-output-line-0000000001",
                false,
            )
        })
        .collect::<Vec<_>>();
    assert!(exact_retries(&events).is_empty());
}
#[test]
fn substantive_success_does_not_double_count_two_detection_lanes() {
    let events=stream(&[1,2,3,4], "substantive source line alpha\nsubstantive source line bravo\nsubstantive source line charlie",true);
    assert!(exact_retries(&events).is_empty());
    assert_eq!(repeat_receipt::analyze(&events).episodes.len(), 1);
}
#[test]
fn report_opt_in_adds_closed_fields_without_changing_default() {
    let bin = env!("CARGO_BIN_EXE_repeat-receipt");
    let file = format!(
        "{}/fixtures/exact-retries.jsonl",
        env!("CARGO_MANIFEST_DIR")
    );
    let standard = Command::new(bin)
        .args([&file, "--output", "json"])
        .output()
        .unwrap();
    let revised = Command::new(bin)
        .args([&file, "--exact-retries", "--output", "json"])
        .output()
        .unwrap();
    assert!(standard.status.success() && revised.status.success());
    let a: serde_json::Value = serde_json::from_slice(&standard.stdout).unwrap();
    let mut b: serde_json::Value = serde_json::from_slice(&revised.stdout).unwrap();
    let streaks = b
        .as_object_mut()
        .unwrap()
        .remove("exact_retry_streaks")
        .unwrap();
    assert_eq!(a, b);
    assert_eq!(streaks[0]["attempts"], 4);
    assert_eq!(streaks[0]["outcome"], "failed");
    assert_eq!(streaks[1]["outcome"], "successful_sparse_output");
    assert!(!String::from_utf8_lossy(&revised.stdout).contains("synthetic-secret"));
}
#[test]
fn text_cli_explains_expected_polling_and_no_source_payload() {
    let bin = env!("CARGO_BIN_EXE_repeat-receipt");
    let file = format!(
        "{}/fixtures/exact-retries.jsonl",
        env!("CARGO_MANIFEST_DIR")
    );
    let command = Command::new(bin)
        .args([&file, "--exact-retries"])
        .output()
        .unwrap();
    assert!(command.status.success());
    let text = String::from_utf8(command.stdout).unwrap();
    assert!(text.contains("Exact retry candidates (opt-in): 2"));
    assert!(text.contains("Expected polling"));
    assert!(!text.contains("synthetic-secret"));
}
