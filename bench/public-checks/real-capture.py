#!/usr/bin/env python3
"""Capture a real command once and replay it with an independent visible-fact oracle.

This offline benchmark is not part of the CLI runtime. Captures can contain
private data: choose a private output directory and do not commit them.
"""

import argparse
from collections import Counter
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time
import unittest
import statistics
from contextlib import redirect_stdout


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def facts(kind, text, command):
    """List visible facts without decoding compressed references or archives."""
    if kind == "cat":
        return [text]
    if kind == "recursive":
        directory = ""
        result = []
        header_expected = True
        for line in text.splitlines():
            if not line:
                header_expected = True
                continue
            if header_expected and line.endswith(":"):
                directory = line[:-1]
                result.append(("directory", directory))
            else:
                result.append(("entry", directory + "/" + line))
            header_expected = False
        return result
    if kind == "grep":
        result, current_file = [], None
        for line in text.splitlines():
            match = re.match(r"^(.+?):([0-9]+):(.*)$", line)
            grouped = re.fullmatch(r"\[file\] (.*) \([0-9]+\):", line)
            numbered = re.match(r"^\s+([0-9]+): (.*)$", line)
            if match:
                result.append(tuple(match.groups()))
            elif grouped:
                current_file = grouped[1]
            elif re.match(r"^(.+): \d+ matches$", line):
                current_file = line.rsplit(": ", 1)[0]
            elif current_file and numbered:
                result.append((current_file, numbered[1], numbered[2]))
            elif line.strip():
                result.append(("literal", line))
        return result
    rows = []
    for line in text.splitlines():
        if not line.strip():
            continue
        if kind == "test" and Path(command[0]).name == "cargo":
            if re.fullmatch(r"test .+ \.\.\. ok", line):
                continue
            if re.match(r"^\s*(Compiling|Finished|Running|Doc-tests|running \d+ tests?)\b", line):
                continue
        if kind == "test" and Path(command[0]).name == "pytest":
            if re.fullmatch(r"[.sFxE]+\s*(\[\s*\d+%\])?", line.strip()):
                continue
        rows.append(line.strip())
    return rows


def missing(kind, raw, view, command):
    required = facts(kind, raw, command)
    if kind == "log":
        def commits(text):
            return {m[1]: m[0] for m in re.findall(
                r"(?ms)(^commit ([0-9a-f]{40,64})[^\n]*\n.*?)(?=^commit [0-9a-f]{40,64}|\Z)", text)}
        expected, actual = commits(raw), commits(view)
        if expected:
            lost = []
            for commit, record in expected.items():
                wanted = Counter(line.strip() for line in record.splitlines() if line.strip())
                present = Counter(line.strip() for line in actual.get(commit, "").splitlines())
                lost.extend(f"{commit}: {line}" for line in (wanted - present).elements())
            return required, lost
    if kind == "cat":
        return required, [] if view == raw else ["exact file content"]
    if kind == "ordered":
        present = iter(line.strip() for line in view.splitlines())
        return required, [fact for fact in required if not any(line == fact for line in present)]
    if kind in ("recursive", "grep"):
        present = Counter(facts(kind, view, command))
    else:
        present = Counter(line.strip() for line in view.splitlines())
    return required, list((Counter(required) - present).elements())


