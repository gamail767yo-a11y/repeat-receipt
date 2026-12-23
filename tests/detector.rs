use repeat_receipt::{analyze, Event, EventKind};

const A: &str = "Alpha sentinel output occupies a whole line\nBeta sentinel output occupies a whole line\nGamma sentinel output occupies a whole line";
const B: &str = "One entirely novel observation of the host\nTwo entirely novel observations of the host\nThree entirely novel observations of the host";
const C: &str = "And a new Fourth line about the configuration";
const D: &str = "Also fifth distinct record from downstream";

fn event(at_ms: u64, command: &str, output: &str) -> Event {
    Event {
        at_ms,
        kind: EventKind::ToolOutput {
            command: command.into(),
            output: output.into(),
            success: true,
        },
    }
}

fn failed(at_ms: u64, command: &str, output: &str) -> Event {
    Event {
        at_ms,
        kind: EventKind::ToolOutput {
            command: command.into(),
            output: output.into(),
            success: false,
        },
    }
}

fn progress(at_ms: u64) -> Event {
    Event {
        at_ms,
        kind: EventKind::Progress,
    }
}

fn quota(at_ms: u64, used_percent: f64) -> Event {
    Event {
        at_ms,
        kind: EventKind::Quota { used_percent },
    }
}

fn four(output: &str) -> Vec<Event> {
    vec![
        event(0, "a", output),
        event(1, "b", output),
        event(2, "c", output),
        event(3, "d", output),
    ]
}

#[test]
fn no_events_means_no_episodes_or_samples() {
    let r = analyze(&[]);
    assert_eq!(r.processed_events, 0);
    assert_eq!(r.outputs_considered, 0);
    assert!(r.episodes.is_empty());
}

#[test]
fn short_run_ends_at_eof_without_a_false_verdict() {
    let r = analyze(&four(A)[..3]);
    assert_eq!(r.outputs_considered, 3);
    assert!(r.episodes.is_empty());
}

#[test]
fn exact_repeat_minimum_flushes_at_eof() {
    let r = analyze(&four(A));
    assert_eq!(r.episodes.len(), 1);
    let ep = &r.episodes[0];
    assert_eq!(ep.repeated_outputs, 3);
    assert_eq!(ep.distinct_commands, 4);
    assert_eq!((ep.start_ms, ep.end_ms), (0, 3));
}

#[test]
fn same_command_can_repeat_but_is_not_counted_as_distinct() {
    let r = analyze(&(0..4).map(|i| event(i, "read", A)).collect::<Vec<_>>());
    assert_eq!(r.episodes[0].distinct_commands, 1);
}

#[test]
fn command_alias_ignores_whitespace_at_edges_only() {
    let r = analyze(&[
        event(0, " read x", A),
        event(1, "read x ", A),
        event(2, "read  x", A),
        event(3, "read x", A),
    ]);
    assert_eq!(r.episodes[0].distinct_commands, 2);
}

#[test]
fn losing_lines_from_prior_can_detect_directional_current_subset() {
    let r = analyze(&[
        event(0, "wider", &format!("{A}\n{C}\n{D}")),
        event(1, "a", A),
        event(2, "b", A),
        event(3, "c", A),
    ]);
    assert_eq!(r.episodes[0].min_shared_ratio, 1.0);
}

#[test]
fn exact_three_of_four_is_inside_the_overlap_threshold() {
    let r = analyze(&[
        event(0, "a", A),
        event(1, "b", &format!("{A}\n{C}")),
        event(2, "c", &format!("{A}\n{D}")),
        event(3, "d", A),
    ]);
    assert_eq!(r.episodes[0].min_shared_ratio, 0.75);
}

#[test]
fn under_threshold_interrupts_candidate_not_just_single_sample() {
    let r = analyze(&[
        event(0, "a", A),
        event(1, "b", A),
        event(2, "c", &format!("{A}\n{C}\n{D}")),
        event(3, "d", A),
        event(4, "e", A),
    ]);
    assert!(r.episodes.is_empty());
}

