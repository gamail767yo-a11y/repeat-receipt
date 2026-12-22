#!/usr/bin/env python3
"""Synthetic-only smoke comparison. Never reads directories or native session data."""
import argparse
import json
import subprocess
from collections import deque
from fractions import Fraction
from pathlib import Path

HEADER = {"schema_version": 1, "format": "loopreceipt"}
KEEP = 20
MAX_AGE = 300000
NEEDED = 3

def rows(n, tag="shared"):
    return "\n".join(f"Invented calibration row with marker {tag}, record {i}." for i in range(n))

def calls(commands, output=None, elapsed=None):
    elapsed = elapsed if elapsed is not None else list(range(100, 100*(len(commands)+1), 100))
    if output is None:
        output = [rows(4)] * len(commands)
    return [{"kind":"tool_output", "command":command, "output":out, "success":True, "at_ms":ms}
            for command,out,ms in zip(commands, output, elapsed, strict=True)]

def progress(at_ms):
    return {"kind":"progress", "at_ms":at_ms}

def compare(events, *, exact):
    """Independently detect episodes by comparing each current result to one prior."""
    history = deque(maxlen=KEEP)
    intervals = []
    start = end = None
    streak = 0
    origin = events[0]["at_ms"]

    def finish():
        nonlocal start, end, streak
        if streak >= NEEDED:
            intervals.append((start - origin, end - origin, streak))
        start = end = None
        streak = 0

    for e in events:
        if e["kind"] == "progress":
            finish()
            history.clear()
            continue
        if e["kind"] != "tool_output" or not e["success"]:
            continue
        s = {line.strip() for line in e["output"].split("\n") if len(line.strip()) >= 24}
        if len(s) < 3:
            continue
        while history and e["at_ms"] - history[0][0] > MAX_AGE:
            history.popleft()
        eligible = []
        for order, (time, name, previous) in enumerate(history):
            score = Fraction(len(s & previous), len(s))
            if (exact and e["command"] == name) or (not exact and score >= Fraction(3,4)):
                eligible.append((Fraction(1) if exact else score, order, time))
        if eligible:
            _, _, seed = max(eligible)   # strongest overlap, latest event in ties
            start = seed if start is None else min(start, seed)
            end = e["at_ms"]
            streak += 1
        else:
            finish()
        history.append((e["at_ms"], e["command"], s))
    finish()
    return intervals

def cases():
    names=["cat sample.txt", "head sample.txt", "sed sample.txt", "rg sample.txt"]
    one=["cat sample.txt"] * 4
    distinct=[rows(4,str(i)) for i in range(4)]
    three=rows(3)
    mixed=[rows(4)] + [three+"\nUnrelated and invented calibration line number: "+str(i) for i in range(3)]
    low=[rows(4)] + [rows(2)+"\n"+rows(2,"disjoint-"+str(i)) for i in range(3)]
    split=sorted(calls(one+one, elapsed=[100,200,300,400,1000,1100,1200,1300])+[progress(800)], key=lambda e:e["at_ms"])
    too_many_pivots=calls(["seed"] + ["ordinary "+str(i) for i in range(20)] + ["late "+str(i) for i in range(3)],
        [rows(4)] + [rows(4,"pivot"+str(i)) for i in range(20)] + [rows(4)]*3)
    invalid=[{**e,"success":False} for e in calls(one)]
    return [
        ("same-command-duplicate", calls(one), 1),
        ("different-commands-identical-output", calls(names), 1),
        ("different-commands-overlap-three-of-four", calls(names,mixed), 1),
        ("same-command-progressive-output", calls(one,distinct), 0),
        ("different-commands-overlap-two-of-four", calls(names,low), 0),
        ("short-boilerplate-ignored", calls(one,["ok\nready"]*4), 0),
        ("failed-command-ignored", invalid, 0),
        ("two-episodes-separated-by-progress", split, 2),
        ("no-episode-crossing-progress", calls(one)[:3]+[progress(350)]+[{**e,"at_ms":e["at_ms"]+400} for e in calls(one)[:3]], 0),
        ("exact-300000ms-window-boundary", calls(names,elapsed=[0,300000,300100,300200]), 1),
        ("expired-history", calls(names,elapsed=[0,300001,600002,900003]), 0),
        ("history-has-max-twenty-results", too_many_pivots, 0),
    ]

def invoke(binary, events):
    content = "\n".join(json.dumps(obj,ensure_ascii=False) for obj in [HEADER]+events)+"\n"
    child = subprocess.run([str(binary),"-","--output","json"], input=content,
                          text=True,capture_output=True,check=True,timeout=10)
    report = json.loads(child.stdout)
    return [tuple(e[k] for k in ("start_offset_ms","end_offset_ms","repeated_outputs")) for e in report["episodes"]]

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary",type=Path,help="Locally built Repeat Receipt binary; stdin receives synthetic JSONL only")
    opts=parser.parse_args()
    if opts.binary: opts.binary = opts.binary.resolve(strict=True)
    rows=[]
    for name, events, expected in cases():
        plain=compare(events,exact=True)
        oracle=compare(events,exact=False)
        if len(oracle)!=expected:
            raise SystemExit(f"reference disagreed with labeled ground truth: {name}: {oracle} != {expected}")
        app=invoke(opts.binary,events) if opts.binary else None
        if app is not None and app!=oracle:
            raise SystemExit(f"CLI disagreed with labeled ground truth: {name}: {app} != {expected}")
        rows.append(dict(case=name,expected=expected,exact_command_baseline=len(plain),
                         independent_overlap_reference=len(oracle),repeat_receipt=len(app) if app is not None else None,
                         reference_intervals=oracle,actual_intervals=app))
    print(json.dumps({"scope":"Synthetic examples only; not competitor, precision, quota, or speed benchmarks.",
          "exact_matches":sum(r["expected"]==r["exact_command_baseline"] for r in rows),
          "product_matches":sum(r["expected"]==r["repeat_receipt"] for r in rows) if opts.binary else None,
          "cases":rows},indent=2))

if __name__ == "__main__":
    main()
