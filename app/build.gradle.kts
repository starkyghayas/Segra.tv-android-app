plugins {
    id("com.android.application")
}

val appAbis = listOf("arm64-v8a", "armeabi-v7a", "x86_64", "x86")

android {
    namespace = "tv.sagra.android"
    compileSdk = 36
    buildToolsVersion = "36.0.0"

    defaultConfig {
        applicationId = "tv.sagra.android"
        minSdk = 26
        targetSdk = 36
        versionCode = 1
        versionName = "1.0.0"
        ndk {
            abiFilters += appAbis
        }
    }

    splits {
        abi {
            isEnable = true
            reset()
            include(*appAbis.toTypedArray())
            isUniversalApk = true
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    implementation("androidx.media3:media3-exoplayer:1.5.1")
    implementation("androidx.media3:media3-ui:1.5.1")
}

// Build the native Rust library (Slint UI) for each Android ABI and copy the
// .so files into jniLibs so Gradle can package them into the APK.
val cargoBuild by tasks.registering(Exec::class) {
    group = "build"
    description = "Builds the Rust native library (libsagra_app.so) for Android"
    workingDir = rootProject.file("rust")
    commandLine(
        buildList {
            add("cargo")
            add("ndk")
            appAbis.forEach { add("--target=$it") }
            add("--platform")
            add("26")
            add("-o")
            add("../app/src/main/jniLibs")
            add("build")
            add("--release")
            add("--lib")
            add("-p")
            add("sagra-app")
        }
    )
    doFirst {
        val jniLibs = rootProject.file("app/src/main/jniLibs")
        if (jniLibs.exists()) {
            jniLibs.deleteRecursively()
        }
    }
}

tasks.named("preBuild") {
    dependsOn(cargoBuild)
}
