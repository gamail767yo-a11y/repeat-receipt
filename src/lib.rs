//! Local, deterministic comparison of explicitly supplied tool observations.
pub mod exact_retries;
pub mod normalize;
pub mod parse;
pub mod report;
pub use report::{Episode, Report};

use std::collections::{HashSet, VecDeque};

pub const HISTORY_COUNT: usize = 20;
pub const HISTORY_WINDOW_MS: u64 = 300_000;
pub const MIN_LINE_CHARS: usize = 24;
pub const MIN_DISTINCT_LINES: usize = 3;
pub const MIN_REPEAT_COUNT: usize = 3;

#[derive(Clone, PartialEq)]
pub struct Event {
    pub at_ms: u64,
    pub kind: EventKind,
}

#[derive(Clone, PartialEq)]
pub enum EventKind {
    ToolOutput {
        command: String,
        output: String,
        success: bool,
    },
    Progress,
    Quota {
        used_percent: f64,
    },
}

struct Prior<'a> {
    at_ms: u64,
    command: &'a str,
    lines: HashSet<&'a str>,
    quota: Option<f64>,
}

struct Candidate<'a> {
    start_ms: u64,
    end_ms: u64,
    repeated_outputs: usize,
    distinct_commands: HashSet<&'a str>,
    min_shared_ratio: f64,
    quota_start_percent: Option<f64>,
    quota_end_percent: Option<f64>,
}

impl<'a> Candidate<'a> {
    fn add(&mut self, previous: &Prior<'a>, current: &Prior<'a>, shared: usize) {
        if previous.at_ms < self.start_ms {
            self.start_ms = previous.at_ms;
            self.quota_start_percent = previous.quota;
        }
        self.end_ms = current.at_ms;
        self.repeated_outputs += 1;
        self.distinct_commands.insert(previous.command);
        self.distinct_commands.insert(current.command);
        self.min_shared_ratio = self
            .min_shared_ratio
            .min(shared as f64 / current.lines.len() as f64);
        self.quota_end_percent = current.quota;
    }

    fn finish(self, origin: u64) -> Option<Episode> {
        if self.repeated_outputs < MIN_REPEAT_COUNT {
            return None;
        }
        Some(Episode {
            start_ms: self.start_ms.saturating_sub(origin),
            end_ms: self.end_ms.saturating_sub(origin),
            repeated_outputs: self.repeated_outputs,
            distinct_commands: self.distinct_commands.len(),
            min_shared_ratio: self.min_shared_ratio,
            quota_start_percent: self.quota_start_percent,
            quota_end_percent: self.quota_end_percent,
        })
    }
}

/// Compare current long unique lines to one best prior sample; we never union unrelated priors.
/// Match is directional: >=75% of the current comparable lines also appear in that prior.
pub fn analyze(events: &[Event]) -> Report {
    let mut report = Report {
        schema_version: 1,
        processed_events: events.len(),
        outputs_considered: 0,
        failed_outputs: 0,
        insufficient_outputs: 0,
        episodes: vec![],
    };
    let origin = events.first().map_or(0, |event| event.at_ms);
    let mut history: VecDeque<Prior<'_>> = VecDeque::with_capacity(HISTORY_COUNT);
    let mut quota = None;
    let mut run: Option<Candidate<'_>> = None;

    let finish_run = |run: &mut Option<Candidate<'_>>, episodes: &mut Vec<Episode>| {
        if let Some(result) = run.take().and_then(|candidate| candidate.finish(origin)) {
            episodes.push(result);
        }
    };

    for event in events {
        match &event.kind {
            EventKind::Quota { used_percent } => {
                if used_percent.is_finite() && (0.0..=100.0).contains(used_percent) {
                    quota = Some(*used_percent);
                }
            }
            EventKind::Progress => {
                finish_run(&mut run, &mut report.episodes);
                history.clear();
            }
            EventKind::ToolOutput { success: false, .. } => report.failed_outputs += 1,
            EventKind::ToolOutput {
                command,
                output,
                success: true,
            } => {
                let lines: HashSet<_> = output
                    .lines()
                    .map(str::trim)
                    .filter(|line| line.chars().take(MIN_LINE_CHARS).count() == MIN_LINE_CHARS)
                    .collect();
                let command = command.trim();
                if lines.len() < MIN_DISTINCT_LINES || command.is_empty() {
                    report.insufficient_outputs += 1;
                    continue;
                }

                report.outputs_considered += 1;
                while history
                    .front()
                    .is_some_and(|old| event.at_ms.saturating_sub(old.at_ms) > HISTORY_WINDOW_MS)
                {
                    history.pop_front();
                }
                let current = Prior {
                    at_ms: event.at_ms,
                    command,
                    lines,
                    quota,
                };
                // Newest wins ties. Stop comparing as soon as the remaining
                // lines cannot beat this winner or the 75% minimum.
                let n = current.lines.len();
                let mut needed = n - n / 4;
                let mut best = None;
                'prior: for prior in history.iter().rev() {
                    if prior.lines.len() < needed {
                        continue;
                    }
                    let mut shared = n;
                    for line in &current.lines {
                        if !prior.lines.contains(line) {
                            shared -= 1;
                            if shared < needed {
                                continue 'prior;
                            }
                        }
                    }
                    best = Some((shared, prior));
                    if shared == n {
                        break;
                    }
                    needed = shared + 1;
                }

                if let Some((shared, previous)) = best {
                    let candidate = run.get_or_insert_with(|| Candidate {
                        start_ms: previous.at_ms,
                        end_ms: current.at_ms,
                        repeated_outputs: 0,
                        distinct_commands: HashSet::new(),
                        min_shared_ratio: 1.0,
                        quota_start_percent: previous.quota,
                        quota_end_percent: current.quota,
                    });
                    candidate.add(previous, &current, shared);
                } else {
                    finish_run(&mut run, &mut report.episodes);
                }

                if history.len() == HISTORY_COUNT {
                    history.pop_front();
                }
                history.push_back(current);
            }
        }
    }

    finish_run(&mut run, &mut report.episodes);
    report
}
