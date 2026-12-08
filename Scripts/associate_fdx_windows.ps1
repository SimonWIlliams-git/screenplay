# Registers screenplay file associations for the current Windows user (NO Admin required!)
# Supports install and clean uninstall across all Screenplay-compatible extensions,
# backs up prior default ProgIDs before updating, refreshes Explorer via SHChangeNotify,
# and optionally creates a Desktop shortcut.

[CmdletBinding()]
param(
    [string]$ExePath,
    [switch]$Uninstall,
    [switch]$NoShortcut,
    [switch]$Force
)

$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
$ProgId = "Screenplay.Document"
$Extensions = @(".fdx", ".fountain", ".fdr", ".fdt", ".fadein", ".osf", ".highland")
$Desktop = [Environment]::GetFolderPath("Desktop")
$ShortcutPath = Join-Path $Desktop "Screenplay.lnk"

function Invoke-ShellChangeNotify {
    if (-not ("ScreenplayShellNative" -as [type])) {
        Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;

public static class ScreenplayShellNative {
    [DllImport("shell32.dll", CharSet = CharSet.Auto, SetLastError = false)]
    public static extern void SHChangeNotify(int wEventId, uint uFlags, IntPtr dwItem1, IntPtr dwItem2);
}
"@
    }
    # SHCNE_ASSOCCHANGED (0x08000000), SHCNF_IDLIST (0x0000)
    [ScreenplayShellNative]::SHChangeNotify(0x08000000, 0x0000, [IntPtr]::Zero, [IntPtr]::Zero)
}

function Resolve-ScreenplayExe {
    param([string]$RequestedPath)

    if (-not [string]::IsNullOrWhiteSpace($RequestedPath)) {
        if (Test-Path -LiteralPath $RequestedPath -PathType Leaf) {
            $resolved = Resolve-Path -LiteralPath $RequestedPath
            if ($resolved.Provider.Name -eq "FileSystem" -and [System.IO.Path]::GetExtension($resolved.Path) -ieq ".exe") {
                return $resolved.Path
            }
        }
        Write-Error "Executable file (.exe) not found at '$RequestedPath'."
        exit 1
    }

    $candidates = @(
        (Join-Path $Root "target\release\screenplay.exe")
    )
    if ($env:LOCALAPPDATA) {
        $candidates += (Join-Path $env:LOCALAPPDATA "Screenplay\screenplay.exe")
    }
    if ($env:ProgramFiles) {
        $candidates += (Join-Path $env:ProgramFiles "Screenplay\screenplay.exe")
    }

    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            return (Resolve-Path -LiteralPath $candidate).Path
        }
    }

    Write-Error ("Screenplay executable not found. Checked:`n - " + ($candidates -join "`n - ") + "`nPass -ExePath <path> or build/install Screenplay first.")
    exit 1
}

if ($Uninstall) {
    foreach ($ext in $Extensions) {
        $extKey = "HKCU:\Software\Classes\$ext"
        $openWithKey = "$extKey\OpenWithProgids"

        if (Test-Path -LiteralPath $openWithKey) {
            Remove-ItemProperty -LiteralPath $openWithKey -Name $ProgId -ErrorAction SilentlyContinue
        }

        if (Test-Path -LiteralPath $extKey) {
            $props = Get-ItemProperty -LiteralPath $extKey -ErrorAction SilentlyContinue
            $currentDefault = if ($null -ne $props) { $props.'(default)' } else { $null }
            $previousProgId = if ($null -ne $props) { $props.ScreenplayPreviousProgId } else { $null }

            if ($currentDefault -eq $ProgId) {
                if (-not [string]::IsNullOrWhiteSpace($previousProgId)) {
                    Set-ItemProperty -LiteralPath $extKey -Name "(Default)" -Value $previousProgId
                } else {
                    Remove-ItemProperty -LiteralPath $extKey -Name "(Default)" -ErrorAction SilentlyContinue
                }
            }
            if ($null -ne $previousProgId) {
                Remove-ItemProperty -LiteralPath $extKey -Name "ScreenplayPreviousProgId" -ErrorAction SilentlyContinue
            }
        }
    }

    $progIdKey = "HKCU:\Software\Classes\$ProgId"
    if (Test-Path -LiteralPath $progIdKey) {
        Remove-Item -LiteralPath $progIdKey -Recurse -Force
    }

    if (Test-Path -LiteralPath $ShortcutPath) {
        Remove-Item -LiteralPath $ShortcutPath -Force
    }

    Invoke-ShellChangeNotify
    Write-Host "Removed Screenplay file associations ($($Extensions -join ', ')) and refreshed Windows Explorer."
    exit 0
}

