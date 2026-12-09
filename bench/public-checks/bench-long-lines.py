#!/usr/bin/env python3
"""Measure exact token accounting for long single-line outputs, without services."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import time


def positive(value):
    result = int(value)
    if result <= 0:
        raise argparse.ArgumentTypeError("sizes and timeout must be positive")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--work", type=Path, required=True, help="new private directory")
    parser.add_argument("--sizes", nargs="+", type=positive,
                        default=[250_000, 500_000, 1_000_000, 1_048_576, 20_000_000])
    parser.add_argument("--timeout", type=positive, default=60)
    args = parser.parse_args()
    if len(set(args.sizes)) != len(args.sizes):
        parser.error("sizes must be distinct")
    binary = args.binary.resolve(strict=True)
    work = args.work.resolve()
    work.mkdir(parents=True, exist_ok=False)
    home = work / "home"
    home.mkdir()
    env = dict(os.environ, HOME=str(home), USERPROFILE=str(home),
               LM_RESIZER_STATE_DIR=str(work / "state"))
    for key in ("LM_RESIZER_STORE", "LM_RESIZER_TEE", "LM_RESIZER_TRACKING"):
        env.pop(key, None)
    producer = "import pathlib,sys;sys.stdout.buffer.write(pathlib.Path(sys.argv[1]).read_bytes())"
    rows = []
    for size in args.sizes:
        raw = b"x" * size
        source = work / f"input-{size}.txt"
        source.write_bytes(raw)
        commands = {
            "tool-output": [str(binary), "tool-output", "--command", "cat", "--input", str(source), "--json"],
            "exec": [str(binary), "exec", "--json", "--", sys.executable, "-c", producer, str(source)],
        }
        for mode, command in commands.items():
            started = time.monotonic()
            result = subprocess.run(command, env=env, capture_output=True, timeout=args.timeout, check=True)
            elapsed = time.monotonic() - started
            report = json.loads(result.stdout)
            if report["output"].encode("utf-8") != raw:
                raise ValueError(f"{mode} changed the visible output at size {size}")
            if report["original_tokens"] != report["compressed_tokens"]:
                raise ValueError(f"{mode} changed the token count at size {size}")
            rows.append({"bytes": size, "mode": mode, "seconds": elapsed,
                         "tokens": report["original_tokens"], "raw_sha256": hashlib.sha256(raw).hexdigest(),
                         "literal_view": True})
            print(f"{size} {mode}: {elapsed:.3f}s, literal output", flush=True)
    result = {"binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
              "scope": "one sequential cold CLI process per size and mode; OS cache not flushed; exec includes Python producer startup",
              "samples": rows}
    with (work / "results.json").open("x", encoding="utf-8") as out:
        json.dump(result, out, indent=2)
        out.write("\n")
    print(json.dumps(result), flush=True)


if __name__ == "__main__":
    main()
