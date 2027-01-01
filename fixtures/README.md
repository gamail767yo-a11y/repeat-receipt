# Synthetic calibration fixtures

Every identifier, command string, response, and token total here is invented. These data files are not actual user or Codex session logs. Their command strings are parsed as text; LoopReceipt does not execute them.

The scenarios are motivated by two public reports: [repeated read-only commands](https://github.com/openai/codex/issues/69474) and [an expensive audit loop](https://github.com/openai/codex/issues/68912). They do not recreate those sessions, verify the reported quota impact, or establish that any particular tool call caused a token charge.

The three explicit boundaries in `progress-boundaries.jsonl` represent a known completed edit, a known passing test, and a known delivery milestone, respectively. They are caller annotations, not claims that arbitrary writes, tests, or assistant messages demonstrate progress. The normalized schema records no raw action content for these milestones.

| File | Intent |
| --- | --- |
| `demo.jsonl` | Clearly repeated reads, two observed quota snapshots, and a later explicit progress marker. |
| `repeated-read.jsonl` | Different read commands keep returning the same substantive text. |
| `normal-progress.jsonl` | Several successful reads return different results, followed by visible progress. |
| `boilerplate.jsonl` | Repeated short or empty output is not evidence of a loop. |
| `short-successful-reads.jsonl` | Six identical short successful reads and three deliberate polls; see the [verified v0.2.0 field note](../docs/short-successful-reads.md). |
| `failures.jsonl` | Identical output from failed commands must not be confused with repeated successful reads. |
| `progress-boundaries.jsonl` | Explicit progress markers split separate read stretches. |
| `unknown-event.jsonl` | A syntactically valid event with an unsupported kind must be rejected. |
| `malformed-event.jsonl` | A physically invalid JSON row must not produce a partial verdict. |

## Offline producer reference

[The synthetic v1 producer example](../docs/producer-example.md) converts `producer-example.jsonl` to the deliberately separate hand-specified `producer-example-normalized.jsonl`. Both are dummy data. The intermediate normalized trace contains raw caller-supplied strings; keep actual traces private.

## One boundary, two detection lanes

The paired fixtures [without progress](progress-pair-unsplit.jsonl) and
[with progress](progress-pair-split.jsonl) contain the same four substantive
results and four identical short successful polls. The second fixture adds
exactly one caller-observed progress event between the second and third polls.

From a development checkout:

```sh
cargo run --locked -- fixtures/progress-pair-unsplit.jsonl --output json
cargo run --locked -- fixtures/progress-pair-split.jsonl --output json
cargo run --locked -- fixtures/progress-pair-unsplit.jsonl --output json --exact-retries
cargo run --locked -- fixtures/progress-pair-split.jsonl --output json --exact-retries
```

| Expected synthetic evidence | Without boundary | With boundary |
| --- | ---: | ---: |
| Default substantive candidate episodes | 1 | 0 |
| Additional opt-in exact retry streaks | 1 | 0 |

Each excerpt contains four comparable successful results and four insufficient
short results. The unsplit exact streak has four attempts; its substantive
episode has three repeats. Both ordinary CLI modes exit 0. The optional
`--fail-on-candidates` development flag returns 1 for the unsplit fixture and
0 for the split fixture, with unchanged receipt content.

The marker represents an actual milestone observed by the caller, not an
arbitrary command or assertion of progress. A candidate episode is not proof
of wasted work, billing, or hidden reasoning, and a clean report is not proof
of efficiency. These fixtures contain invented data only. The regression test
checks both CLI modes, the gate, and that the fixture files differ by one event.