def capture(args):
    if not args.command:
        raise ValueError("a command after -- is required")
    if args.kind == "log" and Path(args.command[0]).name != "git":
        raise ValueError("the log oracle requires the git command")
    directory = args.output.resolve()
    directory.mkdir(mode=0o700, parents=True, exist_ok=False)
    before = time.monotonic()
    result = subprocess.run(args.command, cwd=args.directory, capture_output=True, timeout=args.timeout)
    duration = time.monotonic() - before
    if result.returncode < 0:
        raise ValueError("a producer terminated by signal cannot be replayed as a portable exit code")
    if result.stdout and result.stderr:
        raise ValueError("mixed stdout/stderr cannot be ordered from separate captures")
    raw = result.stdout or result.stderr
    raw.decode("utf-8")  # Refuse to silently replace non-UTF-8 data.
    (directory / "stdout").write_bytes(result.stdout)
    (directory / "stderr").write_bytes(result.stderr)
    metadata = {"kind": args.kind, "command": args.command, "exit_code": result.returncode,
                "stdout_sha256": sha256(result.stdout), "stderr_sha256": sha256(result.stderr),
                "seconds": duration}
    (directory / "capture.json").write_text(json.dumps(metadata, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps({"capture": str(directory), "exit_code": result.returncode,
                      "raw_bytes": len(raw), "sha256": sha256(raw)}, ensure_ascii=False))


REPLAYER = '''import json, os
from pathlib import Path
capture = Path(os.environ["LMR_CAPTURE"])
import sys
sys.stdout.buffer.write((capture / "stdout").read_bytes())
sys.stdout.buffer.flush()
sys.stderr.buffer.write((capture / "stderr").read_bytes())
sys.stderr.buffer.flush()
raise SystemExit(json.loads((capture / "capture.json").read_text())["exit_code"])
'''


def replay(args):
    if os.name != "posix":
        raise ValueError("replay currently requires a POSIX executable shim")
    capture_dir = args.capture.resolve()
    metadata = json.loads((capture_dir / "capture.json").read_text())
    streams = [(capture_dir / name).read_bytes() for name in ("stdout", "stderr")]
    for name, stream in zip(("stdout", "stderr"), streams):
        if sha256(stream) != metadata[name + "_sha256"]:
            raise ValueError(name + " capture hash mismatch")
    if all(streams):
        raise ValueError("mixed stdout/stderr cannot be ordered from separate captures")
    raw = (streams[0] or streams[1]).decode("utf-8")
    command = metadata["command"]
    name = Path(command[0]).name
    if not name or name in (".", ".."):
        raise ValueError("invalid executable name")
    out = args.output.resolve()
    out.mkdir(mode=0o700, parents=True, exist_ok=False)
    bindir = out / "bin"
    bindir.mkdir()
    (out / "home").mkdir()
    (out / "replay.py").write_text(REPLAYER)
    shim = bindir / name
    shim.write_text('#!/bin/sh\nexec "$LMR_PYTHON" "$LMR_REPLAYER"\n')
    shim.chmod(0o755)
    binary = args.binary.resolve(strict=True)
    env = dict(os.environ, HOME=str(out / "home"), LM_RESIZER_STATE_DIR=str(out / "state"),
               LMR_CAPTURE=str(capture_dir), LMR_REPLAYER=str(out / "replay.py"),
               LMR_PYTHON=sys.executable, PATH=str(bindir) + os.pathsep + os.environ.get("PATH", ""))
    for key in ("LM_RESIZER_STORE", "LM_RESIZER_TEE", "LM_RESIZER_TRACKING"):
        env.pop(key, None)
    started = time.monotonic()
    raw_replay = subprocess.run([str(shim), *command[1:]], capture_output=True, env=env,
                                timeout=args.timeout)
    raw_seconds = time.monotonic() - started
    if (raw_replay.stdout, raw_replay.stderr, raw_replay.returncode) != (*streams, metadata["exit_code"]):
        raise ValueError("capture shim changed the streams or producer exit code")
    started = time.monotonic()
    result = subprocess.run([str(binary), "exec", "--json", "--", str(shim), *command[1:]],
                            capture_output=True, env=env, timeout=args.timeout)
    duration = time.monotonic() - started
    report = json.loads(result.stdout)
    view = report["output"]
    required, lost = missing(metadata["kind"], raw, view, command)
    hint = report.get("tee_hint") or ""
    match = re.search(r"\[raw: ([0-9a-f]+)\]", hint)
    if match:
        recovered = subprocess.run([str(binary), "tee", "read", match[1]], capture_output=True,
                                   env=env, timeout=args.timeout)
        recovery_ok = recovered.returncode == 0 and recovered.stdout == raw.encode("utf-8")
    else:
        recovery_ok = view == raw
    good_exit = result.returncode == metadata["exit_code"] == report["exit_code"]
    summary = {"binary_sha256": sha256(binary.read_bytes()), "capture_sha256": sha256(raw.encode()),
               "kind": metadata["kind"], "raw_bytes": len(raw.encode()),
               "view_bytes": len(view.encode()), "facts": len(required), "missing_count": len(lost),
               "exit_preserved": good_exit, "recovery_exact": recovery_ok,
               "original_tokens": report["original_tokens"], "compressed_tokens": report["compressed_tokens"],
               "tokenizer": report.get("tokenizer"), "raw_replay_seconds": raw_seconds,
               "exec_seconds": duration, "added_seconds": duration - raw_seconds}
    (out / "view.txt").write_text(view)
    (out / "missing.json").write_text(json.dumps(lost, ensure_ascii=False, indent=2) + "\n")
    (out / "result.json").write_text(json.dumps(summary, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(summary, ensure_ascii=False))
    if lost or not good_exit or not recovery_ok:
        raise SystemExit(1)
    return summary


def compare(args):
    """Alternate fresh processes to reduce order bias on the same captured bytes."""
    if args.rounds < 1:
        raise ValueError("rounds must be at least one")
    output = args.output.resolve()
    output.mkdir(mode=0o700, parents=True, exist_ok=False)
    binaries = {"before": args.before, "after": args.after}
    samples = {name: [] for name in binaries}
    valid = True
    for index in range(args.rounds):
        order = ("before", "after") if index % 2 == 0 else ("after", "before")
        for label in order:
            run = output / f"{index + 1:04d}-{label}"
            options = argparse.Namespace(capture=args.capture, output=run,
                                         binary=binaries[label], timeout=args.timeout)
            try:
                with redirect_stdout(io.StringIO()):
                    result = replay(options)
            except SystemExit as error:
                if error.code != 1:
                    raise
                valid = False
                result = json.loads((run / "result.json").read_text())
            samples[label].append(result["exec_seconds"])
    summary = {"rounds": args.rounds, "order": "before/after alternated",
               "capture_sha256": result["capture_sha256"],
               "binary_sha256": {name: sha256(path.resolve(strict=True).read_bytes())
                                 for name, path in binaries.items()},
               "seconds": samples,
               "median_seconds": {name: statistics.median(values) for name, values in samples.items()},
               "all_oracles_and_recoveries_passed": valid}
    (output / "comparison.json").write_text(json.dumps(summary, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(summary, ensure_ascii=False))
    if not valid:
        raise SystemExit(1)


class OracleTests(unittest.TestCase):
    def test_duplicates_and_empty_directories_are_required(self):
        self.assertEqual(len(missing("grep", "a:1:x\na:1:x\n", "a:1:x\n", ["grep"])[1]), 1)
        self.assertTrue(missing("recursive", ".:\na\n\n./empty:\n", ".:\na\n", ["ls"])[1])
        raw = ".:\nphoto:\n\n./empty:\n"
        altered = ".:\n\n./photo:\n\n./empty:\n"
        self.assertTrue(missing("recursive", raw, altered, ["ls"])[1])

    def test_cat_preserves_whitespace_and_final_newline(self):
        for view in ("a\n", " a", " a\r\n"):
            self.assertTrue(missing("cat", " a\n", view, ["cat"])[1])

    def test_commit_body_cannot_move_to_another_commit(self):
        a, b = "a" * 40, "b" * 40
        raw = f"commit {a}\nAuthor: Alice\ncommit {b}\nAuthor: Bob\n"
        view = f"commit {a}\nAuthor: Bob\ncommit {b}\nAuthor: Alice\n"
        self.assertTrue(missing("log", raw, view, ["git"])[1])
        self.assertFalse(missing("log", raw, raw, ["git"])[1])

    def test_visible_references_do_not_replace_facts(self):
        self.assertTrue(missing("grep", "a:1:x\na:2:y\n", "a:1:x\n&0\n", ["grep"])[1])
        self.assertTrue(missing("test", "ERROR one\nERROR two\n", "ERROR one\n", ["pytest"])[1])

    def test_grouped_search_counts_only_visible_exact_matches(self):
        raw = "a.py:1:first\na.py:2:second\n"
        view = "[file] a.py (2):\n     1: first\n     2: second\n"
        self.assertFalse(missing("grep", raw, view, ["grep"])[1])
        self.assertEqual(len(missing("grep", raw, view.replace("     2: second\n", ""), ["grep"])[1]), 1)
        self.assertTrue(missing("grep", "a.py:1:    first\n", view, ["grep"])[1])

    def test_order_and_duplicates_are_required(self):
        raw = "ERROR one\ncheckpoint\nERROR one\n"
        self.assertFalse(missing("ordered", raw, raw, ["docker"])[1])
        self.assertTrue(missing("ordered", raw, "checkpoint\nERROR one\n", ["docker"])[1])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="action", required=True)
    c = sub.add_parser("capture")
    c.add_argument("--directory", type=Path, required=True)
    c.add_argument("--output", type=Path, required=True)
    c.add_argument("--kind", choices=("cat", "grep", "recursive", "log", "test", "ordered", "lines"), required=True)
    c.add_argument("--timeout", type=int, default=600)
    c.add_argument("command", nargs=argparse.REMAINDER)
    r = sub.add_parser("replay")
    r.add_argument("--capture", type=Path, required=True)
    r.add_argument("--output", type=Path, required=True)
    r.add_argument("--binary", type=Path, required=True)
    r.add_argument("--timeout", type=int, default=600)
    c = sub.add_parser("compare")
    c.add_argument("--capture", type=Path, required=True)
    c.add_argument("--output", type=Path, required=True)
    c.add_argument("--before", type=Path, required=True)
    c.add_argument("--after", type=Path, required=True)
    c.add_argument("--rounds", type=int, default=5)
    c.add_argument("--timeout", type=int, default=600)
    sub.add_parser("self-test")
    args = parser.parse_args()
    if args.action == "capture":
        if args.command and args.command[0] == "--":
            args.command = args.command[1:]
        capture(args)
    elif args.action == "replay":
        replay(args)
    elif args.action == "compare":
        compare(args)
    else:
        unittest.main(argv=[sys.argv[0]], exit=True)


if __name__ == "__main__":
    main()
