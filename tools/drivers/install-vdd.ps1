<#
.SYNOPSIS
    Installs and verifies the unmodified, SignPath-signed VirtualDrivers/Virtual-Display-Driver (MttVDD).
    Never disables Secure Boot, HVCI, or Driver Signature Enforcement.
    Requires Administrator elevation.
#>
param(
    [Parameter(Mandatory = $true)]
    [string]$DriverDir,
    [string]$InstallConfigDir = 'C:\VirtualDisplayDriver',
    [int]$InitialDisplayCount = 0
)

$ErrorActionPreference = 'Stop'

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator
)
if (-not $isAdmin) {
    throw 'Administrator privileges are required to install Virtual Display Driver.'
}

$inf = Join-Path $DriverDir 'MttVDD.inf'
$cat = Join-Path $DriverDir 'MttVDD.cat'
$dll = Join-Path $DriverDir 'MttVDD.dll'
$xml = Join-Path $DriverDir 'vdd_settings.xml'

foreach ($f in @($inf, $cat, $dll)) {
    if (-not (Test-Path -LiteralPath $f)) { throw "Missing required driver file: $f" }
}

# Verify Authenticode signatures on catalog and driver binary before touching system state
foreach ($signedFile in @($cat, $dll)) {
    $sig = Get-AuthenticodeSignature -LiteralPath $signedFile
    if ($sig.Status -ne 'Valid') {
        throw "Signature verification failed for $signedFile ($($sig.Status): $($sig.StatusMessage))"
    }
    Write-Host "Verified signature: $(Split-Path $signedFile -Leaf) -> $($sig.SignerCertificate.Subject)"
}

# Stage configuration directory & registry path (do not overwrite an existing user XML)
New-Item -ItemType Directory -Path $InstallConfigDir -Force | Out-Null
$destXml = Join-Path $InstallConfigDir 'vdd_settings.xml'
if (-not (Test-Path -LiteralPath $destXml) -and (Test-Path -LiteralPath $xml)) {
    $content = Get-Content -LiteralPath $xml -Raw -Encoding UTF8
    $content = [regex]::Replace($content, '(<monitors>\s*<count>)\d+(</count>)', "`${1}$InitialDisplayCount`${2}")
    Set-Content -LiteralPath $destXml -Value $content -Encoding UTF8
}

$regPath = 'HKLM:\SOFTWARE\MikeTheTech\VirtualDisplayDriver'
if (-not (Test-Path $regPath)) {
    New-Item -Path $regPath -Force | Out-Null
}
New-ItemProperty -Path $regPath -Name 'VDDPATH' -PropertyType String -Value $InstallConfigDir -Force | Out-Null

# Stage driver package into DriverStore
Write-Host "Adding driver package to DriverStore: $inf"
& pnputil.exe /add-driver $inf /install | Out-Host
if ($LASTEXITCODE -ne 0 -and $LASTEXITCODE -ne 259) {
    throw "pnputil /add-driver failed with exit code $LASTEXITCODE"
}

