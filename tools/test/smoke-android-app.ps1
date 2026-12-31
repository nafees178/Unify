param(
    [string]$ApkPath = 'apps\android\app\build\outputs\apk\debug\app-debug.apk',
    [string]$PackageName = 'org.unify.app',
    [string]$Activity = 'org.unify.app/.MainActivity',
    [string]$Serial = '',
    [int]$WaitSeconds = 6,
    [string]$AdbPath = 'D:\AndroidStudio\platform-tools\adb.exe'
)
$ErrorActionPreference = 'Stop'
$apk = (Resolve-Path -LiteralPath $ApkPath).Path

function Invoke-Adb([string[]]$Arguments, [int]$TimeoutSeconds = 45) {
    $escaped = $Arguments | ForEach-Object { if ($_ -match '\s') { '"' + ($_ -replace '"', '\"') + '"' } else { $_ } }
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $AdbPath
    $psi.Arguments = ($escaped -join ' ')
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true

    $proc = New-Object System.Diagnostics.Process
    $proc.StartInfo = $psi
    try {
        [void]$proc.Start()
        $stdoutTask = $proc.StandardOutput.ReadToEndAsync()
        $stderrTask = $proc.StandardError.ReadToEndAsync()
        if (-not $proc.WaitForExit($TimeoutSeconds * 1000)) {
            try { $proc.Kill() } catch {}
            throw "adb timed out after $TimeoutSeconds seconds: $($Arguments -join ' ')"
        }
        $proc.WaitForExit()
        $output = $stdoutTask.GetAwaiter().GetResult()
        $errorText = $stderrTask.GetAwaiter().GetResult()
        $exitCode = $proc.ExitCode
        if ($null -eq $exitCode -or $exitCode -ne 0) {
            throw "adb failed (exit=$exitCode): $errorText $output"
        }
        return $output
    } finally {
        $proc.Dispose()
    }
}

$devices = @((Invoke-Adb @('devices')) -split "`r?`n" | Where-Object { $_ -match '\tdevice$' } | ForEach-Object { ($_ -split '\s+')[0] })
if ($Serial) {
    if ($Serial -notin $devices) { throw 'Requested Android device is unavailable' }
} else {
    $emulators = @($devices | Where-Object { $_ -like 'emulator-*' })
    if ($emulators.Count -ne 1) { throw 'Exactly one authorized emulator is required, or specify -Serial explicitly.' }
    $Serial = $emulators[0]
}
$target = @('-s', $Serial)
Write-Host "Installing $apk on $Serial..."
Write-Host (Invoke-Adb ($target + @('install','-r',$apk)) 120)
Start-Sleep -Seconds 2
Invoke-Adb ($target + @('shell','am','force-stop',$PackageName)) | Out-Null
Start-Sleep -Seconds 1
$before = Invoke-Adb ($target + @('logcat','-b','crash','-d'))
Write-Host (Invoke-Adb ($target + @('shell','am','start','-W','-n',$Activity)))
Start-Sleep -Seconds $WaitSeconds
$pidOut = Invoke-Adb ($target + @('shell','pidof',$PackageName))
$activityState = Invoke-Adb ($target + @('shell','dumpsys','activity','activities'))
$after = Invoke-Adb ($target + @('logcat','-b','crash','-d'))
if ([string]::IsNullOrWhiteSpace($pidOut)) { throw "$PackageName is not running" }
if ($activityState -notmatch ('topResumedActivity=.*' + [regex]::Escape($PackageName))) { throw 'Unify is alive but its activity is not the foreground activity' }
if ($after -ne $before -and $after -match ('Process: ' + [regex]::Escape($PackageName))) { throw 'New Unify crash entry detected' }
Write-Host "PASS: $PackageName is foreground and alive (PID $($pidOut.Trim())) after $WaitSeconds seconds."
