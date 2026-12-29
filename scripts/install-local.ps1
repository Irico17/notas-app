<#
.SYNOPSIS
  Installs the locally built Notas for the current user (no admin rights).

.DESCRIPTION
  Copies target\release\notas.exe and its DLLs to %LOCALAPPDATA%\Programs\Notas,
  creates a Start Menu shortcut, sets the global shortcut and, optionally,
  starting with Windows. Build first:  cargo build --release -p notas

.EXAMPLE
  .\scripts\install-local.ps1 -Hotkey "Ctrl+Alt+D" -Autostart -ReplaceCaptura
#>
param(
    [string]$Hotkey = "Ctrl+Alt+N",
    [switch]$Autostart,
    # Stops the old "Captura" app and disables its startup shortcut (does not delete it).
    [switch]$ReplaceCaptura
)
$ErrorActionPreference = 'Stop'

$root = Split-Path $PSScriptRoot -Parent
$exe = Join-Path $root 'target\release\notas.exe'
if (-not (Test-Path $exe)) { throw "notas.exe not found. Build first: cargo build --release -p notas" }

$dest = Join-Path $env:LOCALAPPDATA 'Programs\Notas'
$cfgDir = Join-Path $env:APPDATA 'notas'
$startMenu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
$startup = Join-Path $startMenu 'Startup'

if ($ReplaceCaptura) {
    Get-Process -Name 'Captura' -ErrorAction SilentlyContinue | Stop-Process -Force
    $old = Join-Path $startup 'Captura.lnk'
    if (Test-Path $old) { Move-Item $old "$old.disabled" -Force; Write-Host "Captura: startup shortcut disabled ($old.disabled)" }
    Write-Host "Captura: stopped (its files were not deleted)"
}

# Close any running Notas so its files can be replaced: first asking it to save and quit
# (it also finishes a recording), then by force if it did not.
if (Get-Process -Name 'notas' -ErrorAction SilentlyContinue) {
    & $exe --quit
    Get-Process -Name 'notas' -ErrorAction SilentlyContinue | Wait-Process -Timeout 12 -ErrorAction SilentlyContinue
}
Get-Process -Name 'notas' -ErrorAction SilentlyContinue | Stop-Process -Force
# Wait until it is gone: Windows keeps the .exe locked for a moment after the kill.
Get-Process -Name 'notas' -ErrorAction SilentlyContinue | Wait-Process -Timeout 10 -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 400

New-Item -ItemType Directory -Force -Path $dest | Out-Null
Copy-Item $exe $dest -Force
$dlls = @(
    (Join-Path $root 'target\release\WebView2Loader.dll'),   # only needed by GNU builds
    (Join-Path $root 'apps\desktop\ort-lib\onnxruntime.dll'),
    (Join-Path $cfgDir 'models\onnxruntime.dll')
)
foreach ($d in $dlls) {
    if (Test-Path $d) { Copy-Item $d $dest -Force }
}

# Settings: only the shortcut and autostart are changed; everything else is kept.
New-Item -ItemType Directory -Force -Path $cfgDir | Out-Null
$cfg = Join-Path $cfgDir 'settings.json'
if (Test-Path $cfg) { $s = Get-Content $cfg -Raw | ConvertFrom-Json } else { $s = New-Object PSObject }
$s | Add-Member -NotePropertyName 'hotkey' -NotePropertyValue $Hotkey -Force
if ($Autostart) {
    $s | Add-Member -NotePropertyName 'start_with_system' -NotePropertyValue $true -Force
    # Notas does not create this entry when it opens; the switch in Settings (or this) does.
    Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'Notas' -Value ('"{0}" --hidden' -f (Join-Path $dest 'notas.exe'))
}
$json = $s | ConvertTo-Json -Depth 20
[IO.File]::WriteAllText($cfg, $json, (New-Object System.Text.UTF8Encoding $false))

# Start Menu shortcut.
$sh = New-Object -ComObject WScript.Shell
$lnk = $sh.CreateShortcut((Join-Path $startMenu 'Notas.lnk'))
$lnk.TargetPath = Join-Path $dest 'notas.exe'
$lnk.WorkingDirectory = $dest
$lnk.Description = 'Notas: notas rapidas con dictado local'
$lnk.Save()

# Through Explorer, so that Notas does not close with the program this script runs in.
Start-Process explorer.exe -ArgumentList ('"{0}"' -f (Join-Path $startMenu 'Notas.lnk'))
Write-Host "Notas installed in $dest  (shortcut: $Hotkey)"
