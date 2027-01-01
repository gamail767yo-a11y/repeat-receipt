# When a successful read keeps returning the same short result

A [Jan 1, 2027 Codex issue](https://github.com/openai/codex/issues/72007)
reports many identical, successful, short tool calls. That is the reporter’s
observation, not a diagnosis or benchmark produced by Repeat Receipt.
How would a small offline receipt describe this kind of pattern without
including the tool output itself?

The [synthetic input](../fixtures/short-successful-reads.jsonl) contains six
successful reads of the same invented revision label, one caller-observed
progress marker, then three short, deliberate polls. No command in this file
is run. The actual incident is not reproduced or analyzed here.

## Reproduce with the published Linux x86-64 v0.2.0 binary

From the root of this source checkout, create a fresh working directory.
Download the archive and checksum from the
[v0.2.0 release](https://github.com/gamail767yo-a11y/repeat-receipt/releases/tag/v0.2.0).
Stop if any download or checksum verification fails.

```sh
repo_root="$PWD"
workdir="$(mktemp -d)"
cd "$workdir"
curl -fL -o repeat-receipt-Linux-x86_64.tar.gz \
  https://github.com/gamail767yo-a11y/repeat-receipt/releases/download/v0.2.0/repeat-receipt-Linux-x86_64.tar.gz &&
curl -fL -o repeat-receipt-Linux-x86_64.tar.gz.sha256 \
  https://github.com/gamail767yo-a11y/repeat-receipt/releases/download/v0.2.0/repeat-receipt-Linux-x86_64.tar.gz.sha256 &&
sha256sum -c repeat-receipt-Linux-x86_64.tar.gz.sha256 &&
tar --no-same-owner -xzf repeat-receipt-Linux-x86_64.tar.gz &&
./repeat-receipt-bundle/repeat-receipt --version
```

The expected version is `0.2.0`. This was verified with the official Linux
x86-64 release asset; it does not demonstrate macOS or Windows packaging.
Once the binary has been downloaded, the checks below run offline with no
model, account, Cargo build or real diagnostic data.

```sh
./repeat-receipt-bundle/repeat-receipt \
  "$repo_root/fixtures/short-successful-reads.jsonl" --output json > default.json
./repeat-receipt-bundle/repeat-receipt \
  "$repo_root/fixtures/short-successful-reads.jsonl" --output json --exact-retries > exact.json
cmp default.json "$repo_root/proof/short-successful-reads-default.json"
cmp exact.json "$repo_root/proof/short-successful-reads-exact.json"
```

## Read the receipts

| Observation | Default | With `--exact-retries` |
| --- | ---: | ---: |
| Processed events | 10 | 10 |
| Insufficient outputs | 9 | 9 |
| Ordinary long-output episodes | 0 | 0 |
| Additional exact retry streaks | Not requested | 1 |

See the [default JSON](../proof/short-successful-reads-default.json) and
[opt-in JSON](../proof/short-successful-reads-exact.json). Both analyses exit
0. The exact streak records six attempts, `successful_sparse_output`, and
elapsed offsets 0–500 ms. Neither receipt prints the invented command or
response strings and both set `billing_inferred` to false.

The original detector requires three distinct sufficiently long lines in a
successful output. The opt-in detector instead recognizes at least four
consecutive equal nonempty short successes or failures (same command,
output and status, ignoring outer whitespace, within the adjacent gap
limit). A known progress marker separates runs. The three final polls are
below the four-attempt threshold; the absence of a candidate is not a verdict
that those polls were useful. The elapsed offsets are synthetic relative
timing, not measured execution or model durations.

This is evidence to investigate, not evidence of wasted tokens,
provider charges, hidden reasoning or a broken agent. The tool analyses
only a normalized file you explicitly supply. It does not read a live
session or control a running agent. Do not publish a real trace; even a
receipt can reveal patterns of activity. The checked-in dummy files are
sufficient to reproduce this example. The optional `--fail-on-candidates`
flag is not part of the published v0.2.0 binary.
