& {
$ErrorActionPreference = "Stop"

function Invoke-LmResizerVersion {
  param([Parameter(Mandatory = $true)][string]$FilePath)
  $process = New-Object System.Diagnostics.Process
  $process.StartInfo.FileName = $FilePath
  $process.StartInfo.Arguments = '--version'
  $process.StartInfo.UseShellExecute = $false
  $process.StartInfo.RedirectStandardOutput = $true
  try {
    if (-not $process.Start()) { throw "Could not start $FilePath" }
    # Drain stdout before waiting to avoid a full pipe deadlock. Stderr is
    # inherited. EOF alone does not prove that the process has exited.
    $output = $process.StandardOutput.ReadToEnd()
    $process.WaitForExit()
    if ($process.ExitCode -ne 0) {
      throw "Version command failed ($($process.ExitCode)): $FilePath"
    }
    return $output.Trim()
  } finally {
    $process.Dispose()
  }
}

function Resolve-LmResizerInstallDirectory {
  param([Parameter(Mandatory = $true)][string]$Directory, [switch]$SkipPathUpdate)
  $provider = $null
  $drive = $null
  $Directory = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Directory, [ref]$provider, [ref]$drive)
  if ($provider.Name -ne 'FileSystem') { throw 'The installation directory must be a filesystem path.' }
  if (-not $SkipPathUpdate -and $Directory.Contains(';')) {
    throw 'The installation directory contains a semicolon. Choose another directory or set LM_RESIZER_SKIP_PATH_UPDATE=1 to leave PATH unchanged.'
  }
  return $Directory
}

function Install-LmResizerStagedBinary {
  param([string]$Source, [string]$Destination)
  # ReplaceFile can fail after renaming the old file if two installers race.
  # Serialize publication for this user, including sessions and path aliases.
  $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
  try { $sid = $identity.User.Value } finally { $identity.Dispose() }
  $mutex = [Threading.Mutex]::new($false, "Global\lm-resizer-publish-$sid")
  $owned = $false
  try {
    try { $owned = $mutex.WaitOne(10000) }
    catch [Threading.AbandonedMutexException] { $owned = $true }
    if (-not $owned) { throw "Timed out waiting to install '$Destination'." }
    for ($attempt = 1; $attempt -le 10; $attempt++) {
      $replacing = [IO.File]::Exists($Destination)
      try {
        if ($replacing) {
          [IO.File]::Replace($Source, $Destination, [NullString]::Value)
        } else {
          [IO.File]::Move($Source, $Destination)
        }
        return
      } catch {
        $cause = $_.Exception.GetBaseException()
        $code = $cause.HResult -band 0xffff
        $locked = $code -in 32, 33
        # Another installer may have published the destination after the check.
        $changed = $code -in 2, 80, 183 -and $replacing -ne [IO.File]::Exists($Destination)
        if ($cause -isnot [IO.IOException] -or (-not $locked -and -not $changed)) { throw }
        if ($attempt -eq 10) {
          throw [IO.IOException]::new("Could not install '$Destination' after $attempt attempts ($($cause.Message)).", $cause)
        }
        Start-Sleep -Milliseconds (100 * $attempt)
      }
    }
  } finally {
    if ($owned) { $mutex.ReleaseMutex() }
    $mutex.Dispose()
  }
}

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