function Ensure-RegistryKey {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) {
        New-Item -Path $Path -Force | Out-Null
    }
}

$ResolvedExe = Resolve-ScreenplayExe -RequestedPath $ExePath

# Register ProgID under HKCU\Software\Classes (user-level, zero UAC prompt)
Ensure-RegistryKey "HKCU:\Software\Classes\$ProgId"
Set-ItemProperty -LiteralPath "HKCU:\Software\Classes\$ProgId" -Name "(Default)" -Value "Screenplay Document"

Ensure-RegistryKey "HKCU:\Software\Classes\$ProgId\DefaultIcon"
Set-ItemProperty -LiteralPath "HKCU:\Software\Classes\$ProgId\DefaultIcon" -Name "(Default)" -Value "`"$ResolvedExe`",0"

Ensure-RegistryKey "HKCU:\Software\Classes\$ProgId\shell\open\command"
Set-ItemProperty -LiteralPath "HKCU:\Software\Classes\$ProgId\shell\open\command" -Name "(Default)" -Value "`"$ResolvedExe`" `"%1`""

$setDefaults = @()
$skippedDefaults = @()

foreach ($ext in $Extensions) {
    $extKey = "HKCU:\Software\Classes\$ext"
    $hklmKey = "HKLM:\Software\Classes\$ext"

    $hkcuProps = if (Test-Path -LiteralPath $extKey) { Get-ItemProperty -LiteralPath $extKey -ErrorAction SilentlyContinue } else { $null }
    $hkcuDefault = if ($null -ne $hkcuProps) { $hkcuProps.'(default)' } else { $null }
    $hklmProps = if (Test-Path -LiteralPath $hklmKey) { Get-ItemProperty -LiteralPath $hklmKey -ErrorAction SilentlyContinue } else { $null }
    $hklmDefault = if ($null -ne $hklmProps) { $hklmProps.'(default)' } else { $null }
    $effectiveDefault = if (-not [string]::IsNullOrWhiteSpace($hkcuDefault)) { $hkcuDefault } else { $hklmDefault }

    Ensure-RegistryKey $extKey
    Ensure-RegistryKey "$extKey\OpenWithProgids"
    Set-ItemProperty -LiteralPath "$extKey\OpenWithProgids" -Name $ProgId -Value ""

    if ([string]::IsNullOrWhiteSpace($effectiveDefault) -or $effectiveDefault -eq $ProgId) {
        Set-ItemProperty -LiteralPath $extKey -Name "(Default)" -Value $ProgId
        $setDefaults += $ext
    } else {
        $shouldOverwrite = $Force
        if (-not $Force) {
            $reply = Read-Host "Extension '$ext' currently defaults to '$effectiveDefault'. Set Screenplay as default handler? [y/N]"
            $shouldOverwrite = $reply -match '^(y|yes)$'
        }
        if ($shouldOverwrite) {
            if (-not [string]::IsNullOrWhiteSpace($hkcuDefault)) {
                Set-ItemProperty -LiteralPath $extKey -Name "ScreenplayPreviousProgId" -Value $hkcuDefault
            }
            Set-ItemProperty -LiteralPath $extKey -Name "(Default)" -Value $ProgId
            $setDefaults += $ext
        } else {
            $skippedDefaults += $ext
        }
    }
}

if (-not $NoShortcut) {
    $Wsh = New-Object -ComObject WScript.Shell
    $Sc = $Wsh.CreateShortcut($ShortcutPath)
    $Sc.TargetPath = $ResolvedExe
    $Sc.WorkingDirectory = Split-Path -Parent $ResolvedExe
    $Sc.IconLocation = "$ResolvedExe,0"
    $Sc.Description = "Screenplay — Cinema-Standard Screenwriting"
    $Sc.Save()
    Write-Host "Created Desktop shortcut: $ShortcutPath"
}

Invoke-ShellChangeNotify

Write-Host "Registered OpenWithProgids for: $($Extensions -join ', ') -> $ResolvedExe"
if ($setDefaults.Count -gt 0) {
    Write-Host "Set default HKCU handler for: $($setDefaults -join ', ')"
}
if ($skippedDefaults.Count -gt 0) {
    Write-Host "Preserved existing default handler for: $($skippedDefaults -join ', ') (Screenplay added to 'Open with')"
}
Write-Host ""
Write-Host "Note (Windows 10/11 UserChoice): If Explorer previously locked another app for an extension via UserChoice,"
Write-Host "right-click a file -> 'Open with' -> 'Choose another app' -> select Screenplay -> 'Always' (or set it in Windows Settings -> Default apps)."
