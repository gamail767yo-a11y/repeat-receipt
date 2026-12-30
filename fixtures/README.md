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
| `failures.jsonl` | Identical output from failed commands must not be confused with repeated successful reads. |
| `progress-boundaries.jsonl` | Explicit progress markers split separate read stretches. |
| `unknown-event.jsonl` | A syntactically valid event with an unsupported kind must be rejected. |
| `malformed-event.jsonl` | A physically invalid JSON row must not produce a partial verdict. |

## Offline producer reference

[The synthetic v1 producer example](../docs/producer-example.md) converts `producer-example.jsonl` to the deliberately separate hand-specified `producer-example-normalized.jsonl`. Both are dummy data. The intermediate normalized trace contains raw caller-supplied strings; keep actual traces private.
