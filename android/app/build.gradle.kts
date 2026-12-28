plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

val abisProp = (project.findProperty("tinyvoice.abis") as String?) ?: "arm64-v8a"
val abiList = abisProp.split(",").map { it.trim() }.filter { it.isNotEmpty() }

android {
    namespace = "dev.shadCT.tinyvoice"
    compileSdk = 35
    ndkVersion = "28.2.13676358"

    defaultConfig {
        applicationId = "dev.shadCT.tinyvoice"
        minSdk = 29
        targetSdk = 35
        versionCode = 2
        versionName = "0.1.6"

        ndk {
            abiFilters += abiList
        }

        externalNativeBuild {
            cmake {
                arguments += listOf("-DANDROID_STL=none")
            }
        }
    }

    buildTypes {
        debug {
            isMinifyEnabled = false
        }
        release {
            isMinifyEnabled = false
            // Sign locally outside the repo when distributing a release APK.
        }
    }

    externalNativeBuild {
        cmake {
            path = file("src/main/cpp/CMakeLists.txt")
            version = "3.22.1"
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    packaging {
        jniLibs {
            useLegacyPackaging = false
        }
    }
}
