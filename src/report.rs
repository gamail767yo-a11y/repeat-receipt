//! Stable, allowlisted receipt renderers. No raw input fields reach this module.

use crate::exact_retries::RetryStreak;
use serde::{Serialize, Serializer};
use std::fmt::Write as _;

const TIME_BASIS: &str = "elapsed_ms_from_first_event";
const LIMITATION: &str = "Only observed quota snapshots are shown. Repetition is a heuristic, not a billing estimate or causal attribution.";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Episode {
    /// Elapsed milliseconds from the first event, never an epoch timestamp.
    #[serde(rename = "start_offset_ms")]
    pub start_ms: u64,
    /// Elapsed milliseconds from the first event, never an epoch timestamp.
    #[serde(rename = "end_offset_ms")]
    pub end_ms: u64,
    pub repeated_outputs: usize,
    pub distinct_commands: usize,
    /// Minimum observed overlap among linked outputs, in the range 0 through 1.
    #[serde(serialize_with = "serialize_ratio")]
    pub min_shared_ratio: f64,
    /// Nearest recorded snapshot at or before the episode start, if observed.
    #[serde(serialize_with = "serialize_quota")]
    pub quota_start_percent: Option<f64>,
    /// Nearest recorded snapshot at or before the episode end, if observed.
    #[serde(serialize_with = "serialize_quota")]
    pub quota_end_percent: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    pub schema_version: u32,
    pub processed_events: usize,
    pub outputs_considered: usize,
    pub failed_outputs: usize,
    pub insufficient_outputs: usize,
    pub episodes: Vec<Episode>,
}

#[derive(Serialize)]
struct Notes {
    time_basis: &'static str,
    billing_inferred: bool,
    explanation: &'static str,
}

#[derive(Serialize)]
struct Receipt<'a> {
    #[serde(flatten)]
    counts: &'a Report,
    notes: Notes,
    #[serde(skip_serializing_if = "Option::is_none")]
    exact_retry_streaks: Option<&'a [RetryStreak]>,
}

pub fn json(report: &Report) -> Result<String, serde_json::Error> {
    json_with_retries(report, None)
}

pub fn json_with_retries(
    report: &Report,
    streaks: Option<&[RetryStreak]>,
) -> Result<String, serde_json::Error> {
    let mut result = serde_json::to_string_pretty(&Receipt {
        counts: report,
        notes: Notes {
            time_basis: TIME_BASIS,
            billing_inferred: false,
            explanation: LIMITATION,
        },
        exact_retry_streaks: streaks,
    })?;
    result.push('\n');
    Ok(result)
}

fn valid_quota(value: Option<f64>) -> Option<f64> {
    value.filter(|v| v.is_finite() && (0.0..=100.0).contains(v))
}

fn serialize_quota<S: Serializer>(value: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
    valid_quota(*value).serialize(s)
}

fn valid_ratio(value: f64) -> Option<f64> {
    (value.is_finite() && (0.0..=1.0).contains(&value)).then_some(value)
}

fn serialize_ratio<S: Serializer>(value: &f64, s: S) -> Result<S::Ok, S::Error> {
    valid_ratio(*value).serialize(s)
}

fn display_quota(value: Option<f64>) -> String {
    match valid_quota(value) {
        Some(v) => format!("{v:.2}%"),
        None => "not observed".into(),
    }
}