#[test]
fn does_not_union_unrelated_previous_samples_to_invent_a_repeat() {
    let line = |value: u32| format!("semantic distinct observation {value:03}");
    let p = |values: &[u32]| {
        values
            .iter()
            .map(|&v| line(v))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let r = analyze(&[
        event(0, "prior-1", &p(&[0, 1, 10])),
        event(1, "prior-2", &p(&[2, 3, 11])),
        event(2, "candidate-1", &p(&[0, 1, 2, 3, 20])),
        event(3, "candidate-2", &p(&[0, 1, 2, 3, 21])),
        event(4, "candidate-3", &p(&[0, 1, 2, 3, 22])),
    ]);
    assert!(r.episodes.is_empty());
}

#[test]
fn different_comparable_output_separates_two_observed_episodes() {
    let mut ev = four(A);
    ev.extend((10..14).map(|i| event(i, "different", B)));
    let r = analyze(&ev);
    assert_eq!(
        r.episodes
            .iter()
            .map(|e| (e.start_ms, e.end_ms))
            .collect::<Vec<_>>(),
        [(0, 3), (10, 13)]
    );
}

#[test]
fn explicit_progress_discards_previous_context_even_for_identical_output() {
    let r = analyze(&[
        event(0, "prior", A),
        progress(1),
        event(2, "a", A),
        event(3, "b", A),
        event(4, "c", A),
    ]);
    assert!(r.episodes.is_empty());
}

#[test]
fn failures_do_not_seed_the_level_of_evidence() {
    let r = analyze(&[
        failed(0, "error", A),
        event(1, "a", A),
        event(2, "b", A),
        event(3, "c", A),
    ]);
    assert_eq!(r.failed_outputs, 1);
    assert_eq!(r.outputs_considered, 3);
    assert!(r.episodes.is_empty());
}

#[test]
fn failed_and_insufficient_outputs_do_not_fabricate_progress() {
    let r = analyze(&[
        event(0, "a", A),
        event(1, "b", A),
        failed(2, "fail", B),
        event(3, "c", ""),
        event(4, "d", A),
        event(5, "e", A),
    ]);
    assert_eq!(r.failed_outputs, 1);
    assert_eq!(r.insufficient_outputs, 1);
    assert_eq!(r.episodes[0].repeated_outputs, 3);
}

#[test]
fn text_line_whitespace_and_crlf_are_normalized() {
    let padded = A
        .lines()
        .map(|s| format!("\t {s} \t"))
        .collect::<Vec<_>>()
        .join("\r\n");
    let r = analyze(&[
        event(0, "a", &padded),
        event(1, "b", A),
        event(2, "c", &padded),
        event(3, "d", A),
    ]);
    assert_eq!(r.episodes[0].min_shared_ratio, 1.0);
}

#[test]
fn duplicate_lines_do_not_satisfy_three_unique_line_gate() {
    let line = "Repeated banner that should not look like three unique observations";
    let one = format!("{line}\n{line}\n{line}\n{line}");
    let r = analyze(&four(&one));
    assert_eq!(r.insufficient_outputs, 4);
    assert!(r.episodes.is_empty());
}

#[test]
fn gate_counts_unicode_characters_not_encoded_bytes() {
    let short = format!(
        "{}a\n{}b\n{}c",
        "я".repeat(11),
        "я".repeat(11),
        "я".repeat(11)
    );
    let long = format!(
        "{}a\n{}b\n{}c",
        "я".repeat(23),
        "я".repeat(23),
        "я".repeat(23)
    );
    assert_eq!(analyze(&four(&short)).insufficient_outputs, 4);
    assert_eq!(analyze(&four(&long)).episodes.len(), 1);
}

#[test]
fn does_not_fold_case_or_assume_case_changes_are_equivalent() {
    let r = analyze(&[
        event(0, "a", A),
        event(1, "b", &A.to_lowercase()),
        event(2, "c", A),
        event(3, "d", A),
    ]);
    assert!(r.episodes.is_empty());
}

#[test]
fn prior_tail_expires_when_elapsed_window_is_exceeded() {
    let a = 300_001;
    let r = analyze(&[
        event(0, "seed", A),
        event(a, "a", A),
        event(a + 1, "b", A),
        event(a + 2, "c", A),
    ]);
    assert!(r.episodes.is_empty());
}

#[test]
fn exact_time_window_boundary_is_inclusive() {
    let a = 300_000;
    let r = analyze(&[
        event(0, "seed", A),
        event(a, "a", A),
        event(a + 1, "b", A),
        event(a + 2, "c", A),
    ]);
    assert_eq!(r.episodes[0].end_ms, a + 2);
}

#[test]
fn twenty_more_comparable_samples_evict_old_evidence() {
    let mut ev = vec![event(0, "seed", A)];
    for i in 1..=20 {
        let unique = format!("unrelated line 001 for record {i}\nunrelated line 002 for record {i}\nunrelated line 003 for record {i}");
        ev.push(event(i, "unique", &unique));
    }
    ev.extend((21..24).map(|i| event(i, "again", A)));
    assert!(analyze(&ev).episodes.is_empty());
}

#[test]
fn choose_latest_prior_when_overlap_counts_tie() {
    let d = format!("{A}\n{C}\n{D}");
    let f = format!(
        "{A}\n{}\n{}",
        "sixth unique long sentence exclusive to F", "seventh unique long sentence exclusive to F"
    );
    let ev = [
        event(0, "early-prior", &d),
        event(100, "fresh-prior", &f),
        event(101, "a", A),
        event(102, "b", A),
        event(103, "c", A),
    ];
    let r = analyze(&ev);
    assert_eq!(r.episodes[0].start_ms, 100);
}

#[test]
fn quota_is_observed_at_ordered_endpoints_not_inferred_for_missing_values() {
    let ev = [
        event(1000, "a", A),
        quota(1001, 25.0),
        event(1002, "b", A),
        event(1003, "c", A),
        event(1004, "d", A),
        quota(1004, 37.0),
    ];
    let r = analyze(&ev);
    let ep = &r.episodes[0];
    assert_eq!((ep.start_ms, ep.end_ms), (0, 4));
    assert_eq!(ep.quota_start_percent, None);
    assert_eq!(ep.quota_end_percent, Some(25.0));
}

#[test]
fn quota_decreases_are_observed_without_making_a_billing_claim() {
    let ev = [
        quota(10, 98.0),
        event(20, "a", A),
        event(30, "b", A),
        quota(35, 2.0),
        event(40, "c", A),
        event(50, "d", A),
    ];
    let r = analyze(&ev);
    assert_eq!(r.episodes[0].quota_start_percent, Some(98.0));
    assert_eq!(r.episodes[0].quota_end_percent, Some(2.0));
}

#[test]
fn newer_three_quarters_match_does_not_hide_an_older_perfect_match() {
    let target = format!("{A}\n{C}");
    let near = format!("{A}\n{D}\nA fifth independent line long enough to count");
    let result = analyze(&[
        event(0, "initial", &target),
        event(100, "near", &near),
        event(101, "retry", &target),
        event(102, "retry", &target),
        event(103, "retry", &target),
    ]);
    assert_eq!(result.episodes.len(), 1);
    assert_eq!(result.episodes[0].start_ms, 0);
    assert_eq!(result.episodes[0].min_shared_ratio, 1.0);
}
