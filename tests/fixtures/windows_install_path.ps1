param(
  [Parameter(Mandatory = $true)][string]$InstallerPath,
  [Parameter(Mandatory = $true)][string]$Sandbox,
  [switch]$RunInstaller
)
$ErrorActionPreference = 'Stop'
$Sandbox = [IO.Path]::GetFullPath($Sandbox)

Add-Type -TypeDefinition @"
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

public static class InstallerTestProfile {
    private static readonly IntPtr CurrentUser = new IntPtr(unchecked((int)0x80000001));

    [DllImport("advapi32.dll", CharSet = CharSet.Unicode)]
    private static extern int RegLoadAppKeyW(string file, out SafeRegistryHandle result, int access, int options, int reserved);
    [DllImport("advapi32.dll")]
    private static extern int RegOverridePredefKey(IntPtr key, IntPtr replacement);

    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr CreateDesktopW(string name, IntPtr device, IntPtr mode, uint flags, uint access, IntPtr security);
    [DllImport("user32.dll", SetLastError = true)]
    private static extern bool SetThreadDesktop(IntPtr desktop);
    [DllImport("user32.dll", SetLastError = true)]
    private static extern bool CloseDesktop(IntPtr desktop);
    [DllImport("user32.dll")]
    private static extern IntPtr GetThreadDesktop(uint threadId);
    [DllImport("kernel32.dll")]
    private static extern uint GetCurrentThreadId();

    public static SafeRegistryHandle Load(string filename) {
        SafeRegistryHandle hive;
        int rc = RegLoadAppKeyW(filename, out hive, 0x2001f, 1, 0);
        if (rc != 0) throw new Win32Exception(rc);
        return hive;
    }

    public static void SetCurrentUser(IntPtr replacement) {
        int rc = RegOverridePredefKey(CurrentUser, replacement);
        if (rc != 0) throw new Win32Exception(rc);
    }

    // Keep the installer's environment-change notification on this desktop.
    public static Tuple<IntPtr, IntPtr> EnterDesktop() {
        var original = GetThreadDesktop(GetCurrentThreadId());
        var isolated = CreateDesktopW("LmResizerTest-" + Guid.NewGuid().ToString("N"), IntPtr.Zero, IntPtr.Zero, 0, 0x02000000, IntPtr.Zero);
        if (isolated == IntPtr.Zero) throw new Win32Exception();
        if (!SetThreadDesktop(isolated)) {
            var failure = new Win32Exception();
            CloseDesktop(isolated);
            throw failure;
        }
        return Tuple.Create(original, isolated);
    }

    public static void LeaveDesktop(Tuple<IntPtr, IntPtr> desktop) {
        if (!SetThreadDesktop(desktop.Item1) || !CloseDesktop(desktop.Item2)) {
            throw new Win32Exception();
        }
    }
}
"@

$scriptText = [IO.File]::ReadAllText($InstallerPath)
$pathHelper = [regex]::Match($scriptText, '(?s)# LM_RESIZER_PATH_HELPER_START.*?# LM_RESIZER_PATH_HELPER_END')
if (-not $pathHelper.Success) { throw 'Installer PATH helper was not found' }
. ([scriptblock]::Create($pathHelper.Value))

$pathKind = [Microsoft.Win32.RegistryValueKind]::ExpandString
$rawPath = ';%LM_RESIZER_QA_PROFILE%\existing tools'
$env:LM_RESIZER_QA_PROFILE = $Sandbox
$resolvedPath = ';' + (Join-Path $Sandbox 'existing tools')
$directory = Join-Path $Sandbox 'installed programs'

