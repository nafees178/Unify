param(
    [string]$ApkPath = "apps\android\app\build\outputs\apk\debug\app-debug.apk",
    [string]$PackageName = "org.unify.app",
    [string]$Activity = "org.unify.app/.MainActivity",
    [int]$WaitSeconds = 6
)

$ErrorActionPreference = "Stop"
$env:PATH = "D:\AndroidStudio\platform-tools;$env:PATH"

if (-not (Test-Path $ApkPath)) {
    Write-Error "APK not found: $ApkPath"
    exit 1
}

$devices = (adb devices | Select-String -Pattern "\tdevice$")
if (-not $devices) {
    Write-Host "NO_AUTHORIZED_DEVICE: No authorized Android device/emulator attached."
    adb devices -l
    exit 2
}

Write-Host "Installing $ApkPath..."
adb install -r $ApkPath
if ($LASTEXITCODE -ne 0) {
    Write-Error "adb install failed"
    exit 1
}

adb shell am force-stop $PackageName
if ($LASTEXITCODE -ne 0) { throw "Could not stop the previous app instance" }
adb logcat -b crash -c
Write-Host "Launching $Activity..."
adb shell am start -W -n $Activity
if ($LASTEXITCODE -ne 0) { throw "Android launch failed" }
Start-Sleep -Seconds $WaitSeconds

$pidOut = (adb shell pidof $PackageName 2>$null)
$crashLog = (adb logcat -b crash -d)

if ($crashLog -match "FATAL EXCEPTION|AndroidRuntime|SIGABRT|SIGSEGV|UnsatisfiedLinkError|SecurityException|ForegroundServiceDidNotStartInTimeException") {
    Write-Host "FAIL: Crash detected in logcat:"
    Write-Host $crashLog
    exit 1
}

if (-not $pidOut -or [string]::IsNullOrWhiteSpace($pidOut)) {
    Write-Host "FAIL: Process $PackageName is not running after $WaitSeconds seconds."
    Write-Host $crashLog
    exit 1
}

Write-Host "PASS: $PackageName is alive (PID $($pidOut.Trim())) after $WaitSeconds seconds with zero fatal crashes."
exit 0
