# Segra TV - Android

Android app that brings [segra.tv](https://segra.tv/) to Android. It loads the full Segra web experience, including clips, profiles, comments and uploads, inside a native WebView wrapper.

## Build

The project builds in the cloud via GitHub Actions. Push to `main` and the workflow `Build Android` produces a debug APK as an artifact.

To build locally:
```
./gradlew assembleDebug
```

## Features
- Full segra.tv experience (clips, games, profiles, comments, uploads)
- Back-button navigation
- Pull-to-refresh
- File upload support
- Deep links for segra.tv URLs
- External links open in the browser
