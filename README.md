# Repeat Receipt

**[▶ Watch the short video walkthrough (MP4)](https://github.com/gamail767yo-a11y/repeat-receipt/releases/download/v0.2.0/repeat-receipt-narrated-v3.mp4)**

[**Try the no-install proof demo**](https://gamail767yo-a11y.github.io/repeat-receipt/) · [**Download v0.2.0**](https://github.com/gamail767yo-a11y/repeat-receipt/releases/tag/v0.2.0)

**Find repeated tool output without publishing your tool output.**

A coding agent can reissue commands under new IDs and keep seeing the same lines. Repeat Receipt reads one explicitly supplied diagnostic excerpt and produces a small receipt of possible loops: how many successful results repeated, how many commands were involved, and the minimum observed overlap. Its text and JSON reports leave out the originating commands and output.

This is an offline diagnostic, not an agent controller, token meter, or billing calculator.

[Worked example: Nine events, two reasons to inspect a retry](docs/field-note.md)

## See the difference in one minute

**Same capture, different diagnostic:** eight identical short/failure observations with a progress marker in between. The original long-output detector has no comparable results; the opt-in v0.2 exact-retry check exposes both candidate streaks without printing the source strings.

| Before (default) | After (with `--exact-retries`) |
| --- | --- |
| 0 long-output candidate episodes | 0 long-output episodes **+ 2 exact retry candidates** |
| 4 failed + 4 insufficient outputs | 4 consecutive failures; 4 consecutive sparse successes |

```sh
git clone https://github.com/gamail767yo-a11y/repeat-receipt.git
cd repeat-receipt
cargo run --locked -- fixtures/exact-retries.jsonl
cargo run --locked -- fixtures/exact-retries.jsonl --exact-retries
```

This example is **synthetic**. Inspect the [input](fixtures/exact-retries.jsonl), [default JSON proof](proof/default.json), and [opt-in JSON proof](proof/exact.json). Both commands return 0: a candidate is a reason to investigate, not proof of wasted tokens, a broken agent, or a billing event. The CLI is local; the first Cargo build may download dependencies. No model or account is required.

For saved non-Codex output, see the [checked offline producer example](docs/producer-example.md) in this development checkout. It uses a synthetic schema, not a native provider integration. Please use dummy records, never raw logs.

## Try the stable Linux binary without Cargo

On Linux x86-64, download the [v0.2.0 archive](https://github.com/gamail767yo-a11y/repeat-receipt/releases/download/v0.2.0/repeat-receipt-Linux-x86_64.tar.gz)
and [its SHA-256 file](https://github.com/gamail767yo-a11y/repeat-receipt/releases/download/v0.2.0/repeat-receipt-Linux-x86_64.tar.gz.sha256)
into a new empty directory. From that directory, verify before extracting and
running the bundled synthetic demonstration:

```sh
sha256sum -c repeat-receipt-Linux-x86_64.tar.gz.sha256 && \
  tar --no-same-owner -xzf repeat-receipt-Linux-x86_64.tar.gz && \
  ./repeat-receipt-bundle/repeat-receipt --version && \
  ./repeat-receipt-bundle/repeat-receipt --demo --output json
```

Expect version `0.2.0`, exit 0, nine processed events and one candidate
episode in the built-in dummy capture. No Cargo, browser, model or account
is needed. Stop if verification fails. This release provides a verified
Linux x86-64 binary, not a verified macOS or Windows binary.

To reproduce the short-retry example above with the same binary, save the
[pinned synthetic fixture](https://raw.githubusercontent.com/gamail767yo-a11y/repeat-receipt/v0.2.0/fixtures/exact-retries.jsonl)
as `exact-retries.jsonl` in that directory. Run separately:

```sh
./repeat-receipt-bundle/repeat-receipt exact-retries.jsonl --output json
./repeat-receipt-bundle/repeat-receipt exact-retries.jsonl --output json --exact-retries
```

Both return 0. The second receipt adds two exact retry candidates (one failed,
one sparse successful streak), not a verdict that either was wasted work.
No raw output or private log is needed.

## Try it

From a source checkout or extracted archive with Rust and Cargo. Rustup selects the pinned checkout toolchain; CI also exercises the declared Rust 1.85 minimum.

```sh
cargo run --locked -- --demo
cargo run --locked -- --demo --output json
```

The built-in sample is synthetic, includes repeats and an explicit progress marker, and makes no API calls. By default, a successful analysis returns **0** even when it finds a candidate loop. Invalid input returns **2**; do not interpret an error or missing report as no loop.

```sh
cargo run --locked -- ./fixtures/demo.jsonl --output json
cat ./fixtures/demo.jsonl | cargo run --locked -- -
```

Install both CLI commands from the tagged Git source with a single command (Rust 1.85+ and Cargo):

```sh
cargo install --locked --git https://github.com/gamail767yo-a11y/repeat-receipt.git --tag v0.2.0
```

No registry publication is needed. Alternatively, run `cargo install --locked --path .` from this source directory. After installation, `repeat-receipt --demo` runs the built-in synthetic example without a source checkout.

## Optional CI gate (development checkout only)

For a capture you deliberately selected, add `--fail-on-candidates` to
make a nonempty report of candidate episodes return **1**. If you also
enable `--exact-retries`, a nonempty exact retry streak report also fails
the gate. Without the opt-in, both modes retain their default success
status when analysis completes. Exit **2** means invalid input or report
failure; exit **0** means no requested gate failed, not proof that an
agent was efficient.

```sh
cargo build --locked
target/debug/repeat-receipt fixtures/exact-retries.jsonl --exact-retries \
  --fail-on-candidates --output json > receipt.json
```

The included synthetic example exits 1 and writes the same complete JSON
receipt as the ungated command. The corresponding text report is likewise
unchanged. Inspect the receipt before drawing conclusions: repeated polls
can be expected work, and candidate findings do not establish a billing
event, wasted effort or a broken agent. The gate does not stop or control
an active agent. This flag is not in the published stable v0.2.0 release; use the current
development checkout (unreleased version 0.2.1) to try it.

## Input format

Use a caller-selected file or stdin (`-`). Do not pass a project or home directory, and do not attach raw diagnostic input to a public issue. For portable producers the native JSONL format starts with a header, followed by one event per line. This version does not ingest native Codex logs or the raw `codex exec --json` event stream; an exporter must supply this deliberately small schema. Example:

```jsonl
{"schema_version":1,"format":"loopreceipt"}
{"at_ms":0,"kind":"quota","used_percent":22}
{"at_ms":100,"kind":"tool_output","command":"synthetic command","output":"A deliberately long synthetic output line","success":true}
{"at_ms":400,"kind":"progress"}
```

- `at_ms` is a nondecreasing millisecond clock shared by the events in the excerpt. Use relative milliseconds when you can. Output intervals are relative to the first event; the report does not preserve the source clock origin.
- Include only the output text you want analyzed, a command label or ID, and success status. A label or ID is opaque input; it is never run.
- Use `progress` to record a known milestone or change. Repeat Receipt does not run the command or inspect your repository.
- `quota` is optional. Reported endpoint values are simply the latest observations at or before each endpoint, when present. These observations are percentages on the caller's chosen quota meter, not measured usage attributable to the episode. Do not mix meters in one excerpt.

Input limits are 256 KiB per line, 32 MiB total, 10,000 events and 100,001 physical lines. Prefer a short, task-scoped excerpt.

## What counts as a possible loop?

The detector keeps up to 20 recent comparable successful results, no older than five minutes. A result is comparable if it contains at least three unique lines that are each at least 24 Unicode characters after trimming the edges. It compares sets of those lines, not command IDs: if one prior result contains at least 75% of the current result's lines, that result qualifies as a repeat. Three consecutive qualifying repeats form an episode. A comparable novel result or an explicit progress marker ends it. Failed or too-short results are counted separately and are not evidence of a repeat. The distinct-command count includes qualifying repeats and the earlier results they matched.

This is intentionally a narrow heuristic. Repeated test summaries or deliberate re-checks can legitimately qualify. Changes in wording, truncated data, short results, or missing records can hide a real loop. Content overlap does not say whether the commands were necessary, what changed on disk, how a provider billed the work, or how much time or quota would have been saved.

## Reading a receipt

`processed_events` includes all parsed events. `outputs_considered` counts the successful results with enough distinct long lines to compare; the diagnostic separately reports failures and insufficient results. Each reported episode has `start_offset_ms` and `end_offset_ms`, measured from the first event (start includes the earliest matched prior result), the number of qualifying repeated results, and the smallest overlap fraction across those results. Endpoint times do not measure active processing time.

## Privacy and sharing

- Repeat Receipt and its optional converter use only the input you name or pipe. It does not crawl Codex session directories, query an account, execute commands, or send a report.
- Reports contain derived numeric counts and elapsed times, not the source filename, any prompt, command text, tool-output content, raw command IDs, absolute timestamps, or text fingerprints.
- The source file itself still contains whatever you supplied. Review even a receipt before sharing: elapsed intervals, activity counts and optional quota readings can reveal patterns. Share the synthetic demonstration when actual telemetry is sensitive.

## Optional: capture a new Codex run

The core CLI accepts only the normalized format above. The separate `repeat-receipt-codex-normalize` executable can convert a **new, deliberately started** public `codex exec --json` stream on stdin:

```sh
set -o pipefail
codex exec --json "$YOUR_EXPLICIT_PROMPT" |
  repeat-receipt-codex-normalize --live |
  repeat-receipt - --output json
```

Set the prompt for a task you intend to run. This example **starts Codex** and uses your normal Codex allowance; the converter and analyzer do not start Codex themselves or access any session directory. Run it only with a task and a working directory you trust. The raw Codex stream is sensitive. The converter keeps opaque local equality labels for commands and sufficiently long output lines rather than emitting the source strings. This preserves overlap evidence but still exposes which observations are repeated, so review output before sharing.

The converter's elapsed times measure when events arrived at its stdin. Buffering can shift them; they are not historical timestamps, execution times, or per-call metering. Do not replay a saved log through `--live` and treat the timings as real. The converter does not infer quota values. Only a completed, non-empty file-change event counts as progress for this adapter.

## Prior work and motivation

[ccusage](https://github.com/ccusage/ccusage/blob/main/docs/guide/codex/index.md) provides usage totals by period or session. [Codex Quota Audit](https://github.com/dayowe/codex-quota-audit) provides offline workflow timelines, evidence coverage and privacy-aware reports. Repeat Receipt is a narrower alternative when you already have one excerpt and want a compact episode report about repeated lines in tool results. Counts are not directly comparable: a tool result can be repeated without being an extra model request, and a quota reading can change without a complete local record.

[Codex #69474](https://github.com/openai/codex/issues/69474) describes a developer seeing repeated reads without apparent progress in VS Code; [#68912](https://github.com/openai/codex/issues/68912) describes repeated audit rounds in a different workflow. These are users' incident reports, not controlled benchmarks. The demo is synthetic; it does not claim to reproduce or diagnose either incident.

## Development

```sh
cargo test --locked
```

[MIT License](LICENSE).

## Exact retries (v0.2.0, opt-in)

```sh
cargo run --locked -- fixtures/exact-retries.jsonl --output json --exact-retries
```

The original detector uses substantial successful output. The optional
`exact_retry_streaks` field adds separate evidence for repeated short
successes and repeated failures: at least four consecutive observations of
the same command, nonempty output and success status (outer whitespace
ignored); adjacent observations may be at most five minutes apart. An explicit
progress record, a different command/output/status, or a longer gap ends the
streak. Quota samples do not split it, and no quota is attributed to it.

The new check does not infer exact source equality from the existing
`--live` adapter's anonymized line aliases. Supply a prepared normalized
trace that you explicitly choose, not a private session log or provider
telemetry. Empty outputs do not prove equality. Expected polling can also
produce this pattern; it is a candidate for review, not proof of wasted
work. The feature does not detect backend retry errors unless they really
appear as explicit terminal tool outputs in the supplied data. Default
JSON/text stay unchanged without the flag.

Source motivation: [Codex #69474, Dec 20 2026](https://github.com/openai/codex/issues/69474)
reports repeated command output and lost implementation time.
[Claude Code #63863](https://github.com/anthropics/claude-code/issues/63863)
reports repeated no-op Bash calls without progress. These are users'
observations, not results from running this project on their sessions.
