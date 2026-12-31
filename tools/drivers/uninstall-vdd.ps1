<#
.SYNOPSIS
    Safely uninstalls the Virtual Display Driver (Root\MttVDD) without touching physical displays.
    Requires Administrator elevation.
#>
param(
    [switch]$RemoveSettings
)

$ErrorActionPreference = 'Stop'

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator
)
if (-not $isAdmin) {
    throw 'Administrator privileges are required to uninstall Virtual Display Driver.'
}

$devs = Get-PnpDevice -ErrorAction SilentlyContinue | Where-Object {
    $_.Class -eq 'Display' -and ($_.HardwareID -contains 'Root\MttVDD' -or $_.FriendlyName -like '*Virtual Display Driver*')
}
foreach ($d in $devs) {
    Write-Host "Removing device: $($d.FriendlyName) ($($d.InstanceId))"
    & pnputil.exe /remove-device $d.InstanceId | Out-Host
}

$oemList = & pnputil.exe /enum-drivers
$blocks = ($oemList -join "`n") -split "`r?`n`r?`n"
foreach ($b in $blocks) {
    if ($b -match 'mttvdd\.inf' -and $b -match 'Published Name\s*:\s*(oem\d+\.inf)') {
        $oem = $Matches[1]
        Write-Host "Deleting driver package: $oem"
        & pnputil.exe /delete-driver $oem /uninstall /force | Out-Host
    }
}

if ($RemoveSettings) {
    $regPath = 'HKLM:\SOFTWARE\MikeTheTech\VirtualDisplayDriver'
    if (Test-Path $regPath) { Remove-Item $regPath -Recurse -Force }
    if (Test-Path 'C:\VirtualDisplayDriver') { Remove-Item 'C:\VirtualDisplayDriver' -Recurse -Force }
}
Write-Host 'Virtual Display Driver removal complete.'
