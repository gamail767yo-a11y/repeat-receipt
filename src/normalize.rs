//! Opt-in adapter for a single authorized live `codex exec --json` pipe.
//! Raw text is only used as an in-memory lookup key. Output uses local labels.
use crate::parse::{blank, bounded_line, decode, ErrorKind, ParseError, LIMITS, MAX_TIMESTAMP_MS};
use crate::MIN_LINE_CHARS;
use serde::{de::IgnoredAny, Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::{BufRead, Write},
    time::Instant,
};

const MAX_LABELS: usize = 100_000;
const HEADER: &[u8] = b"{\"schema_version\":1,\"format\":\"loopreceipt\"}\n";

#[derive(Deserialize)]
#[serde(tag = "type")]
enum NativeEvent {
    #[serde(rename = "item.completed")]
    ItemCompleted { item: NativeItem },
    #[serde(other)]
    Irrelevant,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum NativeItem {
    CommandExecution {
        command: String,
        aggregated_output: String,
        exit_code: Option<i32>,
        status: CommandStatus,
    },
    FileChange {
        changes: Vec<IgnoredAny>,
        status: String,
    },
    #[serde(other)]
    Irrelevant,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum CommandStatus {
    Completed,
    Failed,
    Declined,
    InProgress,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Normalized {
    ToolOutput {
        at_ms: u64,
        command: String,
        output: String,
        success: bool,
    },
    Progress {
        at_ms: u64,
    },
}

#[derive(Default)]
struct Aliases {
    commands: BTreeMap<String, usize>,
    lines: BTreeMap<String, usize>,
}

impl Aliases {
    fn intern(
        map: &mut BTreeMap<String, usize>,
        value: &str,
        line: usize,
    ) -> Result<usize, ParseError> {
        if let Some(id) = map.get(value) {
            return Ok(*id);
        }
        if map.len() >= MAX_LABELS {
            return Err(ParseError::at(line, ErrorKind::TraceTooLarge));
        }
        let id = map.len() + 1;
        map.insert(value.to_owned(), id);
        Ok(id)
    }
    fn command(&mut self, value: &str, line: usize) -> Result<String, ParseError> {
        let id = Self::intern(&mut self.commands, value, line)?;
        Ok(format!("opaque-command-{id:010}"))
    }
    fn comparable_output(&mut self, text: &str, line: usize) -> Result<String, ParseError> {
        let mut output = String::new();
        for value in text.lines().map(str::trim) {
            if value.chars().take(MIN_LINE_CHARS).count() != MIN_LINE_CHARS {
                continue;
            }
            let id = Self::intern(&mut self.lines, value, line)?;
            if !output.is_empty() {
                output.push('\n');
            }
            output.push_str(&format!("opaque-output-line-{id:010}"));
            if output.len() > LIMITS.line {
                return Err(ParseError::at(line, ErrorKind::LineTooLong));
            }
        }
        Ok(output)
    }
}

fn normalize<R: BufRead, F: FnMut() -> u64>(
    mut reader: R,
    mut clock: F,
) -> Result<Vec<u8>, ParseError> {
    let mut raw = Vec::with_capacity(8 * 1024);
    let mut candidate = Vec::with_capacity(8 * 1024);
    // Do not send a valid-looking prefix to the analyzer if a later record fails.
    let mut result = HEADER.to_vec();
    let mut total = 0usize;
    let mut physical = 0usize;
    let mut count = 0usize;
    let mut commands = 0usize;
    let mut previous = 0u64;
    let mut aliases = Aliases::default();
    while bounded_line(&mut reader, &mut raw, &mut total, LIMITS, physical + 1)? {
        physical += 1;
        if physical > LIMITS.physical_lines {
            return Err(ParseError::at(physical, ErrorKind::TooManyLines));
        }
        if blank(&raw) {
            continue;
        }
        let event: NativeEvent = decode(&raw, physical, ErrorKind::InvalidEvent)?;
        let at_ms = clock();
        if at_ms > MAX_TIMESTAMP_MS {
            return Err(ParseError::at(physical, ErrorKind::InvalidTimestamp));
        }
        if at_ms < previous {
            return Err(ParseError::at(physical, ErrorKind::TimeReversed));
        }
        previous = at_ms;
        let normalized = match event {
            NativeEvent::ItemCompleted {
                item:
                    NativeItem::CommandExecution {
                        command,
                        aggregated_output,
                        exit_code: Some(code),
                        status: status @ (CommandStatus::Completed | CommandStatus::Failed),
                    },
            } => {
                let command = command.trim();
                if command.is_empty() {
                    return Err(ParseError::at(physical, ErrorKind::InvalidEvent));
                }
                let success = code == 0 && matches!(status, CommandStatus::Completed);
                commands += 1;
                if success {
                    Normalized::ToolOutput {
                        at_ms,
                        command: aliases.command(command, physical)?,
                        output: aliases.comparable_output(&aggregated_output, physical)?,
                        success,
                    }
                } else {
                    // The analyzer counts failures without inspecting the command or output.
                    Normalized::ToolOutput {
                        at_ms,
                        command: "opaque-failed-command".into(),
                        output: String::new(),
                        success,
                    }
                }
            }
            NativeEvent::ItemCompleted {
                item: NativeItem::FileChange { status, changes },
            } if status == "completed" && !changes.is_empty() => Normalized::Progress { at_ms },
            _ => continue,
        };
        if count == LIMITS.events {
            return Err(ParseError::at(physical, ErrorKind::TooManyEvents));
        }
        candidate.clear();
        serde_json::to_writer(&mut candidate, &normalized)
            .map_err(|_| ParseError::at(physical, ErrorKind::InvalidEvent))?;
        if candidate.len() > LIMITS.line {
            return Err(ParseError::at(physical, ErrorKind::LineTooLong));
        }
        if result
            .len()
            .saturating_add(candidate.len())
            .saturating_add(1)
            > LIMITS.bytes
        {
            return Err(ParseError::at(physical, ErrorKind::TraceTooLarge));
        }
        result.extend_from_slice(&candidate);
        result.push(b'\n');
        count += 1;
    }
    if commands == 0 {
        return Err(ParseError::at(physical + 1, ErrorKind::NoCompletedCommands));
    }
    Ok(result)
}

/// Labels are comparable only inside one live capture. Native event receipt and
/// pipe buffering affect the clock. This is not a replay or action timer.
pub fn normalize_live<R: BufRead, W: Write>(reader: R, mut writer: W) -> Result<(), ParseError> {
    let start = Instant::now();
    let data = normalize(reader, || {
        u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX)
    })?;
    writer
        .write_all(&data)
        .and_then(|()| writer.flush())
        .map_err(|_| ParseError::at(0, ErrorKind::OutputIo))
}

#[cfg(test)]
#[path = "normalize_tests.rs"]
mod tests;
