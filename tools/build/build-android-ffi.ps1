param(
    [string]$NdkPath = "D:\AndroidStudio\ndk\30.0.16248370"
)

$ErrorActionPreference = "Stop"
$ndkBin = Join-Path $NdkPath "toolchains\llvm\prebuilt\windows-x86_64\bin"

if (-not (Test-Path $ndkBin)) {
    throw "Android NDK LLVM bin directory not found at: $ndkBin"
}

$targets = @(
    @{ Rust = "aarch64-linux-android"; Abi = "arm64-v8a"; Clang = "aarch64-linux-android29-clang.cmd"; LinkerEnv = "CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER"; CcEnv = "CC_aarch64_linux_android"; ArEnv = "AR_aarch64_linux_android" },
    @{ Rust = "x86_64-linux-android";  Abi = "x86_64";    Clang = "x86_64-linux-android29-clang.cmd";  LinkerEnv = "CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER";  CcEnv = "CC_x86_64_linux_android";  ArEnv = "AR_x86_64_linux_android" }
)

foreach ($t in $targets) {
    Write-Host "Building unify-ffi for $($t.Rust) ($($t.Abi))..."
    Set-Item "Env:$($t.CcEnv)" (Join-Path $ndkBin $t.Clang)
    Set-Item "Env:$($t.ArEnv)" (Join-Path $ndkBin "llvm-ar.exe")
    Set-Item "Env:$($t.LinkerEnv)" (Join-Path $ndkBin $t.Clang)
    cargo build --locked -p unify-ffi --target $t.Rust --release
    if ($LASTEXITCODE -ne 0) { throw "Android FFI build failed for $($t.Rust)" }
    $destDir = "apps\android\core-bridge\src\main\jniLibs\$($t.Abi)"
    New-Item -ItemType Directory -Force -Path $destDir | Out-Null
    Copy-Item "target\$($t.Rust)\release\libunify_ffi.so" -Destination (Join-Path $destDir "libunify_ffi.so") -Force
}

Write-Host "Android FFI libraries staged successfully under apps\android\core-bridge\src\main\jniLibs\"
