//! Conservative opt-in evidence for exact sparse/failed same-command streaks.

use crate::{Event, EventKind, MIN_DISTINCT_LINES, MIN_LINE_CHARS};
use serde::Serialize;
use std::collections::HashSet;

pub const MIN_ATTEMPTS: usize = 4;
pub const MAX_ADJACENT_GAP_MS: u64 = 300_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RetryStreak {
    pub start_offset_ms: u64,
    pub end_offset_ms: u64,
    pub attempts: usize,
    pub outcome: &'static str,
}

struct Candidate<'a> {
    first: u64,
    last: u64,
    attempts: usize,
    success: bool,
    command: &'a str,
    output: &'a str,
}

fn observe(streaks: &mut Vec<RetryStreak>, run: Option<Candidate<'_>>, origin: u64) {
    if let Some(run) = run.filter(|x| x.attempts >= MIN_ATTEMPTS) {
        streaks.push(RetryStreak {
            start_offset_ms: run.first.saturating_sub(origin),
            end_offset_ms: run.last.saturating_sub(origin),
            attempts: run.attempts,
            outcome: if run.success {
                "successful_sparse_output"
            } else {
                "failed"
            },
        });
    }
}

fn is_live_alias(command: &str) -> bool {
    // The v1 live adapter masks short lines. Those observations cannot prove
    // exact original output equality even if their aliases appear constant.
    command
        .strip_prefix("opaque-command-")
        .is_some_and(|suffix| suffix.len() == 10 && suffix.bytes().all(|b| b.is_ascii_digit()))
}

fn success_is_sparse(text: &str) -> bool {
    let mut comparable = HashSet::with_capacity(MIN_DISTINCT_LINES);
    for line in text.lines().map(str::trim) {
        if line.chars().take(MIN_LINE_CHARS).count() == MIN_LINE_CHARS {
            comparable.insert(line);
            if comparable.len() >= MIN_DISTINCT_LINES {
                return false; // Existing successful-output detector covers these.
            }
        }
    }
    true
}

pub fn exact_retries(events: &[Event]) -> Vec<RetryStreak> {
    let origin = events.first().map_or(0, |event| event.at_ms);
    let mut output = vec![];
    let mut current: Option<Candidate<'_>> = None;
    for event in events {
        let EventKind::ToolOutput {
            command,
            output: payload,
            success,
        } = &event.kind
        else {
            if event.kind == EventKind::Progress {
                observe(&mut output, current.take(), origin);
            }
            continue; // Quota snapshots do not assert progress.
        };
        let command = command.trim();
        let payload = payload.trim();
        if command.is_empty()
            || payload.is_empty()
            || is_live_alias(command)
            || (*success && !success_is_sparse(payload))
        {
            observe(&mut output, current.take(), origin);
            continue;
        }
        if let Some(run) = current.as_mut().filter(|run| {
            run.command == command
                && run.output == payload
                && run.success == *success
                && event
                    .at_ms
                    .checked_sub(run.last)
                    .is_some_and(|gap| gap <= MAX_ADJACENT_GAP_MS)
        }) {
            run.last = event.at_ms;
            run.attempts += 1;
            continue;
        }
        observe(&mut output, current.take(), origin);
        current = Some(Candidate {
            first: event.at_ms,
            last: event.at_ms,
            attempts: 1,
            success: *success,
            command,
            output: payload,
        });
    }
    observe(&mut output, current, origin);
    output
}
