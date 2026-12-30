#!/usr/bin/env python3
"""Offline reference exporter for this repository's synthetic producer schema."""

import json
import os
import stat
import sys

MAX_LINE = 256 * 1024
MAX_TOTAL = 32 * 1024 * 1024
MAX_EVENTS = 10_000
MAX_MS = 9_007_199_254_740_991
HEADER = {"schema_version": 1, "format": "synthetic-tool-capture"}


class InvalidCapture(Exception):
    """Messages are fixed diagnostics, never producer-controlled text."""


def pairs(entries):
    obj = {}
    for key, value in entries:
        if key in obj:
            raise ValueError("duplicate key")
        obj[key] = value
    return obj


def reject_constant(_value):
    raise ValueError("non-JSON constant")


def encoded(obj):
    return json.dumps(obj, ensure_ascii=False, separators=(",", ":")).encode("utf-8") + b"\n"


def exact_fields(obj, names):
    return isinstance(obj, dict) and set(obj) == names


def normalize(reader):
    # Hold the bounded normalized output until the entire capture validates.
    # A malformed last event must not leave a valid-looking prefix in a pipe.
    output = bytearray(encoded({"schema_version": 1, "format": "loopreceipt"}))
    total = count = 0
    previous = -1
    for index in range(1, MAX_EVENTS + 3):
        line = reader.readline(MAX_LINE + 2)
        if not line:
            break
        total += len(line)
        if total > MAX_TOTAL or len(line.rstrip(b"\n")) > MAX_LINE:
            raise InvalidCapture(f"line {index}: input exceeds capture limits")
        try:
            record = json.loads(
                line.decode("utf-8"), object_pairs_hook=pairs, parse_constant=reject_constant
            )
            if index == 1:
                if (
                    not exact_fields(record, set(HEADER))
                    or type(record["schema_version"]) is not int
                    or record != HEADER
                ):
                    raise InvalidCapture("line 1: expected synthetic producer v1 header")
                continue
            if count == MAX_EVENTS:
                raise InvalidCapture("capture exceeds event limit")
            if not isinstance(record, dict):
                raise InvalidCapture(f"line {index}: invalid event")
            ms = record.get("relative_ms")
            if type(ms) is not int or not 0 <= ms <= MAX_MS or ms < previous:
                raise InvalidCapture(f"line {index}: invalid relative timestamp")
            kind = record.get("type")
            if kind == "result":
                if (
                    not exact_fields(record, {"type", "relative_ms", "label", "text", "success"})
                    or not isinstance(record["label"], str)
                    or not record["label"].strip()
                    or not isinstance(record["text"], str)
                    or type(record["success"]) is not bool
                ):
                    raise InvalidCapture(f"line {index}: invalid result")
                event = {
                    "kind": "tool_output",
                    "at_ms": ms,
                    "command": record["label"],
                    "output": record["text"],
                    "success": record["success"],
                }
            elif kind == "progress" and exact_fields(record, {"type", "relative_ms"}):
                event = {"kind": "progress", "at_ms": ms}
            else:
                raise InvalidCapture(f"line {index}: invalid event")
            row = encoded(event)
        except (ValueError, UnicodeError, RecursionError, OverflowError):
            raise InvalidCapture(f"line {index}: invalid UTF-8 JSON") from None
        if len(row) - 1 > MAX_LINE or len(output) + len(row) > MAX_TOTAL:
            raise InvalidCapture(f"line {index}: normalized output exceeds capture limits")
        output.extend(row)
        count += 1
        previous = ms
    if not count:
        raise InvalidCapture("capture must contain a header and at least one event")
    return output


def open_regular(path):
    # Reject directories, special files and symbolic links, even if explicitly
    # named. O_NONBLOCK plus fstat avoids blocking on a substituted FIFO.
    flags = os.O_RDONLY | getattr(os, "O_NONBLOCK", 0) | getattr(os, "O_NOFOLLOW", 0)
    flags |= getattr(os, "O_BINARY", 0)
    if not stat.S_ISREG(os.lstat(path).st_mode):
        raise InvalidCapture("input is not a regular file")
    fd = os.open(path, flags)
    try:
        if not stat.S_ISREG(os.fstat(fd).st_mode):
            raise InvalidCapture("input is not a regular file")
        return os.fdopen(fd, "rb")
    except BaseException:
        os.close(fd)
        raise


def main(args):
    if len(args) != 1 or (args[0].startswith("-") and args[0] != "-"):
        print("Usage: python3 normalize_producer.py INPUT.jsonl|-", file=sys.stderr)
        return 2
    try:
        if args[0] == "-":
            output = normalize(sys.stdin.buffer)
        else:
            with open_regular(args[0]) as reader:
                output = normalize(reader)
        sys.stdout.buffer.write(output)
        sys.stdout.buffer.flush()
        return 0
    except InvalidCapture as error:
        print(f"normalize producer: {error}", file=sys.stderr)
    except (OSError, ValueError):
        print("normalize producer: cannot read input or write output", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
