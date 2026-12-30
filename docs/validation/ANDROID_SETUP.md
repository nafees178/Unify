# Android Setup & Build Guide

## Prerequisites
- OpenJDK 17 (`JAVA_HOME` configured).
- Android SDK with `platforms/android-36+` (or `37.0`), `build-tools/36.0.0+`, `ndk/30.0.16248370`, `cmake/4.4.5`.
- Rust targets: `rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android`.
- `apps/android/local.properties` containing `sdk.dir=D\:\\AndroidStudio` (or your SDK path).

## Build Native FFI + Debug APK
```powershell
.\tools\build\build-android-ffi.ps1
cd apps\android
.\gradlew.bat assembleDebug --no-daemon
```
Output APK: `apps/android/app/build/outputs/apk/debug/app-debug.apk`.
