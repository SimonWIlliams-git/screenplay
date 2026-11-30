# Registers `.fdx` and `.fountain` file associations for the current Windows user (NO Admin required!)
# and creates a Desktop shortcut pointing to target\release\screenplay.exe.
$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
$ExePath = Join-Path $Root "target\release\screenplay.exe"

if (-not (Test-Path $ExePath)) {
    Write-Error "Executable not found at $ExePath. Build release first."
    exit 1
}

$ProgId = "Screenplay.Document"

# Register ProgID under HKCU\Software\Classes (user-level, zero UAC prompt)
New-Item -Path "HKCU:\Software\Classes\$ProgId" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\$ProgId" -Name "(Default)" -Value "Screenplay Document"

New-Item -Path "HKCU:\Software\Classes\$ProgId\DefaultIcon" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\$ProgId\DefaultIcon" -Name "(Default)" -Value "`"$ExePath`",0"

New-Item -Path "HKCU:\Software\Classes\$ProgId\shell\open\command" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\$ProgId\shell\open\command" -Name "(Default)" -Value "`"$ExePath`" `"%1`""

foreach ($ext in @(".fdx", ".fountain")) {
    New-Item -Path "HKCU:\Software\Classes\$ext" -Force | Out-Null
    Set-ItemProperty -Path "HKCU:\Software\Classes\$ext" -Name "(Default)" -Value $ProgId
    New-Item -Path "HKCU:\Software\Classes\$ext\OpenWithProgids" -Force | Out-Null
    Set-ItemProperty -Path "HKCU:\Software\Classes\$ext\OpenWithProgids" -Name $ProgId -Value ""
}

# Create Desktop shortcut
$Desktop = [Environment]::GetFolderPath("Desktop")
$ShortcutPath = Join-Path $Desktop "Screenplay.lnk"
$Wsh = New-Object -ComObject WScript.Shell
$Sc = $Wsh.CreateShortcut($ShortcutPath)
$Sc.TargetPath = $ExePath
$Sc.WorkingDirectory = $Root
$Sc.IconLocation = "$ExePath,0"
$Sc.Description = "Screenplay — Cinema-Standard Screenwriting"
$Sc.Save()

Write-Host "Registered .fdx and .fountain with Screenplay and created Desktop shortcut: $ShortcutPath"
