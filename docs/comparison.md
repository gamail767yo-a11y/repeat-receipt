# Reproducible synthetic comparison

`scripts/compare.py` checks the Rust CLI against a small independent Python
reference. The Python script invents the records itself and passes them over
standard input. It does not run any of the commands in those records, read
agent sessions, or require a model or API key.

```sh
cargo build --locked --offline  # Omit --offline the first time to fetch dependencies.
python3 scripts/compare.py --binary target/debug/repeat-receipt
```

The reference compares sets of long trimmed lines, counts consecutive qualifying
matches, and verifies the count, bounds and number of repeats in each episode.
The control detector uses exact command labels instead of content overlap.
Both apply the same minimum content, age and history size, repeat count,
success criteria and explicit progress boundaries.

On these 12 deliberately constructed examples, Repeat Receipt and the
independent reference matched the written expectations in **12/12**. Exact
command labels matched **8/12**. The label-only detector missed three
designed cases with different commands and falsely flagged a command whose
result kept changing. These examples check behavior, not real-world detection
accuracy, runtime speed, subscriptions, costs, or quota attribution.

[ccusage](https://github.com/ccusage/ccusage/blob/main/docs/guide/codex/index.md)
reports token usage; this project does not calculate it.
[LoopGuard](https://github.com/loop-eng/loopguard) monitors active processes
and can pause or block tool calls. [agentfdr](https://github.com/kamihork/agentfdr)
offers after-the-fact tool-sequence analysis and is a closer conceptual
alternative. None of those products was used as the numerical control here.
