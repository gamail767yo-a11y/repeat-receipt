use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Output, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_repeat-receipt");
const URL: &str = "https://synthetic-private.invalid/no-share";
const PATH: &str = "/synthetic/private/path/no-share.toml";
const TOKEN_MARKER: &str = "SYNTHETIC_CREDENTIAL_MARKER_DO_NOT_SHARE";

fn run_stdin(data: &str, format: &str) -> Output {
    let mut child = Command::new(BIN)
        .args(["-", "--output", format])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(data.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn trace(origin: u64, prefix: &str, command_prefix: &str) -> String {
    let mut events = vec![
        json!({"schema_version":1,"format":"loopreceipt"}),
        json!({"at_ms":origin,"kind":"quota","used_percent":11.5}),
    ];
    let lines = (0..4)
        .map(|n| format!("{prefix} — example comparison record number {n} quite long"))
        .collect::<Vec<_>>()
        .join("\n");
    for n in 0..4 {
        events.push(json!({
            "at_ms": origin + 250 * (n+1),
            "kind":"tool_output",
            "command": format!("{command_prefix} #{n}"),
            "output":lines,
            "success":true,
        }));
    }
    events
        .into_iter()
        .map(|event| event.to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn explicit_input_outputs_never_contain_raw_commands_traces_or_credentials() {
    let origin = 1_700_123_456_789;
    let content = format!("{TOKEN_MARKER} {URL} raw-content-only \u{001b}");
    let command = format!("cat {PATH}");
    let input = trace(origin, &content, &command);
    for fmt in ["json", "text"] {
        let out = run_stdin(&input, fmt);
        assert_eq!(out.status.code(), Some(0));
        assert!(out.stderr.is_empty());
        let report = String::from_utf8(out.stdout).unwrap();
        for needle in [
            TOKEN_MARKER,
            URL,
            PATH,
            "raw-content-only",
            "cat ",
            &origin.to_string(),
        ] {
            assert!(!report.contains(needle), "report exposed: {needle}");
        }
        assert!(!report.contains('\u{001b}'));
        assert!(report.contains("250"));
        assert!(report.contains("1000"));
    }
}

#[test]
fn changing_every_sensitive_literal_but_preserving_overlap_changes_no_receipt_bytes() {
    let a = trace(101, TOKEN_MARKER, PATH);
    let b = trace(
        101,
        "unrelated second long marker",
        "completely different command prefix",
    );
    let one = run_stdin(&a, "json");
    let two = run_stdin(&b, "json");
    assert!(one.status.success() && two.status.success());
    assert_eq!(one.stdout, two.stdout);
    let doc: Value = serde_json::from_slice(&one.stdout).unwrap();
    let episodes = doc["episodes"].as_array().unwrap();
    assert_eq!(episodes.len(), 1);
    assert_eq!(episodes[0]["distinct_commands"], 4);
    assert_eq!(episodes[0]["repeated_outputs"], 3);
}

#[test]
fn shifted_absolute_epoch_has_identical_serialized_output() {
    let zero = trace(0, "generated test sequence", "test command family");
    let shifted = trace(
        1_700_123_456_789,
        "generated test sequence",
        "test command family",
    );
    let output = run_stdin(&zero, "json");
    let later = run_stdin(&shifted, "json");
    assert!(output.status.success() && later.status.success());
    assert_eq!(output.stdout, later.stdout);
}

#[test]
fn malformed_event_error_is_static_and_writes_no_receipt() {
    let input = format!("{{\"schema_version\":1,\"format\":\"loopreceipt\"}}\n{{\"kind\":\"{TOKEN_MARKER}\",\"command\":\"{PATH}\"");
    let issue = run_stdin(&input, "json");
    assert_eq!(issue.status.code(), Some(2));
    assert!(issue.stdout.is_empty());
    let error = String::from_utf8(issue.stderr).unwrap();
    assert!(error.contains("line 2"));
    for forbidden in [TOKEN_MARKER, PATH, "command"] {
        assert!(!error.contains(forbidden));
    }
}

#[test]
fn bundled_demo_emits_safe_counts_and_quota_not_the_fixture_cmdline() {
    let out = Command::new(BIN)
        .args(["--demo", "--output", "text"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let summary = String::from_utf8(out.stdout).unwrap();
    assert!(summary.contains("Candidate episodes: 1"));
    assert!(summary.contains("start 11.00%; end 18.00%"));
    assert!(!summary.contains("sample/theme.ini"));
    assert!(!summary.contains("sample-azure"));
}
