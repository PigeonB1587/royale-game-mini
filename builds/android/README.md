# Android builds

Run `./builds/android/tools/build-android.sh` from the repository root. The script builds separate signed release APKs for `aarch64-linux-android` (arm64-v8a) and `x86_64-linux-android`, taking the app version from `Cargo.toml`.

Requires `cargo-apk` 0.10.0, both Rust targets, a JDK, Python 3.11+ with Pillow, and Android platforms `android-29` and `android-35`, Build Tools `35.0.0` and NDK `27.2.12479018`. The script defaults to `~/Android/Sdk` or uses `ANDROID_HOME`/`ANDROID_SDK_ROOT`. The required launcher icon is `raw-unity-project/ExportedProject/Assets/Resources/ui/mac-icon-1024.png`. The Java bootstrap includes a platform-only `InputBox` implementation and needs no AndroidX, Material or Kotlin runtime.

Android 10 (API 29) is the minimum SDK. The Java launcher connects Miniquad to the Activity lifecycle and requests landscape, immersive fullscreen and cutout layout. System gestures can still reveal the bars temporarily.

APK outputs are written to `builds/android/artifacts/` only after both ABI builds pass signature, alignment and byte-for-byte resource checks. Cargo's cache, staged resources and Java dependencies are isolated under `builds/android/`. Use `adb install -r <APK>` with the APK matching `adb shell getprop ro.product.cpu.abilist`, then open Royale Game Mini.

The APK includes `assets/` and `DLC/mobile-legacy/`, not local projects or the standalone DLC import ZIP. First launch expands the resources into app-private storage on a worker thread; allow extra space for the extracted files. Later launches reuse the extracted assets; updates refresh base assets without replacing existing projects, settings or DLC.

The release build uses the local development keystore at `builds/android/tools/release.keystore`. Replace it and the signing configuration before distributing the APK publicly.
