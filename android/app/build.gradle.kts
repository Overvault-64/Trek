plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
    id("org.jetbrains.kotlin.plugin.serialization")
    // Screens drawn to pictures on the JVM, from the demo, with no emulator: see README.md.
    id("io.github.takahirom.roborazzi")
}

android {
    namespace = "dev.trek.mobile"
    compileSdk = 35

    defaultConfig {
        applicationId = "dev.trek.mobile"
        minSdk = 29
        targetSdk = 35
        versionCode = 1
        versionName = "0.1.0"
    }

    // Where Send feedback goes: a project key, which can only add events. Without one the report is
    // copied instead. A debug build has none, whatever the shell has, unless TREK_POSTHOG_IN_DEBUG=1.
    fun com.android.build.api.dsl.ApplicationBuildType.feedbackTo(on: Boolean) {
        for (name in listOf("KEY", "HOST")) {
            val value = if (on) providers.environmentVariable("TREK_POSTHOG_$name").orNull.orEmpty() else ""
            buildConfigField("String", "POSTHOG_$name", "\"${value.filter { it.isLetterOrDigit() || it in "_-.:/" }}\"")
        }
    }

    buildTypes {
        debug {
            applicationIdSuffix = ".debug"
            feedbackTo(providers.environmentVariable("TREK_POSTHOG_IN_DEBUG").orNull == "1")
        }
        release {
            feedbackTo(true)
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions {
        jvmTarget = "17"
    }
    buildFeatures {
        compose = true
        buildConfig = true
    }
    testOptions {
        unitTests.isReturnDefaultValues = true
        // The fonts, icons and strings, for the screens drawn in tests.
        unitTests.isIncludeAndroidResources = true
        unitTests.all { it.systemProperty("robolectric.graphicsMode", "NATIVE") }
    }
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2025.05.01")
    implementation(composeBom)
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-extended")
    implementation("androidx.compose.ui:ui-tooling-preview")
    debugImplementation("androidx.compose.ui:ui-tooling")

    implementation("androidx.core:core-ktx:1.16.0")
    implementation("androidx.activity:activity-compose:1.10.1")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.9.1")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.9.1")
    implementation("androidx.lifecycle:lifecycle-process:2.9.1")
    implementation("androidx.biometric:biometric:1.1.0")
    // Biometric alone brings fragment 1.2.5, which refuses the request codes activity 1.10 hands
    // out (the camera permission prompt crashed on a fresh install).
    implementation("androidx.fragment:fragment-ktx:1.8.8")

    implementation("com.squareup.okhttp3:okhttp:4.12.0")
    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.8.1")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")

    // The QR scanner: CameraX for frames, ZXing to read them. No Google Play services.
    implementation("androidx.camera:camera-camera2:1.4.2")
    implementation("androidx.camera:camera-lifecycle:1.4.2")
    implementation("androidx.camera:camera-view:1.4.2")
    implementation("com.google.zxing:core:3.5.3")

    // QuickJS, to run the web's reader of visualization blocks (resources/viz-read.js). The newest
    // built with this Kotlin.
    implementation("io.github.dokar3:quickjs-kt-android:1.0.0-alpha13")

    testImplementation("junit:junit:4.13.2")
    testImplementation("org.jetbrains.kotlinx:kotlinx-coroutines-test:1.10.2")
    // A real TLS WebSocket server with a self-signed certificate, for the pinning tests.
    testImplementation("com.squareup.okhttp3:mockwebserver:4.12.0")
    testImplementation("com.squareup.okhttp3:okhttp-tls:4.12.0")
    // Screens drawn on the JVM: Robolectric runs Compose, Roborazzi saves each as a picture.
    testImplementation("org.robolectric:robolectric:4.15.1")
    testImplementation("io.github.takahirom.roborazzi:roborazzi:1.50.0")
    testImplementation("io.github.takahirom.roborazzi:roborazzi-compose:1.50.0")
    testImplementation("io.github.takahirom.roborazzi:roborazzi-junit-rule:1.50.0")
    testImplementation("androidx.compose.ui:ui-test-junit4")
    debugImplementation("androidx.compose.ui:ui-test-manifest")
}

// Unit tests run on the computer, so they need QuickJS built for it.
configurations.matching { it.name.endsWith("UnitTestRuntimeClasspath") }.configureEach {
    resolutionStrategy.dependencySubstitution {
        substitute(module("io.github.dokar3:quickjs-kt-android"))
            .using(module("io.github.dokar3:quickjs-kt-jvm:1.0.0-alpha13"))
    }
}
