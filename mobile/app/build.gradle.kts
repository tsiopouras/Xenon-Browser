plugins {
    id("com.android.application") version "8.7.3"
    id("org.jetbrains.kotlin.android") version "2.0.21"
}

android {
    namespace = "app.xenon"
    compileSdk = 35
    defaultConfig {
        applicationId = "app.xenon.browser"
        minSdk = 26
        targetSdk = 35
        versionCode = 4
        versionName = "0.3.0"
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard.pro")
        }
    }
    // Arti is a program of its own, and Android only runs programs that were unpacked at installation.
    packaging { jniLibs { useLegacyPackaging = true } }
    compileOptions { sourceCompatibility = JavaVersion.VERSION_17; targetCompatibility = JavaVersion.VERSION_17 }
    kotlinOptions { jvmTarget = "17" }
}

dependencies {
    implementation("androidx.webkit:webkit:1.12.1")
    implementation("androidx.core:core:1.15.0")
}

// The desktop's filter lists and reader mode, not copies of them in the repository.
val shared by tasks.registering(Copy::class) {
    from("../../lists") { into("lists") }
    from("../../xenon/pages") { include("Readability.js", "reader.js", "listen.js", "inject-fp.js", "tab-name.js", "referrer.js") }
    into("src/main/assets/shared")
}
tasks.named("preBuild") { dependsOn(shared) }
