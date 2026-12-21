#!/usr/bin/env sh
set -eu

root="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
python3 "$root/scripts/check-public-tree.py" --source "$root"
python3 "$root/scripts/test-publication-reserves.py"
python3 "$root/scripts/check-third-party-notices.py"
python3 "$root/scripts/test-publication.py"
python3 "$root/scripts/test-publication-reprise.py"
python3 "$root/scripts/publication-urls.py" --check
node "$root/scripts/test-npm-pack-filename.cjs"
cd "$root"
# Binaries are read where Cargo builds them (CARGO_TARGET_DIR included), never
# from a hard-coded target/: a stale binary must not pass for the new one.
sh "$root/scripts/test-cargo-target-dir.sh"
target_dir="$("$root/scripts/cargo-target-dir.sh")"
export CARGO_TARGET_DIR="$target_dir"

# dist/ holds generated evidence and checksums only; a tracked copy goes stale
# (v0.2.3 shipped a SHA256SUMS that matched no published archive).
if command -v git >/dev/null 2>&1 && git rev-parse --git-dir >/dev/null 2>&1; then
  tracked="$(git ls-files dist)"
  if [ -n "$tracked" ]; then
    printf >&2 '%s\n' "dist/ must not be tracked by Git (generated files go stale):" "$tracked"
    exit 1
  fi
fi
node scripts/test-source-install-docs.cjs
node scripts/check-readme-parity.cjs
python3 bench/public-checks/reprise-doc-test.py
node scripts/test-release-paths.cjs
node scripts/test-binary-path-scan.cjs
node scripts/test-install-fallback.cjs
node bench/public-checks/test-comparison-name.cjs
node bench/public-checks/check-comparison-name.cjs
python3 bench/public-checks/ensure_oracle_source.py
python3 bench/public-checks/real-capture.py self-test
python3 bench/public-checks/test_check_native_surface.py
python3 bench/public-checks/test_source_similarity.py
python3 bench/public-checks/test_check_public_captures.py
python3 bench/public-checks/check_public_captures.py
python3 bench/public-checks/check_source_similarity.py
cargo fmt --check
# `docs/PUBLICATION.md` makes clippy a publication precondition; run it here so
# the aggregate gate cannot pass while a clippy error remains.
cargo clippy --workspace --all-targets --locked -- -D warnings
# `--workspace` is required to test all members since the root Cargo.toml doesn't define `default-members`.
cargo test --workspace --release
cargo check --release
cargo check --release --examples
node scripts/build-release-artifact.cjs native
# Rust paths are remapped by rustc; C sources compiled by build scripts need the same prefixes.
node scripts/check-binary-paths.cjs "$target_dir/release/lm-resizer"
python3 bench/public-checks/check_native_surface.py "$target_dir/release/lm-resizer"
python3 bench/public-checks/replay-failures.py "$target_dir/release/lm-resizer"
python3 bench/public-checks/check_windows_contract.py --binary "$target_dir/release/lm-resizer" --output "$target_dir/windows-contract.json"
rm -rf "$target_dir/release-bench-smoke"
python3 bench/public-checks/bench-long-lines.py --binary "$target_dir/release/lm-resizer" --work "$target_dir/release-bench-smoke/long-lines" --sizes 1024 >/dev/null
python3 bench/public-checks/bench-live-listing.py --binary "$target_dir/release/lm-resizer" --directory "$root/bench/corpus" --work "$target_dir/release-bench-smoke/live-listing" --runs 1 >/dev/null
rm -rf "$target_dir/release-bench-smoke"
"$root/scripts/smoke-proxy-preview.sh"
"$root/scripts/check-wasm-package.sh"
"$root/scripts/publish-wasm.sh" --dry-run
"$root/scripts/package-release.sh"
# The shipped archive, not only the build output: nothing of the builder may travel in it.
# (`a && b` ne ferait pas échouer `set -e` quand `a` échoue : un `if` le fait.)
for archive in dist/lm-resizer-*.tar.gz dist/lm-resizer-*.zip; do
  if [ -f "$archive" ]; then
    node scripts/check-binary-paths.cjs "$archive"
    node bench/public-checks/check-comparison-name.cjs "$archive"
  fi
done
"$root/scripts/check-publish-readiness.sh" >/dev/null
"$root/scripts/test-install-grok-skill.sh"
"$root/scripts/check-skills-sync.sh"
"$root/scripts/check-readme-install.sh"

printf '%s\n' "lm-resizer release check passed"
