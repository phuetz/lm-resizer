#!/usr/bin/env python3
"""Time a real ls -R walk with and without exec, verifying the captured bytes."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import time


def resolve_listing_command():
    ls = shutil.which("ls")
    if ls:
        return [ls, "-R"]
    if os.name == "nt":
        for tool in ("bash", "git"):
            found = shutil.which(tool)
            if found:
                for parent in Path(found).parents[:3]:
                    candidate = parent / "usr" / "bin" / "ls.exe"
                    if candidate.is_file():
                        return [str(candidate), "-R"]
        return ["cmd", "/d", "/c", "dir", "/s", "/b"]
    return ["ls", "-R"]


def positive(value):
    result = int(value)
    if result <= 0:
        raise argparse.ArgumentTypeError("runs and timeout must be positive")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--directory", type=Path, required=True)
    parser.add_argument("--work", type=Path, required=True, help="new private directory")
    parser.add_argument("--runs", type=positive, default=5)
    parser.add_argument("--timeout", type=positive, default=60)
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    directory = args.directory.resolve(strict=True)
    work = args.work.resolve()
    if work.is_relative_to(directory):
        parser.error("work must be outside the directory being listed")
    work.mkdir(parents=True, exist_ok=False)
    home = work / "home"
    home.mkdir()
    env = dict(os.environ, HOME=str(home), USERPROFILE=str(home), LC_ALL="C",
               LM_RESIZER_STATE_DIR=str(work / "state"))
    for key in ("LM_RESIZER_STORE", "LM_RESIZER_TEE", "LM_RESIZER_TRACKING"):
        env.pop(key, None)
    listing = resolve_listing_command()
    commands = {"native": listing, "exec": [str(binary), "exec", "--json", "--", *listing]}
    samples = []
    for index in range(args.runs):
        order = ["native", "exec"] if index % 2 == 0 else ["exec", "native"]
        observations = {}
        for mode in order:
            started = time.monotonic()
            result = subprocess.run(commands[mode], cwd=directory, env=env, capture_output=True,
                                    timeout=args.timeout, check=True)
            observations[mode] = (result, time.monotonic() - started)
        raw = observations["native"][0]
        if raw.stderr:
            raise ValueError("native ls produced stderr; choose a completely readable directory")
        report = json.loads(observations["exec"][0].stdout)
        if report["exit_code"] != raw.returncode or report["original_bytes"] != len(raw.stdout):
            raise ValueError("producer exit code or raw length changed")
        view = report["output"].encode("utf-8")
        recovered = view
        if report.get("tee_hint"):
            match = re.search(r"\[raw: ([0-9a-f]+)\]", report["tee_hint"])
            if not match:
                raise ValueError("unrecognized tee reference")
            recovered = subprocess.run([str(binary), "tee", "read", match[1]], env=env,
                                       capture_output=True, timeout=args.timeout, check=True).stdout
        if recovered != raw.stdout:
            raise ValueError("listing changed between invocations or recovery was not exact")
        samples.append({"order": order, "native_seconds": observations["native"][1],
                        "exec_seconds": observations["exec"][1], "raw_bytes": len(raw.stdout),
                        "raw_sha256": hashlib.sha256(raw.stdout).hexdigest(),
                        "view_bytes": len(view), "view_literal": view == raw.stdout,
                        "recovery_exact": True})
        print(f"pair {index + 1}: {len(raw.stdout)} bytes, exact recovery", flush=True)
    result = {"binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
              "scope": "real ls -R walk, alternating native and wrapped processes; OS cache not flushed",
              "samples": samples}
    with (work / "results.json").open("x", encoding="utf-8") as out:
        json.dump(result, out, indent=2)
        out.write("\n")
    print(json.dumps(result), flush=True)


if __name__ == "__main__":
    main()
