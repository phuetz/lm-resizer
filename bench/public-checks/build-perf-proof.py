#!/usr/bin/env python3
"""Build the measured binary and record Cargo's actual executable artifact."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess


ROOT = Path(__file__).resolve().parents[2]
SOURCE_PATHS = ("src", "crates", "Cargo.toml", "Cargo.lock", ".cargo", "build.rs", "rust-toolchain.toml")


def git(*args):
    return subprocess.check_output(("git", *args), cwd=ROOT)


def source_hashes():
    names = git("ls-files", "-z", "--cached", "--others", "--exclude-standard", "--", *SOURCE_PATHS)
    result = {}
    for raw in names.split(b"\0"):
        if not raw:
            continue
        name = raw.decode("utf-8")
        path = ROOT / name
        if path.is_symlink() and not path.resolve().is_relative_to(ROOT):
            raise RuntimeError(f"source symlink leaves the repository: {name}")
        result[name] = hashlib.sha256(path.read_bytes()).hexdigest() if path.is_file() else None
    return result


def build(profile):
    command = ["cargo", "build", "--locked", "--bin", "lm-resizer", "--message-format=json-render-diagnostics"]
    if profile == "release":
        command.append("--release")
    before = source_hashes()
    head = git("rev-parse", "HEAD").decode("ascii").strip()
    result = subprocess.run(command, cwd=ROOT, stdout=subprocess.PIPE, check=True, text=True)
    artifacts = []
    for line in result.stdout.splitlines():
        message = json.loads(line)
        target = message.get("target", {})
        if (message.get("reason") == "compiler-artifact" and target.get("name") == "lm-resizer"
                and "bin" in target.get("kind", []) and message.get("executable")):
            artifacts.append(message)
    if len(artifacts) != 1:
        raise RuntimeError(f"expected one Cargo executable artifact, got {len(artifacts)}")
    executable = Path(artifacts[0]["executable"]).resolve(strict=True)
    if not executable.is_file():
        raise RuntimeError("Cargo executable is not a file")
    if source_hashes() != before or git("rev-parse", "HEAD").decode("ascii").strip() != head:
        raise RuntimeError("source files or commit changed during the build")
    try:
        location = str(executable.relative_to(ROOT))
    except ValueError:
        location = "<external-target>/" + "/".join(executable.parts[-2:])
    proof = {
        "source_commit": head,
        "source_files": before,
        "source_tree_clean": not bool(git("status", "--porcelain", "--untracked-files=all", "--", *SOURCE_PATHS)),
        "build_command": command,
        "cargo_artifact": {
            "executable": location,
            "target": artifacts[0]["target"]["name"],
            "profile": artifacts[0]["profile"],
            "fresh": artifacts[0]["fresh"],
        },
        "rustc": subprocess.check_output(("rustc", "-Vv"), text=True),
        "binary_sha256": hashlib.sha256(executable.read_bytes()).hexdigest(),
    }
    return executable, proof


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--profile", choices=("debug", "release"), default="release")
    parser.add_argument("--output", type=Path, required=True, help="new proof file; never overwritten")
    args = parser.parse_args()
    if args.output.exists() or args.output.is_symlink():
        parser.error("output already exists")
    executable, proof = build(args.profile)
    with args.output.open("x", encoding="utf-8") as out:
        json.dump(proof, out, indent=2, ensure_ascii=False)
        out.write("\n")
    print(executable)


if __name__ == "__main__":
    main()