pub fn text(report: &Report) -> String {
    let mut result = String::new();
    let _ = writeln!(
        result,
        "Repeated-output receipt (schema v{})",
        report.schema_version
    );
    let _ = writeln!(result, "Events processed: {}", report.processed_events);
    let _ = writeln!(result, "Outputs considered: {}", report.outputs_considered);
    let _ = writeln!(result, "Failed outputs: {}", report.failed_outputs);
    let _ = writeln!(
        result,
        "Insufficient outputs: {}",
        report.insufficient_outputs
    );
    let _ = writeln!(result, "Candidate episodes: {}", report.episodes.len());
    if report.episodes.is_empty() {
        let _ = writeln!(result, "No candidate episodes in the analyzed events.");
    }
    for (i, e) in report.episodes.iter().enumerate() {
        let _ = writeln!(
            result,
            "\nEpisode {}: +{} ms to +{} ms (elapsed from first event)",
            i + 1,
            e.start_ms,
            e.end_ms
        );
        let _ = writeln!(
            result,
            "  Linked outputs: {}; distinct commands: {}",
            e.repeated_outputs, e.distinct_commands
        );
        if let Some(ratio) = valid_ratio(e.min_shared_ratio) {
            let _ = writeln!(result, "  Minimum output overlap: {:.1}%", ratio * 100.0);
        } else {
            let _ = writeln!(result, "  Minimum output overlap: unavailable");
        }
        let _ = writeln!(
            result,
            "  Observed quota snapshots: start {}; end {}",
            display_quota(e.quota_start_percent),
            display_quota(e.quota_end_percent)
        );
    }
    let _ = writeln!(result, "\n{LIMITATION}");
    result
}

