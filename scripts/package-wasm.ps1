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
  $packJson = npm pack --json --pack-destination $dist | Out-String
  if ($LASTEXITCODE -ne 0) { throw "npm pack failed" }
} finally {
  Pop-Location
}

$packJson | Write-Host
# PowerShell uses OutputEncoding when piping text to a native process.
$OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$archiveName = $packJson | node (Join-Path $root "scripts/npm-pack-filename.cjs")
if ($LASTEXITCODE -ne 0) { throw "npm archive filename check failed" }
python (Join-Path $root "scripts/check-third-party-notices.py") --artifact (Join-Path $dist ($archiveName.Trim()))
if ($LASTEXITCODE -ne 0) { throw "npm archive notices check failed" }
Write-Host "WASM npm package artifact written to $dist"
