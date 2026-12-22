use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const HEADER: &str = "{\"schema_version\":1,\"format\":\"loopreceipt\"}";
const NOTICE: &str = "DUMMY_LOCAL_PAYLOAD_ONLY";
const BASE: [&str; 4] = [
    "palette.primary = sample-azure-on-dark",
    "layout.gutter = sixteen-fictitious-units",
    "card.outline = sample-bright-neutral-blue",
    "badge.visible = true for example materials",
];

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_repeat-receipt"))
}

fn fixture(name: &str) -> Output {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(name);
    cli()
        .arg(p)
        .args(["--output", "json"])
        .output()
        .expect("fixture CLI process")
}

fn stdin_output(rows: &[Value], format: &str) -> Output {
    let body = format!(
        "{HEADER}\n{}\n",
        rows.iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    );
    let mut child = cli()
        .args(["-", "--output", format])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("stdin CLI process");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(body.as_bytes())
        .expect("synthetic stdin");
    child.wait_with_output().expect("CLI output")
}

fn report(run: Output) -> Value {
    assert!(
        run.status.success(),
        "expected successful analysis: {}",
        String::from_utf8_lossy(&run.stderr),
    );
    serde_json::from_slice(&run.stdout).expect("report JSON")
}

fn episodes(report: &Value) -> &[Value] {
    report["episodes"]
        .as_array()
        .expect("report episodes")
        .as_slice()
}

fn out(at_ms: u64, command: &str, lines: &str, success: bool) -> Value {
    json!({ "at_ms": at_ms, "kind": "tool_output", "command": command, "output": lines,
        "success": success })
}

fn quota(at_ms: u64, used_percent: u32) -> Value {
    json!({ "at_ms": at_ms, "kind":"quota", "used_percent": used_percent })
}

fn burst(base_ms: u64, count: u64, gap_ms: u64, output: &str) -> Vec<Value> {
    (0..count)
        .map(|n| {
            out(
                base_ms + n * gap_ms,
                &format!("synthetic file read {}", n),
                output,
                true,
            )
        })
        .collect()
}

