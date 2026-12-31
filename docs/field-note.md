# Nine events, two reasons to inspect a retry

The synthetic excerpt contains four identical failures, one progress marker, and four identical short successes. None of the outputs meet the long-output detector’s criteria. A report with no long-output episodes is therefore the expected result.

With exact retries enabled, the same excerpt yields **two four-attempt streaks**, one on each side of the progress marker. The report shows counts, outcomes and elapsed offsets, not the source strings. It identifies repetition worth inspecting; it cannot tell whether a retry was useful or what it cost.

[Nine synthetic events](../fixtures/exact-retries.jsonl) · [Exact-retry result](../proof/exact.json) · [Default result](../proof/default.json)

## A polling loop is not automatically a bug

A [harness discussion](https://github.com/deepseek-ai/deepseek-harness/discussions/15509) describes an agent reissuing identical successful calls and asks for a live circuit breaker. Repeat Receipt is **not** that breaker: it analyzes a capture after the fact and never stops the caller. Four deliberate status polls and four stuck retries can look identical.

Try two **synthetic** captures with the installed CLI and Python 3. They have the same four short successful outputs; only the second includes an observed milestone between polls two and three.

```sh
python3 - <<'PY'
import json, subprocess

def outputs(start, n):
    return [dict(kind="tool_output", at_ms=1000*(start+i), command="demo-poll",
                 output="pending", success=True) for i in range(n)]

def streaks(events):
    records = [dict(schema_version=1, format="loopreceipt"), *events]
    data = "".join(json.dumps(x)+"\n" for x in records)
    run = subprocess.run(["repeat-receipt", "-", "--exact-retries", "--output", "json"],
                         input=data, text=True, capture_output=True, check=True)
    return [x["attempts"] for x in json.loads(run.stdout)["exact_retry_streaks"]]

assert streaks(outputs(0, 4)) == [4]
assert streaks(outputs(0, 2)+[dict(kind="progress", at_ms=2000)]+outputs(3, 2)) == []
print("Same four polls: one candidate without a milestone; none across a milestone.")
PY
```

Add a progress marker only when something actually changed. A quiet poll interval is not evidence of progress, and a reported streak is not proof of waste.
