#!/usr/bin/env python3
"""Check the producer example through the actual repeat-receipt CLI."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
EXPORTER = ROOT / "examples" / "normalize_producer.py"
CAPTURE = ROOT / "fixtures" / "producer-example.jsonl"
EXPECTED = ROOT / "fixtures" / "producer-example-normalized.jsonl"
PRIVATE = b"synthetic-private-path-or-content"


def invoke(args, data=b""):
    return subprocess.run(
        [str(arg) for arg in args], input=data, capture_output=True, timeout=10
    )


def export(data, source="-"):
    return invoke([sys.executable, "-I", EXPORTER, source], data)


def normalized(data):
    result = export(data)
    assert result.returncode == 0 and not result.stderr, "export failed"
    return result.stdout


def rejected(result):
    assert result.returncode != 0, "invalid capture accepted"
    assert result.stdout == b"", "partial normalized output"
    assert PRIVATE not in result.stderr, "raw data or input filename in diagnostic"
    assert b"Traceback" not in result.stderr, "uncontrolled exception"


def receipt(binary, data, exact=False):
    args = [binary, "-", "--output", "json"]
    if exact:
        args.append("--exact-retries")
    result = invoke(args, data)
    assert result.returncode == 0 and not result.stderr, "receipt failed"
    return json.loads(result.stdout)


def main():
    assert len(sys.argv) == 2, "supply the built repeat-receipt CLI path"
    binary = Path(sys.argv[1]).resolve()
    capture = CAPTURE.read_bytes()
    expected = EXPECTED.read_bytes()

    # The frozen, separately specified normalized fixture is not made by
    # calling the exporter. Both file mode and stdin agree byte for byte.
    got = normalized(capture)
    assert got == expected
    file_result = export(b"", CAPTURE)
    assert file_result.returncode == 0 and file_result.stdout == expected
    assert not file_result.stderr

    # Run both inputs through both actual analyzer modes, compare full receipts.
    plain = receipt(binary, got)
    exact = receipt(binary, got, exact=True)
    assert plain == receipt(binary, expected)
    assert exact == receipt(binary, expected, exact=True)
    assert plain["processed_events"] == 10
    assert plain["outputs_considered"] == 4
    assert plain["failed_outputs"] == 0
    assert plain["insufficient_outputs"] == 4
    episode = plain["episodes"][0]
    assert len(plain["episodes"]) == 1
    assert episode["repeated_outputs"] == 3
    assert episode["distinct_commands"] == 4
    assert episode["quota_start_percent"] is None
    assert episode["quota_end_percent"] is None
    assert not exact["exact_retry_streaks"]
    assert "exact_retry_streaks" not in plain

    # The input's explicit progress event splits identical polling attempts.
    # Remove just that event; leave timing/labels/text unchanged.
    shorter = capture.replace(b'{"type":"progress","relative_ms":550}\n', b"")
    assert shorter != capture
    unsplit = normalized(shorter)
    assert unsplit == expected.replace(b'{"kind":"progress","at_ms":550}\n', b"")
    assert receipt(binary, unsplit)["episodes"] == plain["episodes"]
    unsplit_exact = receipt(binary, unsplit, exact=True)
    assert unsplit_exact["processed_events"] == 9
    assert unsplit_exact["exact_retry_streaks"] == [{
        "start_offset_ms": 400,
        "end_offset_ms": 700,
        "attempts": 4,
        "outcome": "successful_sparse_output",
    }]

    # Valid Unicode and opaque labels are retained; the intermediate JSONL
    # deliberately is not redacted, but the analyzer receipt is.
    header = capture.splitlines(keepends=True)[0]
    record = {"type": "result", "relative_ms": 9007199254740991,
              "label": "synthetic-private-path-or-content ; $(literal)",
              "text": "dummy café\nsynthetic-private-path-or-content", "success": False}
    unicode_trace = normalized(header + json.dumps(record, ensure_ascii=False).encode("utf-8") + b"\n")
    assert PRIVATE in unicode_trace
    assert json.loads(unicode_trace.splitlines()[1])["at_ms"] == 9007199254740991
    assert PRIVATE not in json.dumps(receipt(binary, unicode_trace)).encode("utf-8")

    # Any malformed suffix must fail with NO normalized prefix and no raw
    # input or path in diagnostics. All examples are synthetic.
    invalid = [
        b"",
        header,
        header.replace(b'"schema_version":1', b'"schema_version":true') + capture.splitlines(keepends=True)[1],
        capture + PRIVATE + b"\n",
        capture + b'{"type":"progress","relative_ms":699}\n',
        header + b'{"type":"progress"}\n',
        header + b'{"type":"progress","relative_ms":true}\n',
        header + b'{"type":"progress","relative_ms":1.5}\n',
        header + b'{"type":"progress","relative_ms":-1}\n',
        header + b'{"type":"progress","relative_ms":9007199254740992}\n',
        header + b'{"type":"progress","relative_ms":1,"relative_ms":2}\n',
        header + b'{"type":"result","relative_ms":0,"label":" ","text":"dummy","success":true}\n',
        header + b'{"type":"result","relative_ms":0,"label":"dummy","text":"dummy","success":1}\n',
        header + b'{"type":"quota","relative_ms":0,"used_percent":50}\n',
        header + b'{"type":"progress","relative_ms":NaN}\n',
        header + b'{"type":"result","relative_ms":0,"label":"dummy","text":"\\ud800","success":true}\n',
        header + b'\xff\n',
        header + b"x" * (256 * 1024 + 1) + b"\n",
    ]
    for data in invalid:
        rejected(export(data))
    with tempfile.TemporaryDirectory() as directory:
        secret_path = Path(directory) / PRIVATE.decode()
        rejected(export(b"", secret_path))  # missing regular file
        secret_path.mkdir()
        rejected(export(b"", secret_path))  # directory
        if hasattr(os, "mkfifo"):
            fifo = secret_path / "fifo"
            os.mkfifo(fifo)
            rejected(export(b"", fifo))
            link = secret_path / "link"
            link.symlink_to(CAPTURE)
            rejected(export(b"", link))

    print("Producer v1: stdin/file, both receipts, progress, UTF-8, privacy and invalid captures passed.")


if __name__ == "__main__":
    main()
