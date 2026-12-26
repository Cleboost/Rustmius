# Rustmius for Android (experimental)

A Kotlin and Compose interface over the same Rust code as the desktop app. It needs Android 14 or
later on an arm64 phone.

It has hosts, passwords and keys, a terminal with Esc / Tab / Ctrl / Alt / arrow keys, snippets,
jump hosts, background sessions and encrypted Gist sync. It does not yet have SFTP, tunnels or text
selection in the terminal.

## Security

- The vault is encrypted with a key kept in Android Keystore, and is excluded from backups.
- Opening the app needs a fingerprint or the screen lock, again after one minute in the background.
  This protects the interface; the Keystore key itself only requires the phone to be unlocked.
- For sync, use a GitHub token made only for this phone, with only the `gist` permission. If you lose
  the phone, revoke that token, then change the passwords and keys it held.
- Release builds block screenshots. Debug builds do not, so do not use them with real servers for long.

## Build

Needs JDK 17, Gradle 9.6.1, Rust, Android SDK platform 37.1 and NDK 30.0.16248370.

```bash
rustup target add aarch64-linux-android
export ANDROID_HOME=~/Android/Sdk
./android/build-rust.sh
cd android && gradle :app:assembleDebug
adb install app/build/outputs/apk/debug/app-debug.apk
```

On an ARM Linux computer, the `aapt2` and NDK that Google publishes are x86-64 programs and need an
emulator such as box64 or QEMU. Pass a wrapper with `-Pandroid.aapt2FromMavenOverride=<path>`.
