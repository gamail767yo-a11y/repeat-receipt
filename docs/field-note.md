# Nine events, two reasons to inspect a retry

The synthetic excerpt contains four identical failures, one progress marker, and four identical short successes. None of the outputs meet the long-output detector’s criteria. A report with no long-output episodes is therefore the expected result.

With exact retries enabled, the same excerpt yields **two four-attempt streaks**, one on each side of the progress marker. The report shows counts, outcomes and elapsed offsets, not the source strings. It identifies repetition worth inspecting; it cannot tell whether a retry was useful or what it cost.

[Nine synthetic events](../fixtures/exact-retries.jsonl) · [Exact-retry result](../proof/exact.json) · [Default result](../proof/default.json)