fn distinct_text(n: usize) -> String {
    (0..4)
        .map(|k| format!("Concise but substantial synthetic item {n}, line {k}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn embedded_demo_matches_the_documented_demo_fixture() {
    let embedded = report(cli().args(["--demo", "--output", "json"]).output().unwrap());
    let from_file = report(fixture("demo.jsonl"));
    assert_eq!(embedded, from_file);
    assert_eq!(episodes(&embedded).len(), 1);
}

#[test]
fn canonical_fixture_flags_equivalent_reads_despite_distinct_commands() {
    let r = report(fixture("repeated-read.jsonl"));
    assert_eq!(r["outputs_considered"], 4);
    let ep = episodes(&r);
    assert_eq!(ep.len(), 1);
    assert_eq!(ep[0]["repeated_outputs"], 3);
    assert_eq!(ep[0]["distinct_commands"], 4);
    assert_eq!(ep[0]["min_shared_ratio"], 1.0);
}

#[test]
fn normal_distinct_reads_are_not_flagged_by_volume_alone() {
    let r = report(fixture("normal-progress.jsonl"));
    assert!(episodes(&r).is_empty());
    assert_eq!(r["outputs_considered"], 6);
    assert_eq!(r["processed_events"], 7);
}

#[test]
fn formatter_and_empty_boilerplate_are_not_comparable() {
    let r = report(fixture("boilerplate.jsonl"));
    assert_eq!(r["outputs_considered"], 0);
    assert_eq!(r["insufficient_outputs"], 7);
    assert!(episodes(&r).is_empty());
}

#[test]
fn substantial_but_failed_commands_are_not_successful_repeat_evidence() {
    let r = report(fixture("failures.jsonl"));
    assert_eq!(r["failed_outputs"], 5);
    assert_eq!(r["outputs_considered"], 1);
    assert!(episodes(&r).is_empty());
}

#[test]
fn explicit_progress_splits_two_repeat_streaks_before_the_threshold() {
    let r = report(fixture("progress-boundaries.jsonl"));
    assert_eq!(r["outputs_considered"], 7);
    assert!(episodes(&r).is_empty());
}

#[test]
fn an_unknown_event_kind_is_a_usage_error_not_an_empty_report() {
    let run = fixture("unknown-event.jsonl");
    assert_eq!(run.status.code(), Some(2));
    assert!(run.stdout.is_empty());
    assert!(!run.stderr.is_empty());
}

#[test]
fn physically_malformed_json_cannot_produce_a_partial_verdict() {
    let run = fixture("malformed-event.jsonl");
    assert_eq!(run.status.code(), Some(2));
    assert!(run.stdout.is_empty());
    assert!(!run.stderr.is_empty());
}

#[test]
fn exact_three_quarters_shared_line_ratio_is_inclusive() {
    let mut rows = vec![out(1000, "seed", &BASE.join("\n"), true)];
    for i in 1..=3 {
        let output = format!(
            "{}\nSubstantive unique added output line {i}",
            BASE[..3].join("\n")
        );
        rows.push(out(
            1000 + i * 100,
            &format!("different read {i}"),
            &output,
            true,
        ));
    }
    let r = report(stdin_output(&rows, "json"));
    assert_eq!(episodes(&r).len(), 1);
    assert_eq!(episodes(&r)[0]["min_shared_ratio"], 0.75);
}

#[test]
fn half_shared_lines_do_not_count_even_if_boilerplate_is_long() {
    let rows = (0..5)
        .map(|i| {
            let text = format!(
                "{}\nNew synthetic note independent {i}\nIndependent line group two, number {i}",
                BASE[..2].join("\n")
            );
            out(1000 + i * 100, "read", &text, true)
        })
        .collect::<Vec<_>>();
    let r = report(stdin_output(&rows, "json"));
    assert_eq!(r["outputs_considered"], 5);
    assert!(episodes(&r).is_empty());
}

#[test]
fn line_matching_ignores_indentation_and_blank_lines() {
    let plain = BASE.join("\n");
    let indented = BASE
        .iter()
        .map(|line| format!("  {line}\t"))
        .collect::<Vec<_>>()
        .join("\n\n");
    let rows = (0..4)
        .map(|i| {
            out(
                i * 1000,
                "mixed formatting read",
                if i % 2 == 0 { &plain } else { &indented },
                true,
            )
        })
        .collect::<Vec<_>>();
    let r = report(stdin_output(&rows, "json"));
    assert_eq!(episodes(&r)[0]["repeated_outputs"], 3);
    assert_eq!(episodes(&r)[0]["min_shared_ratio"], 1.0);
}

#[test]
fn line_length_gate_uses_unicode_characters_not_bytes_at_boundary() {
    let text = ["甲", "乙", "丙"]
        .iter()
        .map(|label| format!("{}{label}", "界".repeat(23)))
        .collect::<Vec<_>>()
        .join("\n");
    let r = report(stdin_output(&burst(1000, 4, 100, &text), "json"));
    assert_eq!(r["outputs_considered"], 4);
    assert_eq!(episodes(&r).len(), 1);
}

#[test]
fn a_multibyte_line_under_character_gate_stays_insufficient() {
    let text = ["甲", "乙", "丙"]
        .iter()
        .map(|label| format!("{}{label}", "界".repeat(22)))
        .collect::<Vec<_>>()
        .join("\n");
    let r = report(stdin_output(&burst(1000, 4, 100, &text), "json"));
    assert_eq!(r["insufficient_outputs"], 4);
    assert!(episodes(&r).is_empty());
}

#[test]
fn one_baseline_and_only_two_repeats_are_below_episode_threshold() {
    let r = report(stdin_output(&burst(1000, 3, 100, &BASE.join("\n")), "json"));
    assert_eq!(r["outputs_considered"], 3);
    assert!(episodes(&r).is_empty());
}

#[test]
fn identical_reads_farther_apart_than_window_do_not_join() {
    let r = report(stdin_output(
        &burst(1000, 5, 300_001, &BASE.join("\n")),
        "json",
    ));
    assert_eq!(r["outputs_considered"], 5);
    assert!(episodes(&r).is_empty());
}

#[test]
fn a_nonqualifying_comparable_output_breaks_an_incomplete_streak() {
    let text = BASE.join("\n");
    let mut rows = burst(1000, 3, 100, &text);
    rows.push(out(
        1400,
        "investigate different file",
        &distinct_text(9),
        true,
    ));
    rows.push(out(1500, "return to original file", &text, true));
    let r = report(stdin_output(&rows, "json"));
    assert_eq!(r["outputs_considered"], 5);
    assert!(episodes(&r).is_empty());
}

#[test]
fn incomparable_events_do_not_fake_or_interrupt_successful_evidence() {
    let text = BASE.join("\n");
    let mut rows = burst(1000, 3, 100, &text);
    rows.push(out(1400, "failed tool", &text, false));
    rows.push(out(1500, "short tool", "ok", true));
    rows.push(out(1600, "third substantive repeat", &text, true));
    let r = report(stdin_output(&rows, "json"));
    assert_eq!(r["failed_outputs"], 1);
    assert_eq!(r["insufficient_outputs"], 1);
    assert_eq!(episodes(&r)[0]["repeated_outputs"], 3);
}

#[test]
fn numeric_report_never_repeats_commands_or_result_content() {
    let content = format!("{NOTICE}\n{}", BASE.join("\n"));
    let rows = (0..4)
        .map(|i| out(1000 + i * 100, NOTICE, &content, true))
        .collect::<Vec<_>>();
    let result = stdin_output(&rows, "json");
    assert!(result.status.success());
    let stdout = String::from_utf8(result.stdout).unwrap();
    assert!(!stdout.contains(NOTICE));
    assert!(!stdout.contains(BASE[0]));
}

#[test]
fn text_report_does_not_echo_private_local_payload() {
    let content = format!("{NOTICE}\n{}", BASE.join("\n"));
    let rows = (0..4)
        .map(|i| out(1000 + i * 100, NOTICE, &content, true))
        .collect::<Vec<_>>();
    let result = stdin_output(&rows, "text");
    assert!(result.status.success());
    assert!(!result.stdout.is_empty());
    let stdout = String::from_utf8(result.stdout).unwrap();
    assert!(!stdout.contains(NOTICE));
    assert!(!stdout.contains(BASE[1]));
}

#[test]
fn absent_quota_samples_remain_unavailable() {
    let r = report(fixture("repeated-read.jsonl"));
    let e = &episodes(&r)[0];
    assert!(e.get("quota_start_percent").is_none_or(Value::is_null));
    assert!(e.get("quota_end_percent").is_none_or(Value::is_null));
}

#[test]
fn observed_quota_samples_use_only_values_before_endpoints() {
    let mut rows = vec![quota(1000, 11)];
    rows.extend(burst(1100, 3, 100, &BASE.join("\n")));
    rows.push(quota(1350, 17));
    rows.push(out(1400, "final repeated read", &BASE.join("\n"), true));
    rows.push(quota(1500, 99));
    let r = report(stdin_output(&rows, "json"));
    let e = &episodes(&r)[0];
    assert_eq!(e["quota_start_percent"].as_f64(), Some(11.0));
    assert_eq!(e["quota_end_percent"].as_f64(), Some(17.0));
}

#[test]
fn last_twenty_comparable_outputs_evict_an_older_candidate() {
    let text = BASE.join("\n");
    let mut rows = vec![out(1000, "old anchor", &text, true)];
    for i in 0..20 {
        rows.push(out(
            1100 + i as u64 * 100,
            "unrelated read",
            &distinct_text(i),
            true,
        ));
    }
    rows.extend(burst(3200, 3, 100, &text));
    let r = report(stdin_output(&rows, "json"));
    assert_eq!(r["outputs_considered"], 24);
    assert!(episodes(&r).is_empty());
}

/// Exercise both user-facing binaries with synthetic events streamed through stdin,
/// not a saved/replayed session and not a test invoking Codex.
#[test]
fn explicitly_authorized_native_shape_pipe_is_anonymous_and_still_detects_repeats() {
    const FAKE_COMMAND: &str = "DUMMY_COMMAND_LABEL_ONLY";
    const FAKE_PATH: &str = "synthetic-private-filename.txt";
    let raw_content = format!("{NOTICE}\n{}", BASE.join("\n"));
    let command = |name: String, text: &str, exit_code: i32, status: &str| {
        json!({
            "type":"item.completed",
            "item":{"type":"command_execution", "command":name, "aggregated_output":text,
                "exit_code":exit_code, "status":status}
        })
    };
    let mut events = vec![json!({"type":"thread.started","thread_id":"not-a-real-thread"})];
    for i in 0..4 {
        events.push(command(
            format!("{FAKE_COMMAND}:{i}"),
            &raw_content,
            0,
            "completed",
        ));
    }
    events.push(command(
        format!("{FAKE_COMMAND}:test"),
        "PASS",
        0,
        "completed",
    ));
    events.push(command(
        format!("{FAKE_COMMAND}:failed"),
        &raw_content,
        2,
        "failed",
    ));
    events.push(json!({
        "type":"item.completed",
        "item":{"type":"agent_message","text":"Invented assistant reply"}
    }));
    events.push(json!({
        "type":"item.completed",
        "item":{"type":"file_change","status":"completed","changes":[{"path":FAKE_PATH,"kind":"update"}]}
    }));
    let native = events
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";

    fn through_stdin(mut command: Command, bytes: &[u8]) -> Output {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start local pipeline stage");
        child
            .stdin
            .take()
            .expect("pipe stage stdin")
            .write_all(bytes)
            .expect("synthetic stream");
        child.wait_with_output().expect("stage output")
    }

    let mut normalizer = Command::new(env!("CARGO_BIN_EXE_repeat-receipt-codex-normalize"));
    normalizer.arg("--live");
    let normalized = through_stdin(normalizer, native.as_bytes());
    assert!(
        normalized.status.success(),
        "{}",
        String::from_utf8_lossy(&normalized.stderr)
    );
    let normalized_text = String::from_utf8_lossy(&normalized.stdout);
    assert!(normalized_text.starts_with(HEADER));
    for marker in [
        NOTICE,
        FAKE_COMMAND,
        FAKE_PATH,
        "Invented assistant reply",
        BASE[0],
    ] {
        assert!(
            !normalized_text.contains(marker),
            "raw fixture marker leaked"
        );
    }

    let mut analyzer = cli();
    analyzer.args(["-", "--output", "json"]);
    let r = report(through_stdin(analyzer, &normalized.stdout));
    assert_eq!(r["processed_events"], 7);
    assert_eq!(r["outputs_considered"], 4);
    assert_eq!(r["failed_outputs"], 1);
    assert_eq!(r["insufficient_outputs"], 1);
    let ep = episodes(&r);
    assert_eq!(ep.len(), 1);
    assert_eq!(ep[0]["repeated_outputs"], 3);
    assert_eq!(ep[0]["distinct_commands"], 4);
}