pub fn text_with_retries(report: &Report, streaks: &[RetryStreak]) -> String {
    let mut result = text(report);
    let _ = writeln!(
        result,
        "\nExact retry candidates (opt-in): {}",
        streaks.len()
    );
    for streak in streaks {
        let _ = writeln!(
            result,
            "  +{} ms to +{} ms: {} attempts; {}",
            streak.start_offset_ms,
            streak.end_offset_ms,
            streak.attempts,
            if streak.outcome == "failed" {
                "failed command"
            } else {
                "sparse successful output"
            }
        );
    }
    let _ = writeln!(result, "Expected polling can also repeat. Empty results and live-adapter aliases are not checked for exact output equality.");
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::collections::BTreeSet;

    fn episode() -> Episode {
        Episode {
            start_ms: 250,
            end_ms: 1950,
            repeated_outputs: 4,
            distinct_commands: 2,
            min_shared_ratio: 0.825,
            quota_start_percent: Some(37.25),
            quota_end_percent: Some(39.125),
        }
    }

    fn receipt() -> Report {
        Report {
            schema_version: 1,
            processed_events: 14,
            outputs_considered: 6,
            failed_outputs: 1,
            insufficient_outputs: 3,
            episodes: vec![episode()],
        }
    }

    fn decoded(report: &Report) -> Value {
        serde_json::from_str(&json(report).unwrap()).unwrap()
    }

    #[test]
    fn top_level_data_is_allowlisted() {
        let got = decoded(&receipt());
        let actual: BTreeSet<_> = got
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        let permitted: BTreeSet<_> = [
            "schema_version",
            "processed_events",
            "outputs_considered",
            "failed_outputs",
            "insufficient_outputs",
            "episodes",
            "notes",
        ]
        .into_iter()
        .collect();
        assert_eq!(actual, permitted);
    }

    #[test]
    fn episode_schema_contains_no_source_material() {
        let v = decoded(&receipt());
        let actual: BTreeSet<_> = v["episodes"][0]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        let permitted: BTreeSet<_> = [
            "start_offset_ms",
            "end_offset_ms",
            "repeated_outputs",
            "distinct_commands",
            "min_shared_ratio",
            "quota_start_percent",
            "quota_end_percent",
        ]
        .into_iter()
        .collect();
        assert_eq!(actual, permitted);
    }

    #[test]
    fn counts_remain_distinct_in_json() {
        let got = decoded(&receipt());
        assert_eq!(
            [
                got["processed_events"].as_u64(),
                got["outputs_considered"].as_u64(),
                got["failed_outputs"].as_u64(),
                got["insufficient_outputs"].as_u64()
            ],
            [Some(14), Some(6), Some(1), Some(3)]
        );
    }

    #[test]
    fn timestamp_fields_are_explicit_elapsed_offsets() {
        let got = decoded(&receipt());
        let part = &got["episodes"][0];
        assert_eq!(part["start_offset_ms"], 250);
        assert_eq!(part["end_offset_ms"], 1950);
        assert!(part.get("start_ms").is_none() && part.get("end_ms").is_none());
        assert_eq!(got["notes"]["time_basis"], "elapsed_ms_from_first_event");
    }

    #[test]
    fn text_exposes_elapsed_offsets_as_elapsed_not_clock() {
        let out = text(&receipt());
        assert!(out.contains("+250 ms to +1950 ms (elapsed from first event)"));
        assert!(!out.contains("UTC"));
    }

    #[test]
    fn billing_has_a_machine_readable_negative_claim() {
        let got = decoded(&receipt());
        assert_eq!(got["notes"]["billing_inferred"], Value::Bool(false));
        assert!(got.get("estimated_cost").is_none());
        assert!(got.get("billed_tokens").is_none());
    }

    #[test]
    fn text_does_not_infer_causal_quota_spend() {
        let out = text(&receipt());
        assert!(out.contains("not a billing estimate or causal attribution"));
        assert!(!out.contains("1.88% spent"));
        assert!(!out.contains('$'));
    }

    #[test]
    fn no_episodes_is_not_reassurance_or_a_billing_result() {
        let report = Report {
            episodes: vec![],
            ..receipt()
        };
        assert_eq!(decoded(&report)["episodes"], serde_json::json!([]));
        let out = text(&report);
        assert!(out.contains("No candidate episodes in the analyzed events."));
        assert!(!out.contains("all clear"));
        assert!(!out.contains("0.00%"));
    }

    #[test]
    fn sparse_quota_has_explicit_nulls() {
        let mut report = receipt();
        report.episodes[0].quota_start_percent = None;
        report.episodes[0].quota_end_percent = None;
        let got = decoded(&report);
        assert_eq!(got["episodes"][0]["quota_start_percent"], Value::Null);
        assert_eq!(got["episodes"][0]["quota_end_percent"], Value::Null);
        assert!(text(&report).contains("start not observed; end not observed"));
    }

    #[test]
    fn zero_percent_is_a_measured_value_not_a_placeholder() {
        let mut report = receipt();
        report.episodes[0].quota_start_percent = Some(0.0);
        report.episodes[0].quota_end_percent = None;
        let got = decoded(&report);
        assert_eq!(
            got["episodes"][0]["quota_start_percent"].as_f64(),
            Some(0.0)
        );
        assert!(text(&report).contains("start 0.00%; end not observed"));
    }

    #[test]
    fn end_only_snapshot_stays_end_only() {
        let mut report = receipt();
        report.episodes[0].quota_start_percent = None;
        report.episodes[0].quota_end_percent = Some(100.0);
        assert!(text(&report).contains("start not observed; end 100.00%"));
        assert_eq!(
            decoded(&report)["episodes"][0]["quota_end_percent"].as_f64(),
            Some(100.0)
        );
    }

    #[test]
    fn quota_fraction_retains_json_precision() {
        let got = decoded(&receipt());
        assert_eq!(
            got["episodes"][0]["quota_start_percent"].as_f64(),
            Some(37.25)
        );
        assert_eq!(
            got["episodes"][0]["quota_end_percent"].as_f64(),
            Some(39.125)
        );
    }

    #[test]
    fn invalid_upstream_percentages_do_not_become_quota_facts() {
        let mut report = receipt();
        report.episodes[0].quota_start_percent = Some(-1.0);
        report.episodes[0].quota_end_percent = Some(100.0001);
        let got = decoded(&report);
        assert!(got["episodes"][0]["quota_start_percent"].is_null());
        assert!(got["episodes"][0]["quota_end_percent"].is_null());
        assert!(text(&report).contains("start not observed; end not observed"));
    }

    #[test]
    fn nonfinite_quota_is_neither_a_number_nor_terminal_noise() {
        let mut report = receipt();
        report.episodes[0].quota_start_percent = Some(f64::NAN);
        report.episodes[0].quota_end_percent = Some(f64::INFINITY);
        assert!(text(&report).contains("start not observed; end not observed"));
        assert!(!json(&report).unwrap().contains("NaN"));
        assert!(decoded(&report)["episodes"][0]["quota_end_percent"].is_null());
    }

    #[test]
    fn overlap_stays_a_fraction_in_json_and_percentage_in_text() {
        assert_eq!(
            decoded(&receipt())["episodes"][0]["min_shared_ratio"].as_f64(),
            Some(0.825)
        );
        assert!(text(&receipt()).contains("Minimum output overlap: 82.5%"));
    }

    #[test]
    fn invalid_overlap_is_unknown_not_perfect_match() {
        let mut report = receipt();
        report.episodes[0].min_shared_ratio = 1.7;
        assert!(decoded(&report)["episodes"][0]["min_shared_ratio"].is_null());
        assert!(text(&report).contains("Minimum output overlap: unavailable"));
    }

    #[test]
    fn a_quota_decrease_is_not_reinterpreted() {
        let mut report = receipt();
        report.episodes[0].quota_start_percent = Some(90.0);
        report.episodes[0].quota_end_percent = Some(4.0);
        assert!(text(&report).contains("start 90.00%; end 4.00%"));
        assert!(!text(&report).contains("86.00%"));
    }

    #[test]
    fn distinct_commands_do_not_become_command_names() {
        let got = decoded(&receipt());
        assert_eq!(got["episodes"][0]["distinct_commands"], 2);
        assert!(got["episodes"][0].get("commands").is_none());
        assert!(text(&receipt()).contains("distinct commands: 2"));
    }

    #[test]
    fn linked_output_count_not_expanded_into_raw_events() {
        let got = decoded(&receipt());
        assert_eq!(got["episodes"][0]["repeated_outputs"], 4);
        assert!(got["episodes"][0].get("outputs").is_none());
        assert!(text(&receipt()).contains("Linked outputs: 4"));
    }

    #[test]
    fn json_render_is_byte_repeatable() {
        let a = receipt();
        let bytes = json(&a).unwrap();
        assert_eq!(bytes, json(&a.clone()).unwrap());
        assert_eq!(bytes, json(&receipt()).unwrap());
    }

    #[test]
    fn text_render_is_byte_repeatable_and_terminal_neutral() {
        let a = receipt();
        let first = text(&a);
        assert_eq!(first, text(&a.clone()));
        assert!(!first.chars().any(|c| c.is_control() && c != '\n'));
    }

    #[test]
    fn all_output_formats_close_with_one_newline() {
        for out in [json(&receipt()).unwrap(), text(&receipt())] {
            assert!(out.ends_with('\n') && !out.ends_with("\n\n"));
        }
    }

    #[test]
    fn two_episodes_keep_detector_order_without_ids() {
        let mut report = receipt();
        report.episodes.push(Episode {
            start_ms: 2025,
            end_ms: 4800,
            ..episode()
        });
        let got = decoded(&report);
        assert_eq!(got["episodes"][0]["start_offset_ms"], 250);
        assert_eq!(got["episodes"][1]["start_offset_ms"], 2025);
        assert!(got["episodes"][1].get("id").is_none());
        assert!(text(&report).contains("Episode 2: +2025 ms to +4800 ms"));
    }

    #[test]
    fn diagnostics_report_counts_without_saying_unseen_outputs_were_safe() {
        let out = text(&receipt());
        assert!(out.contains("Failed outputs: 1"));
        assert!(out.contains("Insufficient outputs: 3"));
        assert!(!out.contains("safe"));
    }

    #[test]
    fn reports_do_not_offer_commands_to_run_or_link_to_private_material() {
        let out = text(&receipt());
        assert!(!out.contains("http://"));
        assert!(!out.contains("https://"));
        assert!(!out.contains("cat /"));
        for forbidden in [
            "path",
            "prompt",
            "stdout",
            "stderr",
            "token_count",
            "session_id",
            "environment",
        ] {
            assert!(decoded(&receipt()).get(forbidden).is_none());
        }
    }
}
