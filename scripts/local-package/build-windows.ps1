$ErrorActionPreference = 'Stop'
# Use the caller's toolchain and offline cache. vcvars selects the installed SDK.
$env:RUSTUP_AUTO_INSTALL = '0'
$root = (Resolve-Path (Join-Path $PSScriptRoot "../..")).Path
Set-Location $root
$vswhere='C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe'
if(Test-Path $vswhere){
 $vs=& $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
 if($vs){cmd /c "`"$vs\VC\Auxiliary\Build\vcvars64.bat`" >nul && set" | ForEach-Object {if($_ -match '^([^=]+)=(.*)$'){[Environment]::SetEnvironmentVariable($matches[1],$matches[2],'Process')}}}
}
Write-Output 'STAGE toolchain'
cargo --version; if($LASTEXITCODE){exit $LASTEXITCODE}
Write-Output 'STAGE build'
cargo build --release --locked --offline; if($LASTEXITCODE){exit $LASTEXITCODE}
. (Join-Path $root "scripts/cargo-target-dir.ps1")
$targetDir = Get-CargoTargetDirectory $root
$binary = Join-Path $targetDir "release/lm-resizer.exe"
Write-Output 'STAGE artifact'
& $binary --version
if($LASTEXITCODE){exit $LASTEXITCODE}
Get-FileHash $binary -Algorithm SHA256 | Format-List
Get-AuthenticodeSignature $binary | Select-Object Status,StatusMessage | Format-List
exit 0
