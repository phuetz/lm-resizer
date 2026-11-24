# Resolve the workspace target directory exactly as Cargo does.
function Get-CargoTargetDirectory {
  param([Parameter(Mandatory = $true)][string]$Root)
  Push-Location $Root
  try {
    $metadata = cargo metadata --format-version 1 --no-deps | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0 -or -not $metadata.target_directory) {
      throw "cargo metadata failed to resolve target_directory"
    }
    return $metadata.target_directory
  } finally {
    Pop-Location
  }
}
