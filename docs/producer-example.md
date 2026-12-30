# Offline producer example (synthetic v1)

Repeat Receipt does not accept private session logs or an arbitrary provider's raw format. This local reference exporter illustrates an explicit input boundary for *another* tool that already has a selected, saved capture. The format is invented for the example; it is not a supported native provider schema or an automatic export integration.

Use Python 3 (standard library only) to read stdin (`-`) or one explicitly named regular file. The exporter does not discover directories, read account logs, execute supplied labels, call APIs, query quota or start an agent.

The UTF-8 JSONL input begins with this exact header, followed by one record per line:

```jsonl
{"schema_version":1,"format":"synthetic-tool-capture"}
{"type":"result","relative_ms":10,"label":"dummy status","text":"pending","success":true}
{"type":"progress","relative_ms":40}
```

- Supply a caller-observed, nondecreasing **relative** millisecond clock; each timestamp is required, nonnegative and no greater than 9,007,199,254,740,991. The exporter does not create timestamps or infer execution duration from arrival times.
- A result must contain exactly `type`, `relative_ms`, an opaque nonblank `label`, `text` and a boolean `success`.
- A known progress boundary must contain exactly `type` and `relative_ms`. Do not infer progress from an arbitrary command or message.
- There is no quota field in this example. Unknown/missing fields, duplicate keys, malformed records, reversed timestamps and oversized input or output are rejected with exit 2 and fixed diagnostics. The exporter buffers up to the normalized input limit (32 MiB), so invalid captures produce no valid-looking partial JSONL.
- The normalized JSONL still contains the supplied **raw labels, output text and relative timestamps**. The exporter does not anonymize them. Keep this intermediate data private; select only a small authorized excerpt and review a receipt before sharing. Use the synthetic fixture for public issues.

## Try the checked fixture

In a separate Bash step with `repeat-receipt` installed locally:

```bash
set -o pipefail
python3 -I examples/normalize_producer.py fixtures/producer-example.jsonl |
  repeat-receipt - --output json --exact-retries
```

Or pipe the input into the exporter:

```bash
set -o pipefail
cat fixtures/producer-example.jsonl |
  python3 -I examples/normalize_producer.py - |
  repeat-receipt - --output json
```

In this deliberately invented fixture, both modes process ten events, observe four comparable and four short successful results, and report one substantive candidate episode (three repeats across four labels). The exact-retry mode reports no streak because an explicit progress marker splits the four short polls. Removing that marker alone yields one four-attempt exact candidate; it does not prove wasted work or billing.

See the [producer fixture](../fixtures/producer-example.jsonl) and independently specified [equivalent normalized fixture](../fixtures/producer-example-normalized.jsonl). The test runs both through the real CLI, compares their full JSON receipts in both modes, checks the progress boundary, and rejects malformed captures without echoing private data.

From a source checkout:

```sh
cargo build --locked --bin repeat-receipt
python3 -I scripts/test-producer-example.py target/debug/repeat-receipt
```

The tests use only synthetic data and a test-owned temporary directory.
