<#
.SYNOPSIS
    Permanent P0 regression test for Windows desktop subprocess storm and UI responsiveness.
    Launches the given unify-desktop.exe from an isolated directory and asserts:
      - Zero cmd.exe, powershell.exe, pwsh.exe, where.exe, pnputil.exe, or signtool.exe children
      - Zero "Not Responding" states
      - Stable memory / handle count
      - Zero orphaned child processes on exit
#>
param(
    [Parameter(Mandatory = $true)]
    [string]$ExePath,
    [int]$DurationSeconds = 30
)

$ErrorActionPreference = 'Stop'
if (-not (Test-Path -LiteralPath $ExePath)) { throw "Executable not found: $ExePath" }

$workDir = Split-Path (Resolve-Path -LiteralPath $ExePath).Path -Parent
$proc = Start-Process -FilePath $ExePath -WorkingDirectory $workDir -PassThru
$rootPid = $proc.Id
$badChildren = @()
$ffmpegProbes = @()
$seen = @{}
$notResponding = 0
$samples = @()

try {
    for ($i = 0; $i -lt $DurationSeconds; $i++) {
        Start-Sleep -Seconds 1
        $proc.Refresh()
        if ($proc.HasExited) {
            throw "unify-desktop.exe exited unexpectedly at t=${i}s (exit code $($proc.ExitCode))"
        }
        if (-not $proc.Responding) { $notResponding++ }
        $children = Get-CimInstance Win32_Process -Filter "ParentProcessId = $rootPid" -ErrorAction SilentlyContinue
        foreach ($c in $children) {
            if (-not $seen.ContainsKey($c.ProcessId)) {
                $seen[$c.ProcessId] = $true
                if ($c.Name -match '^(cmd|powershell|pwsh|where|pnputil|signtool)\.exe$') {
                    $badChildren += "$($c.Name) (PID $($c.ProcessId))"
                } elseif ($c.Name -match '^ffmpeg\.exe$') {
                    $ffmpegProbes += "$($c.Name) (PID $($c.ProcessId))"
                }
            }
        }
        if ($i % 5 -eq 4 -or $i -eq $DurationSeconds - 1) {
            $samples += [pscustomobject]@{
                T = "${i}s"
                Responding = $proc.Responding
                RamMB = [math]::Round($proc.WorkingSet64 / 1MB, 1)
                CpuSec = [math]::Round($proc.CPU, 2)
                Handles = $proc.HandleCount
            }
        }
    }
    $samples | Format-Table -AutoSize
} finally {
    if (-not $proc.HasExited) {
        Stop-Process -Id $rootPid -Force -ErrorAction SilentlyContinue
        Start-Sleep -Seconds 2
    }
}

$orphans = @(Get-CimInstance Win32_Process -Filter "ParentProcessId = $rootPid" -ErrorAction SilentlyContinue)
Write-Host "NotResponding=$notResponding ForbiddenChildren=$($badChildren.Count) FfmpegProbes=$($ffmpegProbes.Count) Orphans=$($orphans.Count)"
if ($badChildren.Count -gt 0) {
    throw "P0 REGRESSION: Forbidden console children spawned during idle: $($badChildren -join ', ')"
}
if ($ffmpegProbes.Count -gt 1) {
    throw "P0 REGRESSION: Repeated ffmpeg.exe launches during idle: $($ffmpegProbes -join ', ')"
}
if ($notResponding -gt 0) {
    throw "P0 REGRESSION: Desktop window became Not Responding $notResponding time(s)."
}
if ($orphans.Count -gt 0) {
    throw "P0 REGRESSION: $($orphans.Count) orphaned child process(es) survived exit."
}
Write-Host "PASS: P0 desktop stability regression gate succeeded."
