# ProGuard rules for the TetraMesh Android app.

# Keep the JNI bridge class and members: the native symbols are named
# `Java_com_romainlabs_tetramesh_TetraMeshBridge_*` (Section 21.3) and the JNI
# loader resolves them by this exact name.
-keep class com.romainlabs.tetramesh.TetraMeshBridge { *; }
-keepclasseswithmembernames class * {
    native <methods>;
}

# kotlinx.serialization.
-keepattributes *Annotation*, InnerClasses
-dontnote kotlinx.serialization.**
-keepclassmembers class kotlinx.serialization.json.** {
    *** Companion;
}

# Shizuku.
-keep class rikka.shizuku.** { *; }
