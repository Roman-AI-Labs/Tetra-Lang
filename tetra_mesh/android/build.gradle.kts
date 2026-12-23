// Root build file — declares plugin versions once (Section 40.1).
//
// Toolchain: Gradle 8.x + AGP 8.x, Kotlin 1.9+, Jetpack Compose.
plugins {
    id("com.android.application") version "8.7.3" apply false
    id("org.jetbrains.kotlin.android") version "1.9.25" apply false
    id("org.jetbrains.kotlin.plugin.serialization") version "1.9.25" apply false
    // Hilt — compile-time dependency injection (Section 21.2).
    id("com.google.dagger.hilt.android") version "2.52" apply false
}