$hive = [Microsoft.Win32.RegistryKey]::FromHandle([InstallerTestProfile]::Load((Join-Path $Sandbox 'user.hiv')))
try {
  $profile = $hive.CreateSubKey('Profile')
  try {
    $environment = $profile.CreateSubKey('Environment')
    try {
      $environment.SetValue('Path', $rawPath, $pathKind)
      $desktop = [InstallerTestProfile]::EnterDesktop()
      try {
        [InstallerTestProfile]::SetCurrentUser($profile.Handle.DangerousGetHandle())
        try {
          if ([Environment]::GetEnvironmentVariable('Path', 'User') -cne $resolvedPath) {
            throw 'Test profile isolation could not be verified'
          }
          if ($RunInstaller) {
            $env:LM_RESIZER_INSTALL_DIR = $directory
            $env:LM_RESIZER_SKIP_PATH_UPDATE = '0'
            & $InstallerPath
            & $InstallerPath
            if (-not [IO.File]::Exists((Join-Path $directory 'lm-resizer.exe'))) {
              throw 'Isolated installer did not publish its executable'
            }
          } else {
            Add-LmResizerInstallPath -Directory $directory
            Add-LmResizerInstallPath -Directory $directory
          }
          if (@($env:PATH -split ';' | Where-Object { $_ -eq $directory }).Count -ne 1) {
            throw 'Expected the install directory once in the process PATH'
          }
          $actual = $environment.GetValue('Path', $null, 'DoNotExpandEnvironmentNames')
          $actualKind = $environment.GetValueKind('Path')
          if ($actual -cne "$rawPath;$directory" -or $actualKind -ne $pathKind) {
            throw "Expected an ExpandString PATH preserving the existing variable. Got $actualKind '$actual'."
          }
          Write-Output 'PASS Windows installer preserves expandable user PATH on reinstall'
          # Preserve the user's spelling when an equivalent entry already exists.
          $spelledPath = "$rawPath;$directory\"
          $environment.SetValue('Path', $spelledPath, $pathKind)
          $env:PATH = $directory.Replace('\', '/') + '/;' + $env:SystemRoot
          $sessionBefore = $env:PATH
          Add-LmResizerInstallPath -Directory $directory
          if ($environment.GetValue('Path', $null, 'DoNotExpandEnvironmentNames') -cne $spelledPath -or
              $env:PATH -cne $sessionBefore) {
            throw 'Reinstallation duplicated an existing directory with a trailing separator'
          }
          Write-Output 'PASS equivalent directory spellings keep both PATH values intact'

          if ($RunInstaller) {
            # Exercise the documented manual removal in the private profile.
            $binary = Join-Path $directory 'lm-resizer.exe'
            Move-Item -LiteralPath $binary -Destination (Join-Path $Sandbox 'retired-lm-resizer.exe')
            $current = $environment.GetValue('Path', $null, 'DoNotExpandEnvironmentNames')
            $remaining = @($current -split ';' | Where-Object { $_ -ne "$directory\" })
            $environment.SetValue('Path', ($remaining -join ';'), $environment.GetValueKind('Path'))
            if ([IO.File]::Exists($binary) -or $environment.GetValueKind('Path') -ne $pathKind -or
                $environment.GetValue('Path', $null, 'DoNotExpandEnvironmentNames') -cne $rawPath) {
              throw 'Manual removal did not restore the private installation profile'
            }
            Write-Output 'PASS manual removal preserves the original user PATH and its registry type'
          }
        } finally {
          [InstallerTestProfile]::SetCurrentUser([IntPtr]::Zero)
        }
      } finally {
        [InstallerTestProfile]::LeaveDesktop($desktop)
      }
    } finally { $environment.Dispose() }
  } finally { $profile.Dispose() }
} finally { $hive.Dispose() }

# A fresh profile and a minimal process environment have no PATH entries yet.
$previousPath = $env:PATH
try {
  $env:PATH = ''
  $written = @{}
  Add-LmResizerInstallPath -Directory $directory -GetUserPath { @{ Raw = $null; Expanded = $null } } -SetUserPath { param($value) $written.Path = $value }
  if ($written.Path -cne $directory -or $env:PATH -cne $directory) {
    throw 'Empty PATH must contain just the install directory after installation'
  }
  Write-Output 'PASS first PATH entry in an empty profile and process'
} finally { $env:PATH = $previousPath }
