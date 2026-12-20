$ErrorActionPreference = "Stop"
# Repository sources and generated inventories are UTF-8 on every platform.
$env:PYTHONUTF8 = "1"

$root = Resolve-Path (Join-Path $PSScriptRoot "..")
python (Join-Path $root "scripts/check-public-tree.py") --source $root
if ($LASTEXITCODE -ne 0) { throw "public-tree privacy check failed" }
python (Join-Path $root "scripts/test-publication-reserves.py")
if ($LASTEXITCODE -ne 0) { throw "publication reserve regressions failed" }
python (Join-Path $root "scripts/check-third-party-notices.py")
if ($LASTEXITCODE -ne 0) { throw "third-party notices check failed" }
python (Join-Path $root "scripts/test-publication.py")
if ($LASTEXITCODE -ne 0) { throw "publication regressions failed" }
python (Join-Path $root "scripts/test-publication-reprise.py")
if ($LASTEXITCODE -ne 0) { throw "publication review regressions failed" }
python (Join-Path $root "scripts/publication-urls.py") --check
if ($LASTEXITCODE -ne 0) { throw "publication URL inventory check failed" }
node (Join-Path $root "scripts/test-npm-pack-filename.cjs")
if ($LASTEXITCODE -ne 0) { throw "npm pack filename regressions failed" }
Set-Location $root
. (Join-Path $PSScriptRoot "cargo-target-dir.ps1")
$targetDir = Get-CargoTargetDirectory $root
$env:CARGO_TARGET_DIR = $targetDir

# dist/ holds generated evidence and checksums only; a tracked copy goes stale.
if ((Test-Path (Join-Path $root ".git")) -and (Get-Command git -ErrorAction SilentlyContinue)) {
  $trackedDist = git ls-files dist 2>$null
  if ($LASTEXITCODE -eq 0 -and $trackedDist) {
    throw "dist/ must not be tracked by Git (generated files go stale): $trackedDist"
  }
}

function Invoke-Checked {
  param(
    [Parameter(Mandatory = $true)]
    [string]$Label,
    [Parameter(Mandatory = $true)]
    [scriptblock]$Command
  )
  & $Command
  if ($LASTEXITCODE -ne 0) { throw "$Label failed" }
}

Invoke-Checked "historical capture hashes" { python bench/public-checks/test_check_public_captures.py FrozenEvidence }
Invoke-Checked "source install docs" { node scripts/test-source-install-docs.cjs }
Invoke-Checked "README parity" { node scripts/check-readme-parity.cjs }
Invoke-Checked "documentation" { python bench/public-checks/reprise-doc-test.py }
Invoke-Checked "release path flags" { node scripts/test-release-paths.cjs }
Invoke-Checked "binary path scanner regressions" { node scripts/test-binary-path-scan.cjs }
Invoke-Checked "installer fallback" { node scripts/test-install-fallback.cjs }
Invoke-Checked "comparison name regressions" { node bench/public-checks/test-comparison-name.cjs }
Invoke-Checked "comparison name" { node bench/public-checks/check-comparison-name.cjs }
Invoke-Checked "oracle source" { python bench/public-checks/ensure_oracle_source.py }
Invoke-Checked "real capture oracle" { python bench/public-checks/real-capture.py self-test }
Invoke-Checked "native public surface regressions" { python bench/public-checks/test_check_native_surface.py }
Invoke-Checked "source similarity regressions" { python bench/public-checks/test_source_similarity.py }
Invoke-Checked "public capture regressions" { python bench/public-checks/test_check_public_captures.py }
Invoke-Checked "source similarity" { python bench/public-checks/check_source_similarity.py }
Invoke-Checked "public captures" { python bench/public-checks/check_public_captures.py }
Invoke-Checked "cargo fmt --check" { cargo fmt --check }
# `docs/PUBLICATION.md` makes clippy a publication precondition; run it here so
# the aggregate gate cannot pass while a clippy error remains.
Invoke-Checked "cargo clippy --workspace --all-targets --locked -- -D warnings" { cargo clippy --workspace --all-targets --locked -- -D warnings }
# `--workspace` is required to test all members since the root Cargo.toml doesn't define `default-members`.
Invoke-Checked "cargo test --workspace --release" { cargo test --workspace --release }
Invoke-Checked "cargo check --release" { cargo check --release }
Invoke-Checked "cargo check --release --examples" { cargo check --release --examples }
Invoke-Checked "native release build" { node scripts/build-release-artifact.cjs native }
$binary = Join-Path $targetDir "release/lm-resizer.exe"
$built = Get-Item $binary
$sha256 = (Get-FileHash -Algorithm SHA256 $binary).Hash
Write-Host "Built release binary: $binary; SHA256=$sha256; LastWriteTimeUtc=$($built.LastWriteTimeUtc.ToString('o'))"
$contract = Join-Path $targetDir "windows-contract.json"
Invoke-Checked "native binary paths" { node scripts/check-binary-paths.cjs $binary }
Invoke-Checked "native public surface" { python bench/public-checks/check_native_surface.py $binary }
Invoke-Checked "failure replay" { python bench/public-checks/replay-failures.py $binary }
Invoke-Checked "Windows byte contracts" { python bench/public-checks/check_windows_contract.py --binary $binary --output $contract }
$benchSmoke = Join-Path $targetDir "release-bench-smoke"
if (Test-Path $benchSmoke) { Remove-Item -Recurse -Force $benchSmoke }
Invoke-Checked "long lines benchmark smoke" { python bench/public-checks/bench-long-lines.py --binary $binary --work (Join-Path $benchSmoke "long-lines") --sizes 1024 | Out-Null }
Invoke-Checked "live listing benchmark smoke" { python bench/public-checks/bench-live-listing.py --binary $binary --directory (Join-Path $root "bench/corpus") --work (Join-Path $benchSmoke "live-listing") --runs 1 | Out-Null }
if (Test-Path $benchSmoke) { Remove-Item -Recurse -Force $benchSmoke }
Invoke-Checked "smoke-proxy-preview.ps1" {
  powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "smoke-proxy-preview.ps1")
}
Invoke-Checked "check-wasm-package.ps1" {
  powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "check-wasm-package.ps1")
}
Invoke-Checked "WASM runtime smoke" { node packages/wasm/smoke.mjs }
Invoke-Checked "publish-wasm.ps1 -DryRun" {
  powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "publish-wasm.ps1") -DryRun
}
Invoke-Checked "package-release.ps1" {
  powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "package-release.ps1")
}
foreach ($archive in Get-ChildItem (Join-Path $root "dist") -File | Where-Object { $_.Name -match '\.(tar\.gz|zip)$' }) {
  Invoke-Checked "archive binary paths" { node scripts/check-binary-paths.cjs $archive.FullName }
  Invoke-Checked "archive comparison name" { node bench/public-checks/check-comparison-name.cjs $archive.FullName }
}
Invoke-Checked "installer regressions" { bash scripts/test-install-grok-skill.sh }
Invoke-Checked "skill synchronization" { bash scripts/check-skills-sync.sh }
Invoke-Checked "README installation" { bash scripts/check-readme-install.sh }
Invoke-Checked "check-publish-readiness.ps1" {
  powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "check-publish-readiness.ps1")
}

Write-Host "lm-resizer release check passed"
