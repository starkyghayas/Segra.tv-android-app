# Build Sagra.tv on Windows (PowerShell).
# Requirements: Rust with Android targets, cargo-ndk, Android SDK 36,
# Android NDK, build-tools 36.0.0 and JDK 17.
$ErrorActionPreference = "Stop"

Set-Location (Join-Path $PSScriptRoot "..")

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Error "cargo is not installed"
}
if (-not $env:ANDROID_HOME -and -not $env:ANDROID_SDK_ROOT) {
    Write-Error "Set ANDROID_HOME or ANDROID_SDK_ROOT first"
}
if (-not $env:ANDROID_HOME) { $env:ANDROID_HOME = $env:ANDROID_SDK_ROOT }

if (-not $env:ANDROID_NDK_HOME) {
    $ndkRoot = Join-Path $env:ANDROID_HOME "ndk"
    if (Test-Path $ndkRoot) {
        $env:ANDROID_NDK_HOME = Get-ChildItem $ndkRoot -Directory |
            Sort-Object Name -Descending | Select-Object -First 1 -ExpandProperty FullName
    }
}
if (-not $env:ANDROID_NDK_ROOT) { $env:ANDROID_NDK_ROOT = $env:ANDROID_NDK_HOME }
if (-not $env:ANDROID_JAR) {
    $env:ANDROID_JAR = Join-Path $env:ANDROID_HOME "platforms\android-36\android.jar"
}
if (-not $env:ANDROID_BUILD_TOOLS_VERSION) { $env:ANDROID_BUILD_TOOLS_VERSION = "36.0.0" }

Write-Host "==> Unit tests for Rust core"
cargo test --manifest-path rust/Cargo.toml -p segra-core
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "==> Building APKs and AAB"
& .\gradlew.bat assembleDebug assembleRelease bundleRelease @args
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "==> Outputs"
Get-ChildItem app\build\outputs\apk\debug, app\build\outputs\apk\release, app\build\outputs\bundle\release |
    Format-Table Name, Length
