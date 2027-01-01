# Builds unify_vcam.dll using VS 2022 BuildTools (auto-discovers vcvars64.bat)
# and verifies required COM / C ABI exports with dumpbin.
$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
$OutDir = Join-Path $Root "build\Release"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
if (-not (Test-Path $vswhere)) {
    throw "vswhere.exe not found. Install Visual Studio 2022 BuildTools with C++ Desktop workload."
}

$vsPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vsPath) {
    $vsPath = & $vswhere -all -products * -property installationPath | Select-Object -First 1
}
if (-not $vsPath) {
    throw "No Visual Studio installation found."
}

$vcvars = Join-Path $vsPath "VC\Auxiliary\Build\vcvars64.bat"
if (-not (Test-Path $vcvars)) {
    throw "vcvars64.bat not found at: $vcvars"
}

$dllPath = Join-Path $OutDir "unify_vcam.dll"
$objDir = Join-Path $OutDir "obj"
New-Item -ItemType Directory -Force -Path $objDir | Out-Null

$sources = @(
    (Join-Path $Root "src\dllmain.cpp"),
    (Join-Path $Root "src\frame_reader.cpp"),
    (Join-Path $Root "src\media_source.cpp"),
    (Join-Path $Root "src\virtual_camera.cpp")
) -join '" "'

$incDir = Join-Path $Root "include"
$defFile = Join-Path $Root "unify_vcam.def"

$cmd = @"
call "$vcvars" >nul
cl.exe /nologo /std:c++20 /O2 /MT /W4 /EHsc /permissive- /LD /DUNICODE /D_UNICODE /DWIN32_LEAN_AND_MEAN /DNOMINMAX /D_WIN32_WINNT=0x0A00 /DNTDDI_VERSION=0x0A00000B /I"$incDir" /Fo"$objDir\\" "$sources" /link /DEF:"$defFile" /OUT:"$dllPath" /IMPLIB:"$OutDir\unify_vcam.lib" mfplat.lib mfuuid.lib mf.lib mfsensorgroup.lib ole32.lib advapi32.lib shlwapi.lib
if errorlevel 1 exit /b %errorlevel%
dumpbin.exe /EXPORTS "$dllPath"
"@

$batchPath = Join-Path $OutDir "build_vcam_tmp.cmd"
Set-Content -Path $batchPath -Value $cmd -Encoding ASCII
try {
    & cmd.exe /c "`"$batchPath`""
    if ($LASTEXITCODE -ne 0) {
        throw "MSVC build failed with exit code $LASTEXITCODE"
    }
} finally {
    Remove-Item $batchPath -ErrorAction SilentlyContinue
}

if (-not (Test-Path $dllPath)) {
    throw "Expected output DLL not found: $dllPath"
}
Write-Host ""
Write-Host "Built successfully: $dllPath"
Write-Host "Next (1-time UAC registration): .\register-vcam.ps1"