# Check if Root\MttVDD device node already exists
$existing = Get-PnpDevice -ErrorAction SilentlyContinue | Where-Object { $_.InstanceId -like 'ROOT\DISPLAY\*' -and $_.FriendlyName -like '*Virtual Display Driver*' }
if (-not $existing) {
    Write-Host 'Creating root-enumerated device node Root\MttVDD via SetupAPI...'
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;

public static class VddInstaller {
    public static readonly Guid DisplayClassGuid = new Guid("4D36E968-E325-11CE-BFC1-08002BE10318");
    const uint DICD_GENERATE_ID = 0x00000001;
    const uint SPDRP_HARDWAREID = 0x00000001;
    const uint DIF_REGISTERDEVICE = 0x00000019;
    const uint INSTALLFLAG_FORCE = 0x00000001;

    [StructLayout(LayoutKind.Sequential)]
    struct SP_DEVINFO_DATA {
        public uint cbSize;
        public Guid ClassGuid;
        public uint DevInst;
        public IntPtr Reserved;
    }

    [DllImport("setupapi.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern IntPtr SetupDiCreateDeviceInfoList(ref Guid classGuid, IntPtr hwndParent);

    [DllImport("setupapi.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool SetupDiCreateDeviceInfoW(
        IntPtr deviceInfoSet, string deviceName, ref Guid classGuid,
        string deviceDescription, IntPtr hwndParent, uint creationFlags,
        ref SP_DEVINFO_DATA deviceInfoData);

    [DllImport("setupapi.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool SetupDiSetDeviceRegistryPropertyW(
        IntPtr deviceInfoSet, ref SP_DEVINFO_DATA deviceInfoData,
        uint property, byte[] propertyBuffer, uint propertyBufferSize);

    [DllImport("setupapi.dll", SetLastError = true)]
    static extern bool SetupDiCallClassInstaller(
        uint installFunction, IntPtr deviceInfoSet, ref SP_DEVINFO_DATA deviceInfoData);

    [DllImport("setupapi.dll", SetLastError = true)]
    static extern bool SetupDiDestroyDeviceInfoList(IntPtr deviceInfoSet);

    [DllImport("newdev.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool UpdateDriverForPlugAndPlayDevicesW(
        IntPtr hwndParent, string hardwareId, string fullInfPath,
        uint installFlags, out bool rebootRequired);

    public static bool InstallRootDevice(string hardwareId, string infPath, out bool rebootRequired, out int err) {
        rebootRequired = false;
        err = 0;
        Guid guid = DisplayClassGuid;
        IntPtr set = SetupDiCreateDeviceInfoList(ref guid, IntPtr.Zero);
        if (set == new IntPtr(-1)) { err = Marshal.GetLastWin32Error(); return false; }
        try {
            var data = new SP_DEVINFO_DATA();
            data.cbSize = (uint)Marshal.SizeOf(data);
            if (!SetupDiCreateDeviceInfoW(set, "DISPLAY", ref guid, "Virtual Display Driver", IntPtr.Zero, DICD_GENERATE_ID, ref data)) {
                err = Marshal.GetLastWin32Error();
                return false;
            }
            byte[] hwBytes = Encoding.Unicode.GetBytes(hardwareId + "\0\0");
            if (!SetupDiSetDeviceRegistryPropertyW(set, ref data, SPDRP_HARDWAREID, hwBytes, (uint)hwBytes.Length)) {
                err = Marshal.GetLastWin32Error();
                return false;
            }
            if (!SetupDiCallClassInstaller(DIF_REGISTERDEVICE, set, ref data)) {
                err = Marshal.GetLastWin32Error();
                return false;
            }
        } finally {
            SetupDiDestroyDeviceInfoList(set);
        }
        if (!UpdateDriverForPlugAndPlayDevicesW(IntPtr.Zero, hardwareId, infPath, INSTALLFLAG_FORCE, out rebootRequired)) {
            err = Marshal.GetLastWin32Error();
            return false;
        }
        return true;
    }
}
"@
    $reboot = $false
    $err = 0
    $ok = [VddInstaller]::InstallRootDevice('Root\MttVDD', (Resolve-Path -LiteralPath $inf).Path, [ref]$reboot, [ref]$err)
    if (-not $ok) {
        throw "SetupAPI/newdev installation failed with Win32 error $err (0x$($err.ToString('X8')))"
    }
    Write-Host "Device registered and bound. RebootRequired=$reboot"
} else {
    Write-Host "Existing device found: $($existing.FriendlyName) ($($existing.InstanceId)) Status=$($existing.Status)"
}

# Wait briefly for MTTVirtualDisplayPipe
$pipePath = '\\.\pipe\MTTVirtualDisplayPipe'
for ($i = 0; $i -lt 20; $i++) {
    if (Test-Path -LiteralPath $pipePath) { break }
    Start-Sleep -Milliseconds 500
}
if (Test-Path -LiteralPath $pipePath) {
    Write-Host "SUCCESS: Named pipe available at $pipePath"
} else {
    Write-Warning "Named pipe $pipePath did not appear within 10s. Check Device Manager / Event Log."
}
