# Install and build

## Get the built APKs

1. Open https://github.com/starkyghayas/Segra.tv-android-app/actions.
2. Open the latest successful **Build Android** run.
3. Download the artifact **sagra-tv-debug-apk**.
4. Unzip it. Install `app-universal-debug.apk` on a phone, or pick an ABI
   specific APK:
   - `app-arm64-v8a-debug.apk` – most modern phones
   - `app-armeabi-v7a-debug.apk` – older 32-bit phones
   - `app-x86_64-debug.apk` / `app-x86-debug.apk` – emulators and x86 devices
5. Allow "Install unknown apps" for your file manager or browser, then open
   the APK.

The debug APK is signed with the Android debug key and is for testing.

## Release artifacts

The same workflow uploads:

- `sagra-tv-release-apk` – unsigned release APKs (universal and per ABI)
- `sagra-tv-release-aab` – unsigned Android App Bundle

Signing credentials are not stored in this repository. To sign a release
build, create a keystore outside the repository and add a signing config in
`app/build.gradle.kts`:

```kotlin
android {
    signingConfigs {
        create("release") {
            storeFile = file(System.getenv("SAGRA_KEYSTORE_PATH") ?: "release.jks")
            storePassword = System.getenv("SAGRA_KEYSTORE_PASSWORD")
            keyAlias = System.getenv("SAGRA_KEY_ALIAS")
            keyPassword = System.getenv("SAGRA_KEY_PASSWORD")
        }
    }
    buildTypes {
        release {
            signingConfig = signingConfigs.getByName("release")
        }
    }
}
```

Then run:

```sh
./gradlew assembleRelease bundleRelease
```

Keep the keystore and passwords out of git.

## Local build

Requirements:

- Rust with targets: `aarch64-linux-android`, `armv7-linux-androideabi`,
  `x86_64-linux-android`, `i686-linux-android`
- `cargo-ndk` 4.1.2
- Android SDK platform 36, build-tools 36.0.0, NDK
- JDK 17

Use the build script:

- Linux/macOS: `./scripts/build-android.sh`
- Windows PowerShell: `./scripts/build-android.ps1`

Or run the steps by hand:

```sh
cargo test --manifest-path rust/Cargo.toml -p segra-core
./gradlew assembleDebug assembleRelease bundleRelease
```

The Gradle task `cargoBuild` runs `cargo ndk` for all four ABIs, builds
`libsagra_app.so`, and copies it into `app/src/main/jniLibs`.
