$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent

function Read-Helper {
  param([string]$Path, [string]$Name)
  $tokens = $null
  $parseErrors = $null
  $ast = [Management.Automation.Language.Parser]::ParseFile($Path, [ref]$tokens, [ref]$parseErrors)
  if ($parseErrors.Count) { throw "Invalid PowerShell in ${Path}: $parseErrors" }
  $function = $ast.Find({ param($node)
    $node -is [Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -eq $Name
  }, $true)
  if (-not $function) { throw "Missing $Name in $Path" }
  return [scriptblock]::Create($function.Extent.Text)
}

foreach ($source in @('install.ps1', 'scripts/test-install-binary.ps1')) {
  & {
    . (Read-Helper (Join-Path $root $source) 'Remove-LmResizerTemporaryPath')
    $script:attempts = 0
    $script:delays = @()
    $script:warnings = @()
    $script:exists = $true
    $script:permanent = $false
    function Test-Path { param($LiteralPath) return $script:exists }
    function Remove-Item {
      param($LiteralPath, [switch]$Recurse, [switch]$Force, $ErrorAction)
      if ($ErrorAction -ne 'Stop') { throw 'Removal must catch nonterminating errors' }
      $script:attempts++
      if ($script:permanent -or $script:attempts -lt 3) { throw 'simulated sharing violation' }
    }
    function Start-Sleep { param($Milliseconds) $script:delays += $Milliseconds }
    function Write-Warning {
      param($Message, $WarningAction)
      if ($WarningAction -ne 'Continue') { throw 'Cleanup warning could become terminating' }
      $script:warnings += $Message
    }
    Remove-LmResizerTemporaryPath 'temporary-test-path'
    if ($script:attempts -ne 3 -or $script:delays.Count -ne 2 -or $script:warnings.Count) {
      throw "Transient lock was not retried correctly: $source"
    }
    if (@($script:delays | Where-Object { $_ -le 0 -or $_ -gt 1000 }).Count) {
      throw "Invalid retry delay: $source"
    }
    $script:attempts = 0
    $script:delays = @()
    $script:permanent = $true
    # A persistent lock must allow successful installation to remain successful.
    Remove-LmResizerTemporaryPath 'temporary-test-path'
    if ($script:attempts -ne 10 -or $script:delays.Count -ne 9 -or $script:warnings.Count -ne 1) {
      throw "Persistent lock did not stop with a warning: $source"
    }
    $caught = $null
    try {
      try { throw 'original installation failure' }
      finally { Remove-LmResizerTemporaryPath 'temporary-test-path' }
    } catch { $caught = $_.Exception.Message }
    if ($caught -ne 'original installation failure') { throw "Cleanup masked the original error: $caught" }
    $script:exists = $false
    $script:attempts = 0
    Remove-LmResizerTemporaryPath 'already-removed'
    if ($script:attempts) { throw 'Absent temporary path should require no removal' }
    Write-Host "PASS cleanup retries, warning and original error: $source"
  }
}

& {
  . (Read-Helper (Join-Path $root 'install.ps1') 'Invoke-LmResizerVersion')
  # Model stdout EOF before process termination, including valid-looking
  # version output followed by a failed process exit.
  function New-Object { param($TypeName) return $script:fakeProcess }
  foreach ($exitCode in @(0, 9)) {
    $reader = [pscustomobject]@{}
    $reader | Add-Member ScriptMethod ReadToEnd { return "lm-resizer test-version`n" }
    $script:fakeProcess = [pscustomobject]@{
      StartInfo = [pscustomobject]@{ FileName = ''; Arguments = ''; UseShellExecute = $true; RedirectStandardOutput = $false }
      StandardOutput = $reader
      ExitCode = $null
      ExpectedExitCode = $exitCode
      Waited = $false
      Disposed = $false
    }
    $script:fakeProcess | Add-Member ScriptMethod Start { return $true }
    $script:fakeProcess | Add-Member ScriptMethod WaitForExit { $this.Waited = $true; $this.ExitCode = $this.ExpectedExitCode }
    $script:fakeProcess | Add-Member ScriptMethod Dispose { $this.Disposed = $true }
    $caught = $null
    try { $version = Invoke-LmResizerVersion 'test-program' } catch { $caught = $_.Exception.Message }
    if (-not $script:fakeProcess.Waited -or -not $script:fakeProcess.Disposed) { throw 'Process was not waited/disposed' }
    if ($exitCode -eq 0 -and ($caught -or $version -ne 'lm-resizer test-version')) { throw 'Successful version command failed' }
    if ($exitCode -ne 0 -and $caught -notlike 'Version command failed (9):*') { throw 'Failed version command was accepted' }
  }
  Write-Host 'PASS version process wait, disposal and exit status'
}

# Windows PowerShell 5.1 predates the $IsWindows automatic variable.
$windowsHost = $PSVersionTable.PSEdition -eq 'Desktop' -or $IsWindows

& {
  # Test the shipped verifier in memory, without running the installer or
  # exporting a private key. Reuse the smoke test's PowerShell 5.1 DER writer.
  . (Read-Helper (Join-Path $root 'install.ps1') 'Test-LmResizerReleaseSignature')
  foreach ($name in 'ConvertTo-Der', 'ConvertTo-DerInteger', 'Get-SubjectPublicKeyInfo') {
    . (Read-Helper (Join-Path $root 'scripts/test-install-binary.ps1') $name)
  }
  $key = if ($windowsHost) {
    [Security.Cryptography.RSACng]::new(3072)
  } else {
    [Security.Cryptography.RSA]::Create(3072)
  }
  try {
    $public = Get-SubjectPublicKeyInfo $key
    $data = [byte[]](0, 130, 255, 13, 10)
    $signature = $key.SignData($data, [Security.Cryptography.HashAlgorithmName]::SHA256, [Security.Cryptography.RSASignaturePadding]::Pkcs1)
    if (-not (Test-LmResizerReleaseSignature $public $data $signature)) { throw 'Valid signature refused' }
    $data[0] = 1
    if (Test-LmResizerReleaseSignature $public $data $signature) { throw 'Changed bytes accepted' }
    $data[0] = 0
    $signature[0] = $signature[0] -bxor 1
    if (Test-LmResizerReleaseSignature $public $data $signature) { throw 'Changed signature accepted' }
  } finally { $key.Dispose() }
  Write-Host 'PASS valid signature, modified data and modified signature'
}

if (-not $windowsHost) {
  Write-Host 'SKIP Windows-only checks: sharing violations, installation paths and concurrent publication'
  return
}

& {
  . (Read-Helper (Join-Path $root 'install.ps1') 'Install-LmResizerStagedBinary')
  $directory = Join-Path ([IO.Path]::GetTempPath()) ('lm-resizer-lock-' + [guid]::NewGuid().ToString('N'))
  New-Item -ItemType Directory -Path $directory | Out-Null
  $source = Join-Path $directory 'nouvelle version'
  $destination = Join-Path $directory 'version installee'
  [IO.File]::WriteAllText($source, 'new')
  [IO.File]::WriteAllText($destination, 'old')

  $lock = [IO.File]::Open($destination, 'Open', 'Read', 'Read')
  $script:retryDelays = @()
  $script:releaseOnRetry = $false
  function Start-Sleep {
    param([int]$Milliseconds)
    $script:retryDelays += $Milliseconds
    if ($script:releaseOnRetry) { $lock.Dispose() }
  }
  try {
    $caught = $null
    try { Install-LmResizerStagedBinary -Source $source -Destination $destination }
    catch { $caught = $_.Exception.Message }
    if ($caught -notlike '*after 10 attempts*' -or $script:retryDelays.Count -ne 9) {
      throw "Expected a bounded sharing-violation retry, got '$caught'"
    }
    if ([IO.File]::ReadAllText($destination) -ne 'old' -or [IO.File]::ReadAllText($source) -ne 'new') {
      throw 'Persistent lock changed the source or installed executable'
    }

    $script:retryDelays = @()
    $script:releaseOnRetry = $true
    Install-LmResizerStagedBinary -Source $source -Destination $destination
    if ($script:retryDelays.Count -ne 1 -or [IO.File]::ReadAllText($destination) -ne 'new') {
      throw 'Transient lock did not allow the staged executable to replace the old one'
    }
  } finally { $lock.Dispose() }
  Write-Host 'PASS Windows staged replacement and bounded sharing-violation retries'
}

& {
  # Only exercise the function. No installer invocation, registry change or download.
  . (Read-Helper (Join-Path $root 'install.ps1') 'Resolve-LmResizerInstallDirectory')
  $directory = Join-Path ([IO.Path]::GetTempPath()) ('install ' + [char]0xe9 + [guid]::NewGuid().ToString('N'))
  New-Item -ItemType Directory -Path $directory | Out-Null
  Push-Location -LiteralPath $directory
  try {
    $relative = Resolve-LmResizerInstallDirectory '.\relative bin'
    if ($relative -cne (Join-Path $directory 'relative bin')) { throw "Relative path persisted: $relative" }
    $caught = $null
    try { Resolve-LmResizerInstallDirectory 'Env:\LM_RESIZER_TEST_DESTINATION' } catch { $caught = $_.Exception.Message }
    if ($caught -notlike '*must be a filesystem path*') { throw "Unexpected destination check: $caught" }
    $caught = $null
    try { Resolve-LmResizerInstallDirectory '.\two;parts' } catch { $caught = $_.Exception.Message }
    if ($caught -notlike '*semicolon*') { throw "Expected refusal before splitting PATH: $caught" }
    $literal = Resolve-LmResizerInstallDirectory '.\two;parts' -SkipPathUpdate
    if ($literal -cne (Join-Path $directory 'two;parts')) { throw "Changed literal path: $literal" }
  } finally { Pop-Location }
  Write-Host 'PASS absolute destination, filesystem provider and semicolon handling'
}

& {
  $directory = Join-Path ([IO.Path]::GetTempPath()) ('lm-resizer-publish-' + [guid]::NewGuid().ToString('N'))
  New-Item -ItemType Directory -Path $directory | Out-Null
  $helper = (Read-Helper (Join-Path $root 'install.ps1') 'Install-LmResizerStagedBinary').ToString()
  $barrier = [Threading.Barrier]::new(4)
  $workers = @()
  $publish = {
    param($helper, $directory, $index, $barrier)
    $ErrorActionPreference = 'Stop'
    . ([scriptblock]::Create($helper))
    $target = Join-Path $directory 'installed.exe'
    for ($i = 0; $i -lt 12; $i++) {
      $source = Join-Path $directory "stage-$index-$i"
      [IO.File]::WriteAllText($source, "$index/$i")
      if (-not $barrier.SignalAndWait(10000)) { throw 'Concurrent publisher timed out' }
      Install-LmResizerStagedBinary $source $target
    }
  }
  try {
    foreach ($index in 1..4) {
      $shell = [PowerShell]::Create()
      $null = $shell.AddScript($publish).AddArgument($helper).AddArgument($directory).AddArgument($index).AddArgument($barrier)
      $workers += @{ Shell = $shell; Result = $shell.BeginInvoke() }
    }
    $failures = foreach ($worker in $workers) {
      try { $null = $worker.Shell.EndInvoke($worker.Result) } catch { $_.Exception.GetBaseException().Message }
    }
    if ($failures) { throw "Concurrent publication failed: $failures" }
    if ([IO.File]::ReadAllText((Join-Path $directory 'installed.exe')) -notmatch '^[1-4]/11$' -or
        [IO.Directory]::GetFiles($directory).Length -ne 1) { throw 'Incomplete concurrent publication' }
  } finally {
    foreach ($worker in $workers) { $worker.Shell.Dispose() }
    $barrier.Dispose()
  }
  Write-Host 'PASS 48 concurrent publications, complete final file and no pending staged files'
}
