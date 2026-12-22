use super::*;
use std::io::{self, BufReader, Cursor, Read};

const HEADER: &str = r#"{"schema_version":1,"format":"loopreceipt"}"#;
const PROGRESS: &str = r#"{"at_ms":1,"kind":"progress"}"#;
const TOOL: &str =
    r#"{"at_ms":1,"kind":"tool_output","command":"cargo test","output":"retry","success":false}"#;
const QUOTA: &str = r#"{"at_ms":1,"kind":"quota","used_percent":29.5}"#;

fn trace(lines: &[&str]) -> String {
    lines.join("\n")
}
fn error(source: &str, kind: ErrorKind, line: usize) {
    let got = parse(Cursor::new(source))
        .err()
        .expect("input should not parse");
    assert_eq!(got, ParseError { line, kind });
}

#[test]
fn header_and_progress_are_accepted() {
    let got = parse(Cursor::new(trace(&[HEADER, PROGRESS]))).unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].at_ms, 1);
    assert!(matches!(got[0].kind, EventKind::Progress));
}
#[test]
fn tool_output_stays_available_for_in_memory_comparison() {
    let got = parse(Cursor::new(trace(&[HEADER, TOOL]))).unwrap();
    match &got[0].kind {
        EventKind::ToolOutput {
            command,
            output,
            success,
        } => {
            assert_eq!(command, "cargo test");
            assert_eq!(output, "retry");
            assert!(!success);
        }
        _ => panic!("expected tool output"),
    }
}
#[test]
fn quota_accepts_fractional_percent_without_assigning_tokens() {
    let got = parse(Cursor::new(trace(&[HEADER, QUOTA]))).unwrap();
    assert!(matches!(got[0].kind, EventKind::Quota { used_percent: p } if p == 29.5));
}
#[test]
fn accepts_equal_timestamps_for_batched_events() {
    let got = parse(Cursor::new(trace(&[HEADER, PROGRESS, TOOL, QUOTA]))).unwrap();
    assert!(got.iter().all(|e| e.at_ms == 1));
    assert_eq!(got.len(), 3);
}
#[test]
fn ignores_ascii_blank_lines_and_accepts_crlf() {
    let source = format!(" \t\r\n{HEADER}\r\n\r\n{TOOL}\r\n  ");
    assert_eq!(parse(Cursor::new(source)).unwrap().len(), 1);
}
#[test]
fn accepts_eof_without_final_lf() {
    let source = format!("{HEADER}\n{PROGRESS}");
    assert_eq!(parse(Cursor::new(source)).unwrap()[0].at_ms, 1);
}
#[test]
fn accepts_bytes_split_across_tiny_buffers() {
    let source = trace(&[
        HEADER,
        r#"{"kind":"tool_output","at_ms":0,"success":true,"command":"é","output":"中🚀"}"#,
    ]);
    let got = parse(BufReader::with_capacity(1, Cursor::new(source))).unwrap();
    assert!(
        matches!(&got[0].kind, EventKind::ToolOutput { output,success:true,.. } if output=="中🚀")
    );
}
#[test]
fn missing_header_is_different_from_empty_event_stream() {
    error("", ErrorKind::MissingHeader, 1);
    error(HEADER, ErrorKind::NoEvents, 2);
}
#[test]
fn raw_codex_records_do_not_get_a_synthetic_clock() {
    error(
        r#"{"type":"thread.started","thread_id":"secret-thread"}"#,
        ErrorKind::InvalidHeader,
        1,
    );
}
#[test]
fn rejects_unsupported_schema_version_without_echoing_value() {
    error(
        r#"{"schema_version":12345,"format":"loopreceipt"}"#,
        ErrorKind::UnknownVersion,
        1,
    );
}
#[test]
fn rejects_unknown_format_even_when_version_matches() {
    error(
        r#"{"schema_version":1,"format":"private-provider"}"#,
        ErrorKind::InvalidHeader,
        1,
    );
}
#[test]
fn duplicate_header_fields_are_rejected() {
    error(
        r#"{"schema_version":1,"schema_version":1,"format":"loopreceipt"}"#,
        ErrorKind::InvalidHeader,
        1,
    );
}
#[test]
fn unknown_event_kind_is_explicitly_invalid() {
    error(
        &trace(&[HEADER, r#"{"at_ms":0,"kind":"another-private-kind"}"#]),
        ErrorKind::InvalidEvent,
        2,
    );
}
#[test]
fn unknown_event_payload_fields_fail_instead_of_silently_being_kept() {
    error(
        &trace(&[
            HEADER,
            r#"{"at_ms":0,"kind":"progress","private_hint":"never-print"}"#,
        ]),
        ErrorKind::InvalidEvent,
        2,
    );
}
#[test]
fn quota_rejects_string_percent() {
    error(
        &trace(&[HEADER, r#"{"at_ms":0,"kind":"quota","used_percent":"90"}"#]),
        ErrorKind::InvalidEvent,
        2,
    );
}
#[test]
fn quota_boundaries_are_inclusive() {
    let got = parse(Cursor::new(trace(&[
        HEADER,
        r#"{"at_ms":0,"kind":"quota","used_percent":0}"#,
        r#"{"at_ms":1,"kind":"quota","used_percent":100}"#,
    ])))
    .unwrap();
    assert_eq!(got.len(), 2);
}
#[test]
fn quota_fails_outside_observable_percentage_scale() {
    let low = trace(&[HEADER, r#"{"at_ms":0,"kind":"quota","used_percent":-0.01}"#]);
    let high = trace(&[
        HEADER,
        r#"{"at_ms":0,"kind":"quota","used_percent":100.01}"#,
    ]);
    error(&low, ErrorKind::InvalidQuota, 2);
    error(&high, ErrorKind::InvalidQuota, 2);
}
#[test]
fn requires_real_completion_outcome_for_tool_output() {
    error(
        &trace(&[
            HEADER,
            r#"{"at_ms":0,"kind":"tool_output","command":"echo hello","output":"hello"}"#,
        ]),
        ErrorKind::InvalidEvent,
        2,
    );
}
#[test]
fn legitimate_empty_output_is_not_an_invalid_completion() {
    let got = parse(Cursor::new(trace(&[
        HEADER,
        r#"{"at_ms":0,"kind":"tool_output","command":"true","output":"","success":true}"#,
    ])))
    .unwrap();
    assert!(
        matches!(&got[0].kind, EventKind::ToolOutput{output,success:true,..} if output.is_empty())
    );
}
#[test]
fn empty_command_does_not_become_a_repeat_candidate() {
    error(
        &trace(&[
            HEADER,
            r#"{"at_ms":0,"kind":"tool_output","command":" \t","output":"ok","success":true}"#,
        ]),
        ErrorKind::InvalidEvent,
        2,
    );
}
#[test]
fn refuses_substepping_or_negative_timestamps() {
    error(
        &trace(&[HEADER, r#"{"at_ms":1.5,"kind":"progress"}"#]),
        ErrorKind::InvalidEvent,
        2,
    );
    error(
        &trace(&[HEADER, r#"{"at_ms":-1,"kind":"progress"}"#]),
        ErrorKind::InvalidEvent,
        2,
    );
}
#[test]
fn rejects_time_reversal_across_blank_physical_lines() {
    let input = trace(&[HEADER, TOOL, "", r#"{"at_ms":0,"kind":"progress"}"#]);
    error(&input, ErrorKind::TimeReversed, 4);
}
#[test]
fn rejects_millisecond_timestamps_that_cannot_roundtrip_into_js_reports() {
    error(
        &trace(&[HEADER, r#"{"at_ms":9007199254740992,"kind":"progress"}"#]),
        ErrorKind::InvalidTimestamp,
        2,
    );
}
#[test]
fn invalid_json_reports_position_but_never_payload_or_key() {
    let source = trace(&[
        HEADER,
        "",
        r#"{"kind":"credential=SUPPRESSED","at_ms":"$HOME/private"..."#,
    ]);
    let err = parse(Cursor::new(source)).err().unwrap();
    assert_eq!(err.kind, ErrorKind::InvalidJson);
    assert_eq!(err.line, 3);
    let msg = err.to_string();
    assert!(!msg.contains("credential"));
    assert!(!msg.contains("$HOME"));
    assert!(!msg.contains("SUPPRESSED"));
}
#[test]
fn rejects_invalid_utf8_in_an_ignored_or_sensitive_string() {
    let source = [HEADER.as_bytes(), b"\n{\"at_ms\":0,\"kind\":\"tool_output\",\"command\":\"bad\xff\",\"output\":\"\",\"success\":false}"].concat();
    let err = parse(Cursor::new(source)).err().unwrap();
    assert_eq!(err.kind, ErrorKind::InvalidJson);
}
#[test]
fn refuses_concatenated_records_without_line_boundary() {
    error(
        &format!("{HEADER}\n{PROGRESS}{TOOL}"),
        ErrorKind::InvalidJson,
        2,
    );
}
#[test]
fn max_line_boundary_accepts_exact_size_and_rejects_extra_byte() {
    let limits = Limits {
        line: HEADER.len(),
        ..LIMITS
    };
    assert!(read_loopreceipt(Cursor::new(trace(&[HEADER, PROGRESS])), limits).is_ok());
    let too_wide = trace(&[&format!("{HEADER} "), PROGRESS]);
    assert_eq!(
        read_loopreceipt(Cursor::new(too_wide), limits)
            .err()
            .unwrap()
            .kind,
        ErrorKind::LineTooLong
    );
}
#[test]
fn total_limit_includes_blank_lines_and_delimiters() {
    let minimal = trace(&[HEADER, PROGRESS]);
    let limits = Limits {
        bytes: minimal.len(),
        ..LIMITS
    };
    assert!(read_loopreceipt(Cursor::new(&minimal), limits).is_ok());
    assert_eq!(
        read_loopreceipt(Cursor::new(minimal + "\n"), limits)
            .err()
            .unwrap()
            .kind,
        ErrorKind::TraceTooLarge
    );
}
#[test]
fn excessive_blank_lines_are_capped_even_without_event_payload() {
    let limits = Limits {
        physical_lines: 3,
        ..LIMITS
    };
    let source = trace(&[HEADER, "", "", PROGRESS]);
    assert_eq!(
        read_loopreceipt(Cursor::new(source), limits)
            .err()
            .unwrap()
            .kind,
        ErrorKind::TooManyLines
    );
}
#[test]
fn event_count_excludes_header_and_whitespace_and_stops_just_before_overflow() {
    let limits = Limits {
        events: 1,
        ..LIMITS
    };
    assert!(read_loopreceipt(Cursor::new(trace(&[HEADER, "", PROGRESS, " "])), limits).is_ok());
    assert_eq!(
        read_loopreceipt(Cursor::new(trace(&[HEADER, "", PROGRESS, TOOL])), limits)
            .err()
            .unwrap(),
        ParseError {
            line: 4,
            kind: ErrorKind::TooManyEvents
        }
    );
}
#[test]
fn read_failure_is_not_reproduced_in_stderr() {
    struct SecretError;
    impl Read for SecretError {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("/home/alice/never-log"))
        }
    }
    let err = parse(BufReader::new(SecretError)).err().unwrap();
    assert_eq!(err.kind, ErrorKind::Io);
    assert!(!err.to_string().contains("alice"));
}
#[test]
fn interrupted_reads_can_recover_without_losing_a_line() {
    struct InterruptedOnce(bool, Cursor<String>);
    impl Read for InterruptedOnce {
        fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
            if !self.0 {
                self.0 = true;
                return Err(io::ErrorKind::Interrupted.into());
            }
            self.1.read(output)
        }
    }
    let reader = InterruptedOnce(false, Cursor::new(trace(&[HEADER, PROGRESS])));
    assert_eq!(parse(BufReader::new(reader)).unwrap().len(), 1);
}
