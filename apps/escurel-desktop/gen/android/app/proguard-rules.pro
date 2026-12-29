# Add project specific ProGuard rules here.
# You can control the set of applied configuration files using the
# proguardFiles setting in build.gradle.
#
# For more details, see
#   http://developer.android.com/guide/developing/tools/proguard.html

# ML Kit & Firebase component discovery (required for tauri-plugin-barcode-scanner).
# Without these rules R8 strips CommonComponentRegistrar / SharedPrefManager, causing
# MlKitContext.get(SharedPrefManager.class) to return null -> NPE in zzkx.<init>.
-keep class com.google.mlkit.** { *; }
-keep class com.google.android.gms.internal.mlkit_vision_barcode.** { *; }
-keep class com.google.android.gms.internal.mlkit_vision_common.** { *; }
-keep class com.google.android.gms.internal.mlkit_common.** { *; }
-keep class com.google.android.gms.vision.** { *; }
-keep class com.google.firebase.components.** { *; }
-keep interface com.google.firebase.components.ComponentRegistrar
-keep class * implements com.google.firebase.components.ComponentRegistrar { *; }
-keep class androidx.camera.** { *; }
-keep class app.tauri.barcodescanner.** { *; }
-dontwarn com.google.mlkit.**
-dontwarn com.google.android.gms.**
