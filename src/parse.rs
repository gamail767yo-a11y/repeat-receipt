//! Bounded reader for explicit LoopReceipt JSONL files or stdin.
//!
//! Input can contain commands and captured output. Neither parser errors nor
//! format detection include source excerpts, file paths, producer event types,
//! or serializer diagnostics. The raw strings are for in-memory comparison only.
use crate::{Event, EventKind};
use serde::Deserialize;
use std::{fmt, io::BufRead};

pub const MAX_LINE_BYTES: usize = 256 * 1024;
pub const MAX_TOTAL_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_EVENTS: usize = 10_000;
pub const MAX_PHYSICAL_LINES: usize = 100_001;
pub const MAX_TIMESTAMP_MS: u64 = 9_007_199_254_740_991;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ErrorKind {
    Io,
    OutputIo,
    LineTooLong,
    TraceTooLarge,
    TooManyLines,
    TooManyEvents,
    MissingHeader,
    InvalidHeader,
    UnknownVersion,
    InvalidJson,
    InvalidEvent,
    TimeReversed,
    InvalidTimestamp,
    InvalidQuota,
    NoEvents,
    NoCompletedCommands,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ParseError {
    pub line: usize,
    pub kind: ErrorKind,
}
impl ParseError {
    pub(crate) fn at(line: usize, kind: ErrorKind) -> Self {
        Self { line, kind }
    }
}
impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self.kind {
            ErrorKind::Io => "cannot read trace bytes",
            ErrorKind::OutputIo => "cannot write normalized trace bytes",
            ErrorKind::LineTooLong => "record exceeds the 256 KiB line limit",
            ErrorKind::TraceTooLarge => "trace exceeds the 32 MiB input limit",
            ErrorKind::TooManyLines => "trace has too many physical lines",
            ErrorKind::TooManyEvents => "trace exceeds the 10000 event limit",
            ErrorKind::MissingHeader => "missing LoopReceipt schema header",
            ErrorKind::InvalidHeader => "expected the LoopReceipt v1 schema header",
            ErrorKind::UnknownVersion => "unsupported LoopReceipt schema version",
            ErrorKind::InvalidJson => "record is not valid UTF-8 JSON",
            ErrorKind::InvalidEvent => "invalid event shape or field value",
            ErrorKind::TimeReversed => "event timestamp is earlier than the preceding event",
            ErrorKind::InvalidTimestamp => "timestamp exceeds the exact JSON integer range",
            ErrorKind::InvalidQuota => "quota percentage must be between 0 and 100",
            ErrorKind::NoEvents => "trace has a schema header but no events",
            ErrorKind::NoCompletedCommands => {
                "no supported completed Codex command records in the live input"
            }
        };
        if self.line == 0 {
            f.write_str(message)
        } else {
            write!(f, "line {}: {message}", self.line)
        }
    }
}
impl std::error::Error for ParseError {}

#[derive(Clone, Copy)]
pub(crate) struct Limits {
    pub(crate) line: usize,
    pub(crate) bytes: usize,
    pub(crate) events: usize,
    pub(crate) physical_lines: usize,
}
pub(crate) const LIMITS: Limits = Limits {
    line: MAX_LINE_BYTES,
    bytes: MAX_TOTAL_BYTES,
    events: MAX_EVENTS,
    physical_lines: MAX_PHYSICAL_LINES,
};

/// Never let a delimiter-free input allocate a Vec proportional to its size.
/// The count of total bytes includes every line delimiter and blank line.
pub(crate) fn bounded_line(
    reader: &mut impl BufRead,
    target: &mut Vec<u8>,
    total: &mut usize,
    max: Limits,
    line_number: usize,
) -> Result<bool, ParseError> {
    target.clear();
    loop {
        let buf = match reader.fill_buf() {
            Ok(buf) => buf,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(ParseError::at(line_number, ErrorKind::Io)),
        };
        if buf.is_empty() {
            return Ok(!target.is_empty());
        }
        let permitted = max.line - target.len();
        let scan_len = buf.len().min(permitted.saturating_add(1));
        let scan = &buf[..scan_len];
        let newline = scan.iter().position(|&byte| byte == b'\n');
        let used = newline.map_or(scan_len, |at| at + 1);
        let data_len = newline.unwrap_or(used);
        let next_total = total
            .checked_add(used)
            .filter(|&sum| sum <= max.bytes)
            .ok_or(ParseError::at(line_number, ErrorKind::TraceTooLarge))?;
        if data_len > permitted {
            return Err(ParseError::at(line_number, ErrorKind::LineTooLong));
        }
        target.extend_from_slice(&buf[..data_len]);
        reader.consume(used);
        *total = next_total;
        if newline.is_some() {
            return Ok(true);
        }
    }
}

