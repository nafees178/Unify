param(
    [string]$AndroidSdk = 'D:\AndroidStudio',
    [string]$JavaHome = 'C:\Users\Nafees\.jdks\jbr-17.0.14',
    [string]$NdkVersion = '30.0.16248370',
    [switch]$Verify
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
function Run-Native($Command, [string[]]$Arguments) {
    & $Command @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Command failed ($LASTEXITCODE)" }
}
Push-Location $root
$stage = Join-Path ([System.IO.Path]::GetTempPath()) ('unify-dist-' + [guid]::NewGuid())
try {
    $commit = (git rev-parse HEAD).Trim()
    if (git status --porcelain) { throw 'Commit source changes before making a matching distribution.' }
    $env:ANDROID_HOME = $AndroidSdk
    $env:ANDROID_SDK_ROOT = $AndroidSdk
    $env:JAVA_HOME = $JavaHome
    Push-Location apps/windows
    try {
        Run-Native pnpm @('install','--frozen-lockfile')
        Run-Native pnpm @('build')
    } finally { Pop-Location }
    Run-Native cargo @('build','--locked','--release','-p','unify-win-agent','-p','unify-cli')
    Run-Native cargo @('build','--locked','--release','--manifest-path','apps/windows/src-tauri/Cargo.toml','--features','custom-protocol')
    & "$root/tools/build/build-android-ffi.ps1" -NdkPath (Join-Path $AndroidSdk "ndk/$NdkVersion")
    Push-Location apps/android
    try { Run-Native '.\gradlew.bat' @('assembleDebug','--no-daemon') } finally { Pop-Location }
    if ((git rev-parse HEAD).Trim() -ne $commit -or (git status --porcelain)) { throw 'Source changed during distribution build.' }
    $portable = New-Item -ItemType Directory -Path (Join-Path $stage 'portable') -Force
    Copy-Item apps/windows/src-tauri/target/release/unify-desktop.exe,target/release/unify-win-agent.exe,target/release/unify-cli.exe,LICENSE,NOTICE,README.md -Destination $portable.FullName
    if (Test-Path 'tools/drivers') {
        $drvOut = New-Item -ItemType Directory -Path (Join-Path $portable.FullName 'tools/drivers') -Force
        Copy-Item 'tools/drivers/*.ps1' -Destination $drvOut.FullName
    }
    $zip = Join-Path $stage 'unify-windows-x64-portable.zip'
    $apk = Join-Path $stage 'Unify-Android.apk'
    Compress-Archive -Path "$portable/*" -DestinationPath $zip
    Copy-Item apps/android/app/build/outputs/apk/debug/app-debug.apk $apk
    $artifacts = @($zip,$apk)
    $config = Get-Content apps/windows/src-tauri/tauri.conf.json -Raw | ConvertFrom-Json
    $gradle = Get-Content apps/android/app/build.gradle.kts -Raw
    $protocol = Get-Content crates/unify-protocol/src/lib.rs -Raw
    $versionCode = [int]([regex]::Match($gradle,'versionCode\s*=\s*(\d+)').Groups[1].Value)
    $major = [int]([regex]::Match($protocol,'PROTOCOL_MAJOR: u32 = (\d+)').Groups[1].Value)
    $minor = [int]([regex]::Match($protocol,'PROTOCOL_MINOR: u32 = (\d+)').Groups[1].Value)
    $hashes = @($artifacts | ForEach-Object { @{ filename = Split-Path $_ -Leaf; sha256 = (Get-FileHash $_ -Algorithm SHA256).Hash.ToLowerInvariant() } })
    $info = [ordered]@{
        git_commit = $commit; application_version = $config.version; android_version_code = $versionCode
        protocol_version = "$major.$minor"; build_timestamp = [DateTime]::UtcNow.ToString('o')
        artifacts = $hashes
        verification = [ordered]@{ windows_launch = 'not_run'; windows_stability = 'not_run'; android_launch = 'not_run' }
        runtime_dependencies = @('Windows x64 with Microsoft Edge WebView2 Runtime', 'Android API 29+ on arm64-v8a or x86_64')
        known_limitations = @('Android debug signing; production signing pending', 'Windows installer tooling not included in this command', 'Physical 3-device LAN acceptance, WHQL virtual mic/camera/gamepad drivers pending')
    }
    $output = New-Item -ItemType Directory -Path AI -Force
    $hashes | ForEach-Object { "$($_.sha256)  $($_.filename)" } | Set-Content "$stage/SHA256SUMS.txt" -Encoding ascii
    "$($hashes[0].sha256)  $($hashes[0].filename)" | Set-Content "$stage/unify-windows-x64-portable.zip.sha256" -Encoding ascii
    $info | ConvertTo-Json -Depth 5 | Set-Content "$stage/BUILD_INFO.json" -Encoding utf8
    Copy-Item ($artifacts + @("$stage/SHA256SUMS.txt","$stage/BUILD_INFO.json","$stage/unify-windows-x64-portable.zip.sha256")) -Destination $output.FullName -Force
    Write-Host "Distribution built from $commit"
    if ($Verify) {
        $failure = @()
        try {
            $extracted = Join-Path $stage 'extracted'
            Expand-Archive $zip $extracted
            & "$root/tools/test/smoke-windows-desktop.ps1" -ExePath (Join-Path $extracted 'unify-desktop.exe')
            $info.verification.windows_launch = 'passed'
            & "$root/tools/test/smoke-windows-stability.ps1" -ExePath (Join-Path $extracted 'unify-desktop.exe') -DurationSeconds 30
            $info.verification.windows_stability = 'passed'
        } catch {
            if ($info.verification.windows_launch -ne 'passed') { $info.verification.windows_launch = 'failed' }
            else { $info.verification.windows_stability = 'failed' }
            $failure += "Windows: $($_.Exception.Message)"
        }
        try {
            Run-Native powershell @('-NoProfile','-ExecutionPolicy','Bypass','-File',"$root/tools/test/smoke-android-app.ps1",'-ApkPath',$apk,'-AdbPath',(Join-Path $AndroidSdk 'platform-tools/adb.exe'))
            $info.verification.android_launch = 'passed'
        } catch { $info.verification.android_launch = 'failed'; $failure += "Android: $($_.Exception.Message)" }
        $info | ConvertTo-Json -Depth 5 | Set-Content "$output/BUILD_INFO.json" -Encoding utf8
        if ($failure.Count) { throw ('Distribution built; launch verification incomplete: ' + ($failure -join ' | ')) }
    }
} finally {
    Pop-Location
    if (Test-Path -LiteralPath $stage) {
        Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
    }
}