# LM_RESIZER_PATH_HELPER_START
function Add-LmResizerInstallPath {
  param(
    [Parameter(Mandatory = $true)][string]$Directory,
    [scriptblock]$GetUserPath = {
      $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Environment")
      if (-not $key) { return @{ Raw = $null; Expanded = $null } }
      try {
        @{
          Raw = $key.GetValue("Path", $null, "DoNotExpandEnvironmentNames")
          Expanded = $key.GetValue("Path")
        }
      } finally {
        $key.Dispose()
      }
    },
    [scriptblock]$SetUserPath = {
      param($value)
      $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("Environment")
      try {
        if ($null -eq $key.GetValue("Path") -or $key.GetValueKind("Path") -ne "ExpandString") {
          [Environment]::SetEnvironmentVariable("Path", $value, "User")
          return
        }

        # Environment.SetEnvironmentVariable stores REG_SZ. Retain the
        # expandable value and send the usual Windows change notification.
        if (-not ('LmResizer.UserEnvironment' -as [type])) {
          Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
namespace LmResizer {
    public static class UserEnvironment {
        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        private static extern IntPtr SendMessageTimeout(IntPtr window, uint message, UIntPtr wParam,
            string lParam, uint flags, uint timeout, out UIntPtr result);

        public static void Notify() {
            UIntPtr result;
            SendMessageTimeout(new IntPtr(0xffff), 0x001a, UIntPtr.Zero, "Environment", 0x0002, 1000, out result);
        }
    }
}
'@
        }
        $key.SetValue("Path", $value, [Microsoft.Win32.RegistryValueKind]::ExpandString)
        [LmResizer.UserEnvironment]::Notify()
      } finally {
        $key.Dispose()
      }
    }
  )

  # The process PATH can already contain the install directory even when the
  # persistent user PATH does not. Check and update the two scopes separately.
  function Test-InstallPathEntry([string]$PathValue) {
    $expected = $Directory.Replace('/', '\').TrimEnd('\')
    foreach ($entry in ($PathValue -split ';')) {
      # A drive-relative entry (C:) is distinct from the drive root (C:\).
      if (-not $entry -or $entry -match '^[A-Za-z]:$') { continue }
      $candidate = $entry.Replace('/', '\').TrimEnd('\')
      if ([string]::Equals($candidate, $expected, [StringComparison]::OrdinalIgnoreCase)) { return $true }
    }
    return $false
  }

  $userPath = & $GetUserPath
  if (-not (Test-InstallPathEntry $userPath.Expanded)) {
    $newUserPath = if ($userPath.Raw) { "$($userPath.Raw);$Directory" } else { $Directory }
    & $SetUserPath $newUserPath
  }

  if (-not (Test-InstallPathEntry $env:PATH)) {
    $env:PATH = if ($env:PATH) { "$Directory;$env:PATH" } else { $Directory }
  }
}
# LM_RESIZER_PATH_HELPER_END

$version = if ($env:LM_RESIZER_VERSION) { $env:LM_RESIZER_VERSION } else { "0.2.11" }
if ($version -notmatch '^[0-9A-Za-z.+-]+$') { throw "Invalid version: $version" }
if ([Runtime.InteropServices.RuntimeInformation]::OSArchitecture -ne [Runtime.InteropServices.Architecture]::X64) {
  throw "Only Windows x86_64 is supported"
}

# Public key of the release signatures (RSA-3072, PKCS#1 v1.5 over SHA-256), base64 DER
# SubjectPublicKeyInfo: same key as install.sh, set by scripts/set-release-key.sh. The maintainer
# holds the private key outside GitHub (docs/RELEASE.md). The .sha256 file comes from the same
# release as the archive: it detects a damaged download, not a replaced one. Only this signature
# ties the archive to the maintainer.
$releaseSpkiDer = 'MIIBojANBgkqhkiG9w0BAQEFAAOCAY8AMIIBigKCAYEAtGYcx8+Ay/fKpKY9lf1WKboXWeOMZECLaGeUYzriUiKT71ZZ8xv/iTtaVlr8tMvwqQLtYMQu8PdRiu8NbqcemprbDYERu7T73Fd+3fh3JSICen9+9gN0f77OWO3BD+fHcEDqDw+/amVCIr4xzyPB3caWiwlDuUmxsAyhhVRMC2eUvx17TLjk9I4w0/YVC1rc8pNq6bPZMxPGH1hruPJ12E7hK5Vx1FVVBIuY19Jnp/6UDyFs2mFUZlmpJUlT1GeBfUlThRLVZwutCqnE14VDNQpkvsolFhuXXqnNVfFia8a6OSWgtgaSHAp9ya2MWV4jWaqjdwPqNt6M4+qewdcH+A13i+SM4Za3Zh1o4RrKErylyCRcsY7vNhP1FmWYp+UWr5xkVRLr/1UnY8B60R96/jS0DXzzH5HyW+K1tPoCi/3+EYyyJLZ6td5QV4vy0rKgTE4dgONig+7sUR6ycVVlLWuL6EXonq2i3Ua3TtcHd/tj6Vyzrdpg3vRCEN4T0dW3AgMBAAE='
if (-not $releaseSpkiDer) {
  throw "RELEASE_KEY_NOT_CONFIGURED: this copy of install.ps1 carries no release signing key: it cannot verify any archive. Use the install.ps1 of a published release tag, or build from source (see the README)."
}

# LM_RESIZER_SIGNATURE_HELPER_START
function Test-LmResizerReleaseSignature {
  param(
    [Parameter(Mandatory = $true)][string]$Key,
    [Parameter(Mandatory = $true)][byte[]]$Data,
    [Parameter(Mandatory = $true)][byte[]]$Signature
  )
  # Windows PowerShell 5.1 (.NET Framework) has no ImportSubjectPublicKeyInfo: the modulus and
  # exponent are read from the DER SubjectPublicKeyInfo here.
  $der = [Convert]::FromBase64String($Key)
  function Read-Der([int]$Offset, [int]$Tag) {
    if ($Offset + 1 -ge $der.Length -or $der[$Offset] -ne $Tag) { throw "Invalid release signing key" }
    $length = [int]$der[$Offset + 1]
    $start = $Offset + 2
    if ($length -ge 0x80) {
      $count = $length - 0x80
      if ($count -lt 1 -or $count -gt 3) { throw "Invalid release signing key" }
      $length = 0
      for ($i = 0; $i -lt $count; $i++) { $length = $length * 256 + $der[$start + $i] }
      $start += $count
    }
    if ($length -lt 1 -or $start + $length -gt $der.Length) { throw "Invalid release signing key" }
    return @($start, $length)
  }
  $spki = Read-Der 0 0x30
  $algorithm = Read-Der $spki[0] 0x30
  $rsaOid = @(0x06, 0x09, 0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x01, 0x01)
  for ($i = 0; $i -lt $rsaOid.Length; $i++) {
    if ($der[$algorithm[0] + $i] -ne $rsaOid[$i]) { throw "The release signing key is not an RSA key" }
  }
  $bits = Read-Der ($algorithm[0] + $algorithm[1]) 0x03
  $rsaKey = Read-Der ($bits[0] + 1) 0x30
  $modulus = Read-Der $rsaKey[0] 0x02
  $exponent = Read-Der ($modulus[0] + $modulus[1]) 0x02
  # A DER integer whose top bit is set starts with a zero byte.
  $start = $modulus[0]
  $length = $modulus[1]
  while ($length -gt 1 -and $der[$start] -eq 0) { $start++; $length-- }
  $parameters = New-Object Security.Cryptography.RSAParameters
  $parameters.Modulus = [byte[]]$der[$start..($start + $length - 1)]
  $parameters.Exponent = [byte[]]$der[$exponent[0]..($exponent[0] + $exponent[1] - 1)]
  $rsa = [Security.Cryptography.RSA]::Create()
  try {
    $rsa.ImportParameters($parameters)
    return $rsa.VerifyData($Data, $Signature, [Security.Cryptography.HashAlgorithmName]::SHA256, [Security.Cryptography.RSASignaturePadding]::Pkcs1)
  } finally {
    $rsa.Dispose()
  }
}
# LM_RESIZER_SIGNATURE_HELPER_END

$archive = "lm-resizer-$version-windows-x86_64.zip"
$base = if ($env:LM_RESIZER_RELEASE_BASE_URL) {
  $env:LM_RESIZER_RELEASE_BASE_URL.TrimEnd('/')
} else {
  "https://github.com/phuetz/lm-resizer/releases/download/v$version"
}
$destDir = if ($env:LM_RESIZER_INSTALL_DIR) { $env:LM_RESIZER_INSTALL_DIR } else { Join-Path $HOME ".local\bin" }
$destDir = Resolve-LmResizerInstallDirectory $destDir -SkipPathUpdate:($env:LM_RESIZER_SKIP_PATH_UPDATE -eq '1')
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("lm-resizer-install-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
  $zip = Join-Path $tmp $archive
  $checksumFile = "$zip.sha256"
  function Get-ReleaseAsset {
    param([string]$Name, [string]$Destination)
    if (Test-Path -LiteralPath $base -PathType Container) {
      Copy-Item -LiteralPath (Join-Path $base $Name) -Destination $Destination
    } else {
      try {
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
        Invoke-WebRequest -UseBasicParsing -Uri "$base/$Name" -OutFile $Destination
      } catch {
        $node = Get-Command node -ErrorAction SilentlyContinue
        if (-not $node) { throw "HTTPS download failed. Use Node.js or download the archive, its .sha256 and its .sig on another machine, then set LM_RESIZER_RELEASE_BASE_URL to their local folder. $($_.Exception.Message)" }
        Write-Warning "PowerShell HTTPS failed; retrying with Node.js certificate validation enabled."
        $download = @'
const https = require('https'), fs = require('fs');
const [url, dest] = process.argv.slice(1);
function get(url, remaining) {
  if (!url.startsWith('https://')) throw new Error('Only HTTPS downloads are accepted');
  https.get(url, {rejectUnauthorized: true}, res => {
    if (res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
      res.resume();
      if (!remaining) throw new Error('Too many redirects');
      return get(new URL(res.headers.location, url).href, remaining - 1);
    }
    if (res.statusCode !== 200) throw new Error('HTTP ' + res.statusCode);
    const file = fs.createWriteStream(dest);
    res.on('error', err => { throw err; });
    file.on('error', err => { throw err; });
    res.pipe(file);
  }).on('error', err => { throw err; });
}
get(url, 5);
'@
        & $node.Source -e $download "$base/$Name" $Destination
        if ($LASTEXITCODE -ne 0) { throw "Node.js HTTPS download failed ($LASTEXITCODE)" }
      }
    }
  }
  Get-ReleaseAsset $archive $zip
  Get-ReleaseAsset "$archive.sha256" $checksumFile
  $checksumLine = (Get-Content -LiteralPath $checksumFile -Raw).Trim()
  if ($checksumLine -notmatch '^([0-9a-fA-F]{64})\s\s(.+)$' -or $Matches[2] -ne $archive) {
    throw "Invalid checksum file for $archive"
  }
  $expected = $Matches[1]
  # Pure .NET: independent of a PSModulePath inherited from PowerShell 7.
  $sha = [Security.Cryptography.SHA256]::Create()
  $inputFile = [IO.File]::OpenRead($zip)
  try {
    $actual = [BitConverter]::ToString($sha.ComputeHash($inputFile)).Replace('-', '')
  } finally {
    $inputFile.Dispose()
    $sha.Dispose()
  }
  if ($actual -ne $expected) { throw "SHA-256 mismatch for $archive" }
  # Before extracting or running anything from the archive.
  $signatureFile = "$zip.sig"
  Get-ReleaseAsset "$archive.sig" $signatureFile
  try {
    $signed = Test-LmResizerReleaseSignature -Key $releaseSpkiDer -Data ([IO.File]::ReadAllBytes($zip)) -Signature ([IO.File]::ReadAllBytes($signatureFile))
  } catch {
    throw "Signature verification failed for ${archive}: $($_.Exception.Message)"
  }
  if (-not $signed) { throw "Signature verification failed for ${archive}: it was not signed by the lm-resizer release key" }

  $unpack = Join-Path $tmp "unpacked"
  # Windows PowerShell 5.1: Assembly.Load with a partial name cannot resolve
  # this assembly; Add-Type -AssemblyName goes through the GAC and works.
  Add-Type -AssemblyName System.IO.Compression.FileSystem
  [IO.Compression.ZipFile]::ExtractToDirectory($zip, $unpack)
  $source = Join-Path $unpack "lm-resizer.exe"
  if (-not (Test-Path -LiteralPath $source -PathType Leaf)) { throw "Archive is missing lm-resizer.exe" }
  $reported = Invoke-LmResizerVersion -FilePath $source
  if ($reported -ne "lm-resizer $version") { throw "Archive has unexpected binary version: $reported" }
  New-Item -ItemType Directory -Force -Path $destDir | Out-Null
  $staged = Join-Path $destDir (".lm-resizer." + [guid]::NewGuid().ToString("N") + ".exe")
  try {
    Copy-Item -LiteralPath $source -Destination $staged
    Install-LmResizerStagedBinary -Source $staged -Destination (Join-Path $destDir "lm-resizer.exe")
  } finally {
    Remove-LmResizerTemporaryPath -LiteralPath $staged
  }
  Invoke-LmResizerVersion -FilePath (Join-Path $destDir "lm-resizer.exe")
  Write-Host "Installed $(Join-Path $destDir 'lm-resizer.exe')"

  if ($env:LM_RESIZER_SKIP_PATH_UPDATE -ne "1") {
    Add-LmResizerInstallPath -Directory $destDir
  }
} finally {
  Remove-LmResizerTemporaryPath -LiteralPath $tmp
}
}
