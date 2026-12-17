# Segra TV for Android (Rust)

Native Android app for [segra.tv](https://segra.tv/), written in Rust with the
[Slint](https://slint.dev/) UI toolkit. The interface is drawn natively with
Skia. This app does not use a WebView, and it has no Java or Kotlin code.

## Features

- **Home**: Segra hero, feature cards, live GitHub star and fork counts.
- **Games**: live list from `https://segra.tv/api/games` with instant search.
- **Download**: latest Windows release info from GitHub Releases and a direct
  download button (opens in the system browser).
- **More**: links to the website, GitHub, changelog, Discord, supporters,
  privacy policy and terms of service.

## Architecture

- `rust/core` (`segra-core`): platform-independent logic. HTTP client, parsing
  of the segra.tv games API and GitHub API, search and text formatting. Has
  unit tests that run on the host.
- `rust/app` (`segra-app`): Slint UI (`ui/app.slint`) and the Android entry
  point (`android_main` via the `android-activity` crate). Builds to
  `libsegra_app.so`.
- `app`: Gradle module that packages the native library into an APK with
  Android `NativeActivity` (`android:hasCode="false"`).

## Build

The build runs in the cloud with GitHub Actions. Push to `main` and the
workflow `Build Android` runs the Rust core tests, cross-compiles the native
library for all Android ABIs (`arm64-v8a`, `armeabi-v7a`, `x86_64`, `x86`),
and uploads the debug APK as the artifact `segra-tv-debug-apk`.

Local build requirements:

- Rust with the Android targets (`rustup target add aarch64-linux-android
  armv7-linux-androideabi x86_64-linux-android i686-linux-android`)
- `cargo-ndk` (`cargo install cargo-ndk --locked`)
- Android SDK (platform 36, build-tools 36.0.0) and NDK
- JDK 17

```sh
cargo test --manifest-path rust/Cargo.toml -p segra-core
./gradlew assembleDebug
```

The Gradle build runs `cargo ndk` itself (task `cargoBuild`) and copies the
resulting `.so` files into `app/src/main/jniLibs`.
