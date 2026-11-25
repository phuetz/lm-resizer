$ErrorActionPreference = "Stop"

$root = Resolve-Path (Join-Path $PSScriptRoot "..")
$target = "wasm32-unknown-unknown"
rustup target add $target
if ($LASTEXITCODE -ne 0) { throw "rustup target add failed" }
node (Join-Path $PSScriptRoot "build-release-artifact.cjs") wasm
if ($LASTEXITCODE -ne 0) { throw "WASM cargo build failed" }
. (Join-Path $PSScriptRoot "cargo-target-dir.ps1")
$targetDir = Get-CargoTargetDirectory $root
$artifact = Join-Path $targetDir "$target/release/lm_resizer_wasm.wasm"
if (-not (Test-Path $artifact)) { throw "WASM artifact not found: $artifact" }
$packageDir = Join-Path $root "packages\wasm"
New-Item -ItemType Directory -Force -Path $packageDir | Out-Null
Copy-Item $artifact (Join-Path $packageDir "lm_resizer_wasm.wasm")
Write-Host "WASM package artifact written to packages/wasm/lm_resizer_wasm.wasm"
