use std::process::{Command, Output};

fn run(fixture: &str, mode: &str, exact: bool, gate: bool) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_repeat-receipt"));
    command.args([
        format!("{}/fixtures/{fixture}", env!("CARGO_MANIFEST_DIR")),
        "--output".to_owned(),
        mode.to_owned(),
    ]);
    if exact {
        command.arg("--exact-retries");
    }
    if gate {
        command.arg("--fail-on-candidates");
    }
    command.output().unwrap()
}

#[test]
fn gate_does_not_change_reports_or_default_status() {
    for (fixture, exact, expected) in [
        ("normal-progress.jsonl", false, 0),
        ("normal-progress.jsonl", true, 0),
        ("repeated-read.jsonl", false, 1),
        ("repeated-read.jsonl", true, 1),
        ("exact-retries.jsonl", false, 0),
        ("exact-retries.jsonl", true, 1),
    ] {
        for mode in ["text", "json"] {
            let ordinary = run(fixture, mode, exact, false);
            let gated = run(fixture, mode, exact, true);
            assert_eq!(ordinary.status.code(), Some(0), "{fixture} {mode}");
            assert_eq!(gated.status.code(), Some(expected), "{fixture} {mode}");
            assert_eq!(ordinary.stdout, gated.stdout, "{fixture} {mode}");
            assert_eq!(ordinary.stderr, gated.stderr, "{fixture} {mode}");
            assert!(!gated.stdout.is_empty());
            assert!(!String::from_utf8_lossy(&gated.stdout).contains("synthetic-secret"));
        }
    }
}

#[test]
fn malformed_input_is_not_a_gate_failure_or_success() {
    for mode in ["text", "json"] {
        for exact in [false, true] {
            for gate in [false, true] {
                let result = run("malformed-event.jsonl", mode, exact, gate);
                assert_eq!(result.status.code(), Some(2));
                assert!(result.stdout.is_empty());
                assert!(!result.stderr.is_empty());
            }
        }
    }
}

#[test]
fn repeated_gate_flag_is_rejected() {
    let result = Command::new(env!("CARGO_BIN_EXE_repeat-receipt"))
        .args(["--demo", "--fail-on-candidates", "--fail-on-candidates"])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(2));
    assert!(result.stdout.is_empty());
}

#[test]
fn requested_gate_rejects_closed_report_pipe() {
    // Hold the child at its explicit stdin input until its report pipe has
    // no reader. The requested policy must not pass a missing report.
    use std::io::Write;
    use std::process::Stdio;
    let mut child = Command::new(env!("CARGO_BIN_EXE_repeat-receipt"))
        .args(["-", "--output", "json", "--fail-on-candidates"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    child
        .stdin
        .take()
        .unwrap()
        .write_all(include_bytes!("../fixtures/normal-progress.jsonl"))
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("cannot write the report"));
}
