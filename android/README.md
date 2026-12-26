# Rustmius for Android (experimental)

A Kotlin and Compose interface over the same Rust code as the desktop app. It needs Android 14 or
later on an arm64 phone.

It has hosts, passwords and keys, a terminal with Esc / Tab / Ctrl / Alt / arrow keys and text
selection, SFTP, tunnels, snippets, jump hosts, background sessions and encrypted Gist sync.

Settings has a light and a dark theme, optional wallpaper colours (Material You) and the same 24
terminal themes as the desktop app. Hosts show the logo of their system after the first connection.

In the terminal:

- Slide to scroll. In tmux, vim or less, the program receives it as its own scrolling.
- Press, hold and slide to send arrow keys.
- Press, hold and release to select a word; slide to extend it, then tap Copy.

Settings can import the file made by [`tools/termius`](../tools/termius/README.md) or a CSV. Android
does not let an app read the data of another one, so it cannot be taken from the Termius app.

## Security

- The vault is encrypted with a key kept in Android Keystore, and is excluded from backups.
- Opening the app needs a fingerprint or the screen lock, again after one minute in the background.
  This protects the interface; the Keystore key itself only requires the phone to be unlocked.
- For sync, use a GitHub token made only for this phone, with only the `gist` permission. If you lose
  the phone, revoke that token, then change the passwords and keys it held.
- Release builds block screenshots. Debug builds do not, so do not use them with real servers for long.

## Build

Needs JDK 17, Rust, Android SDK platform 37.1 and NDK 30.0.16248370.

```bash
rustup target add aarch64-linux-android
export ANDROID_HOME=~/Android/Sdk
./android/build-rust.sh
cd android && ./gradlew :app:assembleDebug
adb install app/build/outputs/apk/debug/app-debug.apk
```

On an ARM Linux computer, the `aapt2` and NDK that Google publishes are x86-64 programs and need an
emulator such as box64 or QEMU. Pass a wrapper with `-Pandroid.aapt2FromMavenOverride=<path>`.

On macOS, the SDK is usually in `~/Library/Android/sdk`.

On Windows, run the same commands from Git Bash, with `ANDROID_HOME=$LOCALAPPDATA/Android/Sdk` and
`JAVA_HOME` pointing to JDK 17.

To use the emulator on a PC, also run `rustup target add x86_64-linux-android` and
`ABI=x86_64 ./android/build-rust.sh`. Only debug APKs include that library.

## Icons

`res/font/icons.ttf` is a subset of `assets/fonts/tabler-icons.ttf` with only the glyphs listed in
`Glyphs.kt`. To add one, add its code there and rebuild the subset with fontTools:
`pyftsubset assets/fonts/tabler-icons.ttf --unicodes=<codes> --output-file=<icons.ttf>`.
The `os_*.webp` logos are rendered from `assets/icons/os`.
