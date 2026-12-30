use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn receipt(name: &str, exact: bool, gate: bool) -> (i32, Value) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_repeat-receipt"));
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures").join(name);
    command.arg(fixture).args(["--output", "json"]);
    if exact {
        command.arg("--exact-retries");
    }
    if gate {
        command.arg("--fail-on-candidates");
    }
    let output = command.output().expect("run synthetic fixture");
    assert!(output.stderr.is_empty(), "unexpected error on synthetic fixture");
    (
        output.status.code().expect("portable exit status"),
        serde_json::from_slice(&output.stdout).expect("complete aggregate receipt"),
    )
}

#[test]
fn one_explicit_progress_marker_splits_both_detection_lanes() {
    const UNSPLIT: &str = "progress-pair-unsplit.jsonl";
    const SPLIT: &str = "progress-pair-split.jsonl";
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures");
    let without = fs::read_to_string(fixtures.join(UNSPLIT)).unwrap();
    let with = fs::read_to_string(fixtures.join(SPLIT)).unwrap();
    let marker = r#"{"kind":"progress","at_ms":350}"#;
    assert_eq!(with.lines().filter(|row| *row == marker).count(), 1);
    assert_eq!(
        with.lines().filter(|row| *row != marker).collect::<Vec<_>>(),
        without.lines().collect::<Vec<_>>(),
    );

    for (name, event_count, expected_episodes, expected_streaks, gate_status) in [
        (UNSPLIT, 8, 1, 1, 1),
        (SPLIT, 9, 0, 0, 0),
    ] {
        let (plain_status, plain) = receipt(name, false, false);
        let (exact_status, exact) = receipt(name, true, false);
        assert_eq!((plain_status, exact_status), (0, 0));
        assert_eq!(plain["processed_events"], event_count);
        assert_eq!(plain["outputs_considered"], 4);
        assert_eq!(plain["insufficient_outputs"], 4);
        assert_eq!(plain["failed_outputs"], 0);
        assert!(plain.get("exact_retry_streaks").is_none());
        let episodes = plain["episodes"].as_array().unwrap();
        let streaks = exact["exact_retry_streaks"].as_array().unwrap();
        assert_eq!(episodes.len(), expected_episodes);
        assert_eq!(streaks.len(), expected_streaks);
        if name == UNSPLIT {
            assert_eq!(episodes[0]["repeated_outputs"], 3);
            assert_eq!(episodes[0]["distinct_commands"], 4);
            assert_eq!(streaks[0], serde_json::json!({
                "start_offset_ms": 200,
                "end_offset_ms": 500,
                "attempts": 4,
                "outcome": "successful_sparse_output"
            }));
        }
        let mut exact_without_streaks = exact.clone();
        exact_without_streaks.as_object_mut().unwrap().remove("exact_retry_streaks");
        assert_eq!(exact_without_streaks, plain);
        // The optional gate changes only exit status, not either receipt.
        assert_eq!(receipt(name, false, true), (gate_status, plain));
        assert_eq!(receipt(name, true, true), (gate_status, exact));
    }
}
