use super::*;
use crate::{parse::parse, Event, EventKind};
use serde_json::json;
use std::io::Cursor;

const A: &str = "/home/alice\tthree private strings A";
const B: &str = "ghp_syntheticNotARealToken_PRIVATE";
const C: &str = "private output content with a third distinct line";
const D: &str = "different private output line after this";
const COMMAND: &str = "cat /home/alice/.private";
fn sample(command: &str, output: &str, status: &str, code: Option<i32>) -> String {
    json!({"type":"item.completed","item":{"type":"command_execution","id":"secret-id","command":command,
        "aggregated_output":output,"exit_code":code,"status":status}}).to_string()
}
fn native_trace(lines: &[String]) -> String {
    lines.join("\n")
}
fn mapped(lines: &[String]) -> Vec<Event> {
    let bytes = normalize(Cursor::new(native_trace(lines)), || 500).unwrap();
    parse(Cursor::new(bytes)).unwrap()
}

#[test]
fn ignores_completion_updates_and_related_non_command_content() {
    let command = sample(COMMAND, A, "completed", Some(0));
    let first = command.replace("item.completed", "item.started");
    let second = command.replace("item.completed", "item.updated");
    let result = mapped(&[first, second, command]);
    assert_eq!(result.len(), 1);
}
#[test]
fn protocol_usage_is_not_a_quota_measurement() {
    let usage = json!({"type":"turn.completed","usage":{"input_tokens":300,"output_tokens":42}})
        .to_string();
    let result = mapped(&[usage, sample(COMMAND, A, "completed", Some(0))]);
    assert_eq!(result.len(), 1);
    assert!(matches!(
        result[0].kind,
        EventKind::ToolOutput { success: true, .. }
    ));
}
#[test]
fn only_completed_nonempty_file_change_is_progress() {
    let change = |status: &str, path: &str| {
        json!({"type":"item.completed","item":{"type":"file_change","status":status,
        "changes":[{"path":path,"kind":"update"}]}})
        .to_string()
    };
    let result=mapped(&[change("failed",COMMAND),change("completed",COMMAND),
        json!({"type":"item.completed","item":{"type":"file_change","status":"completed","changes":[]}}).to_string(),
        sample(COMMAND,A,"completed",Some(0))]);
    assert_eq!(result.len(), 2);
    assert!(matches!(result[0].kind, EventKind::Progress));
}
#[test]
fn ignored_declined_unfinished_and_exitless_tools_cannot_look_like_retries() {
    let result = mapped(&[
        sample(COMMAND, A, "declined", Some(7)),
        sample(COMMAND, A, "in_progress", Some(7)),
        sample(COMMAND, A, "failed", None),
        sample(COMMAND, A, "completed", Some(0)),
    ]);
    assert_eq!(result.len(), 1);
}
#[test]
fn repeated_source_lines_share_the_same_anonymous_label_in_different_commands() {
    let result = mapped(&[
        sample(COMMAND, &[A, B, C].join("\n"), "completed", Some(0)),
        sample(
            "ls private-folder",
            &[A, B, D].join("\n"),
            "completed",
            Some(0),
        ),
    ]);
    match (&result[0].kind, &result[1].kind) {
        (
            EventKind::ToolOutput {
                command: a,
                output: p,
                ..
            },
            EventKind::ToolOutput {
                command: b,
                output: q,
                ..
            },
        ) => {
            assert_ne!(a, b);
            let p = p.lines().collect::<Vec<_>>();
            let q = q.lines().collect::<Vec<_>>();
            assert_eq!(p[..2], q[..2]);
            assert_ne!(p[2], q[2]);
        }
        _ => panic!("expected anonymized tool events"),
    }
}
#[test]
fn trimmed_equal_commands_keep_the_same_label() {
    let result = mapped(&[
        sample(COMMAND, A, "completed", Some(0)),
        sample(&format!("  {COMMAND}\t"), A, "completed", Some(0)),
    ]);
    assert!(matches!((&result[0].kind,&result[1].kind),
      (EventKind::ToolOutput{command:a,..},EventKind::ToolOutput{command:b,..}) if a==b));
}
#[test]
fn short_noise_does_not_turn_into_a_comparable_long_line() {
    let result = mapped(&[sample(
        COMMAND,
        &format!("noise\n {A}\t"),
        "completed",
        Some(0),
    )]);
    assert!(
        matches!(&result[0].kind,EventKind::ToolOutput{output,..} if output.lines().count()==1 && output.chars().count()>=MIN_LINE_CHARS)
    );
}
#[test]
fn preserves_original_unicode_character_filter_not_utf8_byte_length() {
    let short = "🚀".repeat(MIN_LINE_CHARS - 1);
    let eligible = "文".repeat(MIN_LINE_CHARS);
    let result = mapped(&[sample(
        COMMAND,
        &format!("{short}\n{eligible}"),
        "completed",
        Some(0),
    )]);
    assert!(
        matches!(&result[0].kind,EventKind::ToolOutput{output,..} if output.lines().count()==1)
    );
}
#[test]
fn never_emits_hidden_paths_ids_or_source_line_content_in_stdout() {
    let source = sample(COMMAND, &[A, B, C, D].join("\n"), "completed", Some(0));
    let data = normalize(Cursor::new(source), || 0).unwrap();
    let text = std::str::from_utf8(&data).unwrap();
    for sensitive in [
        A,
        B,
        C,
        D,
        COMMAND,
        "secret-id",
        "/home/alice",
        "private-folder",
    ] {
        assert!(!text.contains(sensitive));
    }
}
#[test]
fn malformed_trailing_record_makes_entire_normalization_unavailable() {
    let source = native_trace(&[
        sample(COMMAND, A, "completed", Some(0)),
        "not valid \"/private/token\"".into(),
    ]);
    let mut out = Vec::new();
    let error = normalize_live(Cursor::new(source), &mut out).unwrap_err();
    assert!(out.is_empty());
    assert_eq!(error.line, 2);
    assert!(!error.to_string().contains("/private/token"));
}
#[test]
fn nonzero_status_is_retained_as_failure_without_emitting_raw_failure() {
    let result = mapped(&[sample(COMMAND, A, "failed", Some(9))]);
    assert!(
        matches!(&result[0].kind,EventKind::ToolOutput{success:false,output,..} if output.is_empty())
    );
}
#[test]
fn rejects_empty_or_only_reasoning_stream_as_insufficient_source() {
    let native =
        r#"{"type":"item.completed","item":{"id":"private","type":"reasoning","text":"ignore"}} "#;
    assert_eq!(
        normalize(Cursor::new(native), || 1).unwrap_err().kind,
        ErrorKind::NoCompletedCommands
    );
}
#[test]
fn explicit_capture_clock_is_millisecond_precision_and_nondecreasing() {
    let source = native_trace(&[
        sample(COMMAND, A, "completed", Some(0)),
        sample(COMMAND, A, "completed", Some(0)),
    ]);
    let mut times = [20, 30].into_iter();
    let raw = normalize(Cursor::new(&source), || times.next().unwrap()).unwrap();
    let parsed = parse(Cursor::new(raw)).unwrap();
    assert_eq!((parsed[0].at_ms, parsed[1].at_ms), (20, 30));
    let mut reversed = [20, 19].into_iter();
    assert_eq!(
        normalize(Cursor::new(source), || reversed.next().unwrap())
            .unwrap_err()
            .kind,
        ErrorKind::TimeReversed
    );
}
#[test]
fn repeated_output_heuristic_stays_the_same_after_conversion() {
    let output = [A, B, C, D].join("\n");
    let source = (1..=4)
        .map(|n| sample(&format!("{COMMAND} {n}"), &output, "completed", Some(0)))
        .collect::<Vec<_>>();
    let converted = mapped(&source);
    let original = (1..=4)
        .map(|n| Event {
            at_ms: 500,
            kind: EventKind::ToolOutput {
                command: format!("{COMMAND} {n}"),
                output: output.clone(),
                success: true,
            },
        })
        .collect::<Vec<_>>();
    let reference = crate::analyze(&original);
    let result = crate::analyze(&converted);
    assert_eq!(
        serde_json::to_value(result).unwrap(),
        serde_json::to_value(reference).unwrap()
    );
}