pub(crate) fn blank(record: &[u8]) -> bool {
    record
        .iter()
        .all(|byte| matches!(byte, b' ' | b'\t' | b'\r'))
}
pub(crate) fn decode<T: for<'de> Deserialize<'de>>(
    record: &[u8],
    line: usize,
    shape: ErrorKind,
) -> Result<T, ParseError> {
    serde_json::from_slice(record).map_err(|error| {
        let kind = match error.classify() {
            // An unknown field can stop typed deserialization before a later
            // syntax error. Validate the complete JSON value only on that error path.
            serde_json::error::Category::Data
                if serde_json::from_slice::<serde::de::IgnoredAny>(record).is_ok() =>
            {
                shape
            }
            _ => ErrorKind::InvalidJson,
        };
        ParseError::at(line, kind)
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    schema_version: u64,
    format: String,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum RawEvent {
    ToolOutput {
        at_ms: u64,
        command: String,
        output: String,
        success: bool,
    },
    Progress {
        at_ms: u64,
    },
    Quota {
        at_ms: u64,
        used_percent: f64,
    },
}

fn parse_event(record: &[u8], line: usize) -> Result<Event, ParseError> {
    let (at_ms, kind) = match decode(record, line, ErrorKind::InvalidEvent)? {
        RawEvent::ToolOutput {
            at_ms,
            command,
            output,
            success,
        } => {
            if command.trim().is_empty() {
                return Err(ParseError::at(line, ErrorKind::InvalidEvent));
            }
            (
                at_ms,
                EventKind::ToolOutput {
                    command,
                    output,
                    success,
                },
            )
        }
        RawEvent::Progress { at_ms } => (at_ms, EventKind::Progress),
        RawEvent::Quota {
            at_ms,
            used_percent,
        } => {
            if !(0.0..=100.0).contains(&used_percent) {
                return Err(ParseError::at(line, ErrorKind::InvalidQuota));
            }
            (at_ms, EventKind::Quota { used_percent })
        }
    };
    if at_ms > MAX_TIMESTAMP_MS {
        return Err(ParseError::at(line, ErrorKind::InvalidTimestamp));
    }
    Ok(Event { at_ms, kind })
}

fn read_loopreceipt<R: BufRead>(mut reader: R, limits: Limits) -> Result<Vec<Event>, ParseError> {
    let mut scratch = Vec::with_capacity(8 * 1024);
    let mut total = 0usize;
    let mut line = 0usize;
    let mut header_ok = false;
    let mut events: Vec<Event> = Vec::new();

    while bounded_line(&mut reader, &mut scratch, &mut total, limits, line + 1)? {
        line += 1;
        if line > limits.physical_lines {
            return Err(ParseError::at(line, ErrorKind::TooManyLines));
        }
        if blank(&scratch) {
            continue;
        }
        if !header_ok {
            let header: Header = decode(&scratch, line, ErrorKind::InvalidHeader)?;
            if header.format != "loopreceipt" {
                return Err(ParseError::at(line, ErrorKind::InvalidHeader));
            }
            if header.schema_version != 1 {
                return Err(ParseError::at(line, ErrorKind::UnknownVersion));
            }
            header_ok = true;
            continue;
        }
        if events.len() == limits.events {
            return Err(ParseError::at(line, ErrorKind::TooManyEvents));
        }
        let event = parse_event(&scratch, line)?;
        if events
            .last()
            .is_some_and(|previous| event.at_ms < previous.at_ms)
        {
            return Err(ParseError::at(line, ErrorKind::TimeReversed));
        }
        events.push(event);
    }

    if !header_ok {
        return Err(ParseError::at(line + 1, ErrorKind::MissingHeader));
    }
    if events.is_empty() {
        return Err(ParseError::at(line + 1, ErrorKind::NoEvents));
    }
    Ok(events)
}

/// Parse the selected explicit source. This code never opens account files,
/// locates Codex sessions, invokes a model, or writes raw records.
pub fn parse<R: BufRead>(reader: R) -> Result<Vec<Event>, ParseError> {
    read_loopreceipt(reader, LIMITS)
}

#[cfg(test)]
#[path = "parse_tests.rs"]
mod tests;
