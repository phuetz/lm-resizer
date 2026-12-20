param([string]$RipgrepDirectory)

# cargo test exercises the real rg command; check its availability before changing the environment.
if ($RipgrepDirectory) {
  if (-not (Test-Path -LiteralPath (Join-Path $RipgrepDirectory 'rg.exe') -PathType Leaf)) {
    throw 'RipgrepDirectory doit contenir rg.exe ; aucun téléchargement automatique.'
  }
  $env:PATH = "$RipgrepDirectory;$env:PATH"
}
$ripgrep = Get-Command rg.exe -CommandType Application -ErrorAction SilentlyContinue
if (-not $ripgrep) {
  throw 'ripgrep (rg.exe) requis : ajouter son dossier au PATH ou utiliser -RipgrepDirectory avec env.ps1.'
}
& $ripgrep.Source --version | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'rg.exe --version a échoué ; vérifier ripgrep avant cargo test.' }

$qaRoot = $PSScriptRoot
if (-not $env:RUSTUP_HOME) { $env:RUSTUP_HOME = Join-Path $env:USERPROFILE '.rustup' }
if (-not $env:CARGO_HOME) { $env:CARGO_HOME = Join-Path $qaRoot 'cargo' }
$env:CARGO_TARGET_DIR = Split-Path -Parent $qaRoot
$env:HOME = Join-Path $qaRoot 'home'
$env:USERPROFILE = $env:HOME
$env:APPDATA = Join-Path $env:HOME 'AppData/Roaming'
$env:LOCALAPPDATA = Join-Path $env:HOME 'AppData/Local'
$env:TEMP = Join-Path $qaRoot 'tmp'
$env:TMP = $env:TEMP
$env:CARGO_NET_OFFLINE = 'true'
$env:RUSTUP_AUTO_INSTALL = '0'
$env:RUSTC_WRAPPER = ''
$env:LM_RESIZER_STATE_DIR = Join-Path $qaRoot 'state'
$env:PYTHONDONTWRITEBYTECODE = '1'
New-Item -ItemType Directory -Force -Path $env:TEMP,$env:CARGO_HOME,$env:LM_RESIZER_STATE_DIR | Out-Null
$vswhere = 'C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe'
if (Test-Path -LiteralPath $vswhere) {
  $vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
  if ($vs) {
    cmd /d /c "`"$vs\VC\Auxiliary\Build\vcvars64.bat`" >nul && set" | ForEach-Object {
      if ($_ -match '^([^=]+)=(.*)$') { [Environment]::SetEnvironmentVariable($matches[1], $matches[2], 'Process') }
    }
  }
}
$env:PATH = "$(Join-Path $qaRoot 'bin');$env:PATH"
