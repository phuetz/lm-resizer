
$ErrorActionPreference='Stop'
$env:Path=([Environment]::GetEnvironmentVariable('Path','Machine')+';'+[Environment]::GetEnvironmentVariable('Path','User'))
$env:RUSTUP_HOME='D:\dev\rustup'
$env:CARGO_HOME=Join-Path $PWD '.flotte\cargo'
$env:RUSTC_WRAPPER=''
New-Item -ItemType Directory -Force $env:CARGO_HOME | Out-Null
robocopy D:\dev\cargo\registry "$env:CARGO_HOME\registry" /E /NFL /NDL /NJH /NJS /NP
if($LASTEXITCODE -ge 8){exit $LASTEXITCODE}
$vswhere='C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe'
if(Test-Path $vswhere){
 $vs=& $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
 if($vs){cmd /c "`"$vs\VC\Auxiliary\Build\vcvars64.bat`" >nul && set" | ForEach-Object {if($_ -match '^([^=]+)=(.*)$'){[Environment]::SetEnvironmentVariable($matches[1],$matches[2],'Process')}}}
}
$env:Path='D:\dev\cargo\bin;'+$env:Path
$env:RUSTUP_AUTO_INSTALL='0'
$sdk='C:\Program Files (x86)\Windows Kits\10'
$ver='10.0.26100.0'
$env:LIB="$sdk\Lib\$ver\um\x64;$sdk\Lib\$ver\ucrt\x64;"+$env:LIB
$env:INCLUDE="$sdk\Include\$ver\ucrt;$sdk\Include\$ver\shared;$sdk\Include\$ver\um;$sdk\Include\$ver\winrt;"+$env:INCLUDE
$env:Path="$sdk\bin\$ver\x64;"+$env:Path
Write-Output 'STAGE toolchain'
cargo --version; if($LASTEXITCODE){exit $LASTEXITCODE}
Write-Output 'STAGE build'
cargo build --release --locked --offline; if($LASTEXITCODE){exit $LASTEXITCODE}
$root = (Resolve-Path (Join-Path $PSScriptRoot "../..")).Path
. (Join-Path $root "scripts/cargo-target-dir.ps1")
$targetDir = Get-CargoTargetDirectory $root
$binary = Join-Path $targetDir "release/lm-resizer.exe"
Write-Output 'STAGE artifact'
& $binary --version
if($LASTEXITCODE){exit $LASTEXITCODE}
Get-FileHash $binary -Algorithm SHA256 | Format-List
Get-AuthenticodeSignature $binary | Select-Object Status,StatusMessage | Format-List
exit 0
