param([Parameter(Mandatory = $true)][string]$ArchiveDir)
$ErrorActionPreference = "Stop"

function Remove-LmResizerTemporaryPath {
  param([Parameter(Mandatory = $true)][string]$LiteralPath)
  # Processes are reaped before this call; antivirus/indexers can still hold
  # a transient Windows file lock. Cleanup must not replace the real result.
  for ($attempt = 1; $attempt -le 10; $attempt++) {
    try {
      if (Test-Path -LiteralPath $LiteralPath) {
        Remove-Item -LiteralPath $LiteralPath -Recurse -Force -ErrorAction Stop
      }
      return
    } catch {
      if ($attempt -eq 10) {
        Write-Warning "Cleanup left '$LiteralPath' after $attempt attempts: $($_.Exception.Message)" -WarningAction Continue
        return
      }
      Start-Sleep -Milliseconds ([Math]::Min(1000, 200 * $attempt))
    }
  }
}

$root = Resolve-Path (Join-Path $PSScriptRoot "..")
$manifest = Get-Content -LiteralPath (Join-Path $root "Cargo.toml") -Raw
if ($manifest -notmatch '(?m)^version = "([^"]+)"') { throw "Missing package version" }
$version = $Matches[1]
$archive = "lm-resizer-$version-windows-x86_64.zip"
$sourceDir = (Resolve-Path $ArchiveDir).Path
foreach ($name in @($archive, "$archive.sha256")) {
  if (-not (Test-Path -LiteralPath (Join-Path $sourceDir $name))) { throw "Missing $name" }
}

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("lm-resizer-smoke-" + [guid]::NewGuid().ToString("N"))
$release = Join-Path $tmp "release"
$bad = Join-Path $tmp "bad"
$wrongName = Join-Path $tmp "wrong-name"
$wrongVersion = Join-Path $tmp "wrong-version"
$installDir = Join-Path $tmp "bin de test"
New-Item -ItemType Directory -Path $release, $bad, $wrongName, $wrongVersion | Out-Null
$savedVersion = $env:LM_RESIZER_VERSION
$savedBase = $env:LM_RESIZER_RELEASE_BASE_URL
$savedDest = $env:LM_RESIZER_INSTALL_DIR
$savedSkip = $env:LM_RESIZER_SKIP_PATH_UPDATE
$savedProcessPath = $env:PATH
try {
  foreach ($name in @($archive, "$archive.sha256")) {
    Copy-Item -LiteralPath (Join-Path $sourceDir $name) -Destination $release
    Copy-Item -LiteralPath (Join-Path $sourceDir $name) -Destination $bad
  }

  # Archives signed by a throwaway key, written into a copy of the installer: the real key never
  # leaves the maintainer, and the repository installer is never modified. Windows PowerShell
  # 5.1 has no ExportSubjectPublicKeyInfo: the DER is written here.
  function ConvertTo-Der([int]$Tag, [byte[]]$Content) {
    $n = $Content.Length
    $length = if ($n -lt 0x80) { [byte[]]@($n) } elseif ($n -lt 0x100) { [byte[]]@(0x81, $n) } else { [byte[]]@(0x82, [math]::Floor($n / 256), ($n % 256)) }
    return [byte[]](@($Tag) + $length + $Content)
  }
  function ConvertTo-DerInteger([byte[]]$Value) {
    if ($Value[0] -ge 0x80) { $Value = [byte[]](@(0) + $Value) }
    return ConvertTo-Der 0x02 $Value
  }
  function Get-SubjectPublicKeyInfo($Key) {
    $parameters = $Key.ExportParameters($false)
    $rsaKey = ConvertTo-Der 0x30 ([byte[]]((ConvertTo-DerInteger $parameters.Modulus) + (ConvertTo-DerInteger $parameters.Exponent)))
    $algorithm = [byte[]](0x30, 0x0D, 0x06, 0x09, 0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x01, 0x01, 0x05, 0x00)
    $bits = ConvertTo-Der 0x03 ([byte[]](@(0) + $rsaKey))
    return [Convert]::ToBase64String((ConvertTo-Der 0x30 ([byte[]]($algorithm + $bits))))
  }
  function Set-ReleaseSignature([string]$Directory, $Key, [string]$Name = $archive) {
    $bytes = [IO.File]::ReadAllBytes((Join-Path $Directory $Name))
    $signature = $Key.SignData($bytes, [Security.Cryptography.HashAlgorithmName]::SHA256, [Security.Cryptography.RSASignaturePadding]::Pkcs1)
    [IO.File]::WriteAllBytes((Join-Path $Directory "$Name.sig"), $signature)
  }
  $signingKey = New-Object Security.Cryptography.RSACryptoServiceProvider -ArgumentList 3072
  $otherKey = New-Object Security.Cryptography.RSACryptoServiceProvider -ArgumentList 3072
  $installer = Join-Path $tmp "install.ps1"
  $shipped = Get-Content -LiteralPath (Join-Path $root "install.ps1") -Raw
  $keyed = $shipped -replace "(?m)^\`$releaseSpkiDer = '[A-Za-z0-9+/=]*'", ('$$releaseSpkiDer = ''' + (Get-SubjectPublicKeyInfo $signingKey) + "'")
  if ($keyed -eq $shipped) { throw "install.ps1 has no release key line" }
  [IO.File]::WriteAllText($installer, $keyed)
  Set-ReleaseSignature $release $signingKey
  Copy-Item -LiteralPath (Join-Path $release "$archive.sig") -Destination $bad
  $env:LM_RESIZER_VERSION = $version
  $env:LM_RESIZER_RELEASE_BASE_URL = $release

  # Exercise the installer's environment handling, stopping before any staging.
  & {
    function New-Item { throw 'Reached staging' }
    $env:LM_RESIZER_INSTALL_DIR = 'Env:\LM_RESIZER_TEST_DESTINATION'
    $caught = $null
    try { & $installer } catch { $caught = $_.Exception.Message }
    if ($caught -notlike '*must be a filesystem path*') { throw "Unexpected destination check: $caught" }
    Write-Host 'PASS non-filesystem destination refused before staging'

    $env:LM_RESIZER_INSTALL_DIR = Join-Path $tmp 'two;parts'
    foreach ($skip in '1', '0') {
      $env:LM_RESIZER_SKIP_PATH_UPDATE = $skip
      $caught = $null
      try { & $installer } catch { $caught = $_.Exception.Message }
      if ($skip -eq '1' -and $caught -ne 'Reached staging') {
        throw "Expected a literal directory when skipping PATH updates, got '$caught'"
      }
      if ($skip -eq '0' -and $caught -notlike '*semicolon*') {
        throw "Expected refusal before splitting the destination across PATH entries, got '$caught'"
      }
    }
    Write-Host 'PASS semicolon in destination allowed only when PATH update is skipped'
  }

  $env:LM_RESIZER_INSTALL_DIR = $installDir
  $env:LM_RESIZER_SKIP_PATH_UPDATE = "1"
  Get-Content -LiteralPath $installer -Raw | Invoke-Expression
  $binary = Join-Path $installDir "lm-resizer.exe"
  if (-not (Test-Path -LiteralPath $binary)) { throw "Installer did not create the binary" }
  $versionOutput = Join-Path $tmp "version.txt"
  $versionProcess = Start-Process -FilePath $binary -ArgumentList '--version' -NoNewWindow -Wait -PassThru -RedirectStandardOutput $versionOutput
  try {
    if ($versionProcess.ExitCode -ne 0) { throw "Installed binary failed ($($versionProcess.ExitCode))" }
    $output = (Get-Content -LiteralPath $versionOutput -Raw).Trim()
  } finally {
    $versionProcess.Dispose()
  }
  if ($output -notmatch [regex]::Escape("lm-resizer $version")) { throw "Wrong installed version: $output" }
  $before = (Get-FileHash -Algorithm SHA256 -LiteralPath $binary).Hash

  # Reproduce a PowerShell 5.1 child inheriting an unusable module search path.
  & {
    function Get-FileHash { throw "Get-FileHash must not be required by the installer" }
    $savedModules = $env:PSModulePath
    Push-Location -LiteralPath $tmp
    try {
      $env:PSModulePath = Join-Path $tmp "no modules"
      $env:LM_RESIZER_INSTALL_DIR = ".\relative bin"
      Get-Content -LiteralPath $installer -Raw | Invoke-Expression
      $relativeBinary = Join-Path $tmp 'relative bin\lm-resizer.exe'
      if (-not [IO.File]::Exists($relativeBinary)) { throw 'Binary missing from the relative PowerShell destination' }
    } finally {
      Pop-Location
      $env:LM_RESIZER_INSTALL_DIR = $installDir
      $env:PSModulePath = $savedModules
    }
  }


  # USERPROFILE alone does not isolate HKCU. Exercise the signed installer in
  # a child whose current-user registry and desktop belong to this test.
  $profileTest = Join-Path $root "tests/fixtures/windows_install_path.ps1"
  & powershell.exe -NoProfile -NonInteractive -Mta -File $profileTest -InstallerPath $installer -Sandbox $tmp -RunInstaller
  if ($LASTEXITCODE -ne 0) { throw "Isolated installer PATH test failed ($LASTEXITCODE)" }

  $repacked = Join-Path $tmp "repacked"
  Expand-Archive -LiteralPath (Join-Path $bad $archive) -DestinationPath $repacked
  if (-not (Test-Path -LiteralPath (Join-Path $repacked "docs\TOKEN-STATISTICS.md"))) {
    throw "release archive missing docs/TOKEN-STATISTICS.md"
  }
  Set-Content -LiteralPath (Join-Path $repacked "TAMPERED") -Value "tampered"
  Remove-Item -LiteralPath (Join-Path $bad $archive) -Force
  Compress-Archive -Path (Join-Path $repacked "*") -DestinationPath (Join-Path $bad $archive)
  $env:LM_RESIZER_RELEASE_BASE_URL = $bad
  $rejected = $false
  try { Get-Content -LiteralPath $installer -Raw | Invoke-Expression } catch {
    if ($_.Exception.Message -match 'SHA-256 mismatch') { $rejected = $true } else { throw }
  }
  if (-not $rejected) { throw "Installer accepted a tampered archive" }

  # The same tampered archive with its checksum recomputed: whoever can replace one release asset
  # can replace the other (security audit of 21 October 2026). Only the signature refuses it.
  $swapped = Join-Path $tmp "swapped"
  New-Item -ItemType Directory -Path $swapped | Out-Null
  Copy-Item -LiteralPath (Join-Path $bad $archive) -Destination $swapped
  $swappedHash = (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $swapped $archive)).Hash.ToLowerInvariant()
  Set-Content -LiteralPath (Join-Path $swapped "$archive.sha256") -Value "$swappedHash  $archive" -Encoding ASCII
  $env:LM_RESIZER_RELEASE_BASE_URL = $swapped
  foreach ($case in @('unsigned', 'old signature', 'other key')) {
    if ($case -eq 'old signature') { Copy-Item -LiteralPath (Join-Path $release "$archive.sig") -Destination $swapped -Force }
    if ($case -eq 'other key') { Set-ReleaseSignature $swapped $otherKey }
    $rejected = $false
    try { Get-Content -LiteralPath $installer -Raw | Invoke-Expression } catch {
      if ($_.Exception.Message -match 'Signature verification failed|\.sig') { $rejected = $true } else { throw }
    }
    if (-not $rejected) { throw "Installer accepted a swapped archive and checksum ($case)" }
  }

  Copy-Item -LiteralPath (Join-Path $sourceDir $archive) -Destination $wrongName
  $originalHash = (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $wrongName $archive)).Hash.ToLowerInvariant()
  Set-Content -LiteralPath (Join-Path $wrongName "$archive.sha256") -Value "$originalHash  WRONG.zip" -Encoding ASCII
  Copy-Item -LiteralPath (Join-Path $release "$archive.sig") -Destination $wrongName
  $env:LM_RESIZER_RELEASE_BASE_URL = $wrongName
  $rejected = $false
  try { Get-Content -LiteralPath $installer -Raw | Invoke-Expression } catch {
    if ($_.Exception.Message -match 'Invalid checksum file') { $rejected = $true } else { throw }
  }
  if (-not $rejected) { throw "Installer accepted a mismatched sidecar filename" }

  $otherVersion = "${version}-mismatch"
  $otherArchive = "lm-resizer-$otherVersion-windows-x86_64.zip"
  Copy-Item -LiteralPath (Join-Path $sourceDir $archive) -Destination (Join-Path $wrongVersion $otherArchive)
  Set-Content -LiteralPath (Join-Path $wrongVersion "$otherArchive.sha256") -Value "$originalHash  $otherArchive" -Encoding ASCII
  Set-ReleaseSignature $wrongVersion $signingKey $otherArchive
  $env:LM_RESIZER_VERSION = $otherVersion
  $env:LM_RESIZER_RELEASE_BASE_URL = $wrongVersion
  $rejected = $false
  try { Get-Content -LiteralPath $installer -Raw | Invoke-Expression } catch {
    if ($_.Exception.Message -match 'Archive has unexpected binary version') { $rejected = $true } else { throw }
  }
  if (-not $rejected) { throw "Installer accepted a wrong binary version" }

  $after = (Get-FileHash -Algorithm SHA256 -LiteralPath $binary).Hash
  if ($before -ne $after) { throw "Failed installation changed the binary" }
  Write-Host "PASS Windows binary install; signature, checksum, filename, version and PATH checks"
} finally {
  $env:LM_RESIZER_VERSION = $savedVersion
  $env:LM_RESIZER_RELEASE_BASE_URL = $savedBase
  $env:LM_RESIZER_INSTALL_DIR = $savedDest
  $env:LM_RESIZER_SKIP_PATH_UPDATE = $savedSkip
  $env:PATH = $savedProcessPath
  Remove-LmResizerTemporaryPath -LiteralPath $tmp
}
