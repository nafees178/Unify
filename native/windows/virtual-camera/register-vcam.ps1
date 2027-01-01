# Prints the exact one-time elevated regsvr32 command to register unify_vcam.dll.
# Intentionally does NOT auto-elevate or modify HKLM unless -Apply is explicitly passed.
param(
    [string]$DllPath = (Join-Path (Split-Path -Parent $MyInvocation.MyCommand.Path) "build\Release\unify_vcam.dll"),
    [switch]$Apply
)
$ErrorActionPreference = "Stop"

if (-not (Test-Path $DllPath)) {
    throw "unify_vcam.dll not found at '$DllPath'. Run .\build-vcam.ps1 first."
}
$resolved = (Resolve-Path $DllPath).Path
$principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
$isAdmin = $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)

Write-Host "Unify Virtual Camera CLSID: {D4A7C3E2-6B91-4F58-A2E4-9C1F3B8D7E52}"
Write-Host "DLL path: $resolved"
Write-Host ""
if (-not $Apply) {
    Write-Host "Run this one-time command in an Administrator PowerShell or cmd (or pass -Apply when already elevated):"
    Write-Host "  regsvr32 `"$resolved`""
    exit 0
}
if (-not $isAdmin) {
    Write-Host "This script does NOT auto-elevate. Re-run in an Administrator PowerShell:"
    Write-Host "  regsvr32 `"$resolved`""
    exit 1
}

$proc = Start-Process -FilePath "regsvr32.exe" -ArgumentList @("/s", "`"$resolved`"") -Wait -PassThru
if ($proc.ExitCode -ne 0) {
    throw "regsvr32 failed with exit code $($proc.ExitCode)"
}
Write-Host "Registered Unify Virtual Camera COM server successfully."
Write-Host "Start a virtual camera session from Unify Desktop to expose 'Unify Camera'."
