# Prints the exact elevated regsvr32 /u command to unregister unify_vcam.dll.
# Intentionally does NOT auto-elevate or modify HKLM unless -Apply is explicitly passed.
param(
    [string]$DllPath = (Join-Path (Split-Path -Parent $MyInvocation.MyCommand.Path) "build\Release\unify_vcam.dll"),
    [switch]$Apply
)
$ErrorActionPreference = "Stop"

if (-not (Test-Path $DllPath)) {
    throw "unify_vcam.dll not found at '$DllPath'."
}
$resolved = (Resolve-Path $DllPath).Path
$principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
$isAdmin = $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)

if (-not $Apply) {
    Write-Host "Run this command in an Administrator PowerShell or cmd (or pass -Apply when already elevated):"
    Write-Host "  regsvr32 /u `"$resolved`""
    exit 0
}
if (-not $isAdmin) {
    Write-Host "This script does NOT auto-elevate. Re-run in an Administrator PowerShell:"
    Write-Host "  regsvr32 /u `"$resolved`""
    exit 1
}

$proc = Start-Process -FilePath "regsvr32.exe" -ArgumentList @("/u", "/s", "`"$resolved`"") -Wait -PassThru
if ($proc.ExitCode -ne 0) {
    throw "regsvr32 /u failed with exit code $($proc.ExitCode)"
}
Write-Host "Unregistered Unify Virtual Camera COM server successfully."
