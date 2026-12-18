#!/usr/bin/env python3
"""Differential CLI parity matrix: Go lazydocker v0.25.2 oracle vs lazydocker-rs.

Compares exit code, stdout and stderr bytes for each argument vector.
Usage: parity_check.py <rust-binary> <oracle-binary>
"""
import subprocess
import sys

CASES = [
    ["--help"],
    ["-h"],
    ["-c"],
    ["--config"],
    ["-d", "-c"],
    ["--badflag"],
    ["-f"],
    ["-p"],
    ["-z"],
    ["--nope", "x"],
    ["-z", "foo"],
    ["-f", "a.yml", "-c"],
    ["-fa.yml", "-c"],
    ["-p", "proj", "-c"],
    ["--file=a.yml", "--project=p", "-c"],
    ["-c=1"],
    ["-f", "a.yml", "-f", "b.yml", "-c"],
    ["--file", "a.yml", "-h"],
]


def run(binary, args):
    try:
        r = subprocess.run([binary] + args, capture_output=True, timeout=15)
        return r.returncode, r.stdout, r.stderr
    except subprocess.TimeoutExpired as e:
        return "TIMEOUT", e.stdout or b"", e.stderr or b""


def main():
    if len(sys.argv) != 3:
        print(__doc__)
        return 2
    rust, oracle = sys.argv[1], sys.argv[2]
    failures = 0
    for args in CASES:
        want = run(oracle, args)
        got = run(rust, args)
        if want != got:
            failures += 1
            print(f"FAIL {args}")
            print(f"  oracle rc={want[0]} stdout={len(want[1])}B stderr={len(want[2])}B")
            print(f"  rust   rc={got[0]} stdout={len(got[1])}B stderr={len(got[2])}B")
            print(f"  oracle stderr tail: {want[2][-90:]!r}")
            print(f"  rust   stderr tail: {got[2][-90:]!r}")
    print(f"cases: {len(CASES)}, failures: {failures}")
    print("RESULT:", "ALL PASS" if failures == 0 else "FAIL")
    return 0 if failures == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
