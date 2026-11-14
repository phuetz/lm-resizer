$ErrorActionPreference = "Stop"

$root = Resolve-Path (Join-Path $PSScriptRoot "..")
python (Join-Path $root "scripts/check-third-party-notices.py")
if ($LASTEXITCODE -ne 0) { throw "third-party notices check failed" }
$dist = Join-Path $root "dist"
New-Item -ItemType Directory -Force -Path $dist | Out-Null

powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "build-wasm.ps1")
if ($LASTEXITCODE -ne 0) { throw "build-wasm.ps1 failed" }
$wasm = Join-Path $root "packages\wasm\lm_resizer_wasm.wasm"
if (-not (Test-Path $wasm)) { throw "missing WASM artifact: $wasm" }

Push-Location (Join-Path $root "packages\wasm")
try {
  npm pack --pack-destination $dist | Out-Host
  if ($LASTEXITCODE -ne 0) { throw "npm pack failed" }
} finally {
  Pop-Location
}

$version = (Get-Content (Join-Path $root "packages/wasm/package.json") -Raw | ConvertFrom-Json).version
python (Join-Path $root "scripts/check-third-party-notices.py") --artifact (Join-Path $dist "phuetz-lm-resizer-$version.tgz")
if ($LASTEXITCODE -ne 0) { throw "npm archive notices check failed" }
Write-Host "WASM npm package artifact written to $dist"
