<#
.SYNOPSIS
Smoke test for the standalone Windows Tauri 2 desktop binary (`unify-desktop.exe`).
Verifies:
1. No localhost:1420 frontend dev server is running.
2. The executable exists and is built with embedded `custom-protocol` frontend assets.
3. The executable launches directly, stays alive without crashing, and initializes
   persistent `%LOCALAPPDATA%\Unify\unify.db` and `identity.json`.
#>
param(
    [string]$ExePath = "apps\windows\src-tauri\target\release\unify-desktop.exe"
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $ExePath)) {
    throw "Executable not found: $ExePath"
}

$fullExe = (Resolve-Path $ExePath).Path
Write-Host "Checking no dev server is listening on localhost:1420..."
$devConn = Get-NetTCPConnection -LocalPort 1420 -State Listen -ErrorAction SilentlyContinue
if ($devConn) {
    throw "Aborting smoke test: a process is listening on port 1420. Stop dev servers first."
}

$bytes = [System.IO.File]::ReadAllBytes($fullExe)
$text = [System.Text.Encoding]::ASCII.GetString($bytes)
if (-not ($text.Contains("tauri://localhost") -or $text.Contains("tauri.localhost"))) {
    throw "Binary appears to be missing Tauri custom-protocol embedded asset support."
}
Write-Host "OK: Binary contains Tauri custom-protocol support ($($bytes.Length) bytes)."

$proc = Start-Process -FilePath $fullExe -PassThru
try {
    Start-Sleep -Seconds 4
    $proc.Refresh()
    if ($proc.HasExited) {
        throw "unify-desktop.exe exited prematurely with code $($proc.ExitCode)."
    }
    $dataDir = Join-Path $env:LOCALAPPDATA "Unify"
    $dbPath = Join-Path $dataDir "unify.db"
    $idPath = Join-Path $dataDir "identity.json"
    if (-not (Test-Path $dbPath)) {
        throw "Expected persistent SQLite database missing: $dbPath"
    }
    if (-not (Test-Path $idPath)) {
        throw "Expected persistent identity missing: $idPath"
    }
    Write-Host "PASS: unify-desktop.exe running (PID $($proc.Id)) with no dev server."
    Write-Host "PASS: Persistent DB present ($((Get-Item $dbPath).Length) bytes)."
    Write-Host "PASS: Persistent identity present ($((Get-Item $idPath).Length) bytes)."
}
finally {
    if ($proc -and -not $proc.HasExited) {
        Stop-Process -Id $proc.Id -Force
    }
}
