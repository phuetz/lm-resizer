param(
  [Parameter(Mandatory=$true)][ValidateSet('install','uninstall')][string]$Action,
  [Parameter(Mandatory=$true)][string]$Destination
)
$ErrorActionPreference = 'Stop'
if (-not [IO.Path]::IsPathRooted($Destination)) { throw 'Destination must be absolute' }
$files = @('lm-resizer.exe','LICENSE','THIRD-PARTY-NOTICES','LIRE-MOI.md','manage-windows.ps1')
function Hash($path) { (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant() }
if ($Action -eq 'install') {
  $expected = @{}
  Get-Content -LiteralPath (Join-Path $PSScriptRoot 'SHA256SUMS') | ForEach-Object {
    if ($_ -notmatch '^([a-f0-9]{64})  (.+)$') { throw 'Invalid checksum manifest' }
    $expected[$Matches[2]] = $Matches[1]
  }
  foreach ($name in $files) {
    if ((Hash (Join-Path $PSScriptRoot $name)) -ne $expected[$name]) { throw "Checksum mismatch: $name" }
  }
  if (Test-Path -LiteralPath $Destination) { throw 'Destination already exists; nothing overwritten' }
  New-Item -ItemType Directory -Path $Destination | Out-Null
  foreach ($name in $files) { Copy-Item -LiteralPath (Join-Path $PSScriptRoot $name) -Destination (Join-Path $Destination $name) }
  $manifest = foreach ($name in $files) { (Hash (Join-Path $Destination $name)) + '  ' + $name }
  $manifest | Set-Content -LiteralPath (Join-Path $Destination 'INSTALLED.sha256') -Encoding ASCII
  'lm-resizer-local-unsigned-v1' | Set-Content -LiteralPath (Join-Path $Destination '.lmr-local') -Encoding ASCII
  Write-Output "Installed NON SIGNE: $Destination"
} else {
  if ((Get-Content -LiteralPath (Join-Path $Destination '.lmr-local') -Raw).Trim() -ne 'lm-resizer-local-unsigned-v1') { throw 'Not a local package installation' }
  $expected = @{}
  Get-Content -LiteralPath (Join-Path $Destination 'INSTALLED.sha256') | ForEach-Object {
    if ($_ -notmatch '^([a-f0-9]{64})  (.+)$') { throw 'Invalid installed manifest' }
    $expected[$Matches[2]] = $Matches[1]
  }
  if ($expected.Count -ne $files.Count) { throw 'Unexpected installed manifest' }
  foreach ($name in $files) {
    if ((Hash (Join-Path $Destination $name)) -ne $expected[$name]) { throw "Changed file preserved: $name" }
  }
  foreach ($name in ($files + @('INSTALLED.sha256','.lmr-local'))) { Remove-Item -LiteralPath (Join-Path $Destination $name) }
  if (@(Get-ChildItem -LiteralPath $Destination -Force).Count -eq 0) { Remove-Item -LiteralPath $Destination }
  Write-Output 'Uninstalled; extra user files and application data preserved.'
}
