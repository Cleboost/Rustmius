#!/bin/sh
# Builds the Rust library for arm64 phones and generates the Kotlin bindings.
# Needs ANDROID_HOME, the NDK below and: rustup target add aarch64-linux-android
# For the emulator on a PC: ABI=x86_64 (and the x86_64-linux-android target). Debug APKs only.
# On Windows, run it from Git Bash.
set -eu
cd "$(dirname "$0")/.."
ABI=${ABI:-arm64-v8a}
case "$ABI" in
    arm64-v8a) target=aarch64-linux-android ;;
    x86_64) target=x86_64-linux-android ;;
    *) echo "Unsupported ABI: $ABI" >&2; exit 1 ;;
esac
sdk=$ANDROID_HOME
cmd=
exe=
case "$(uname -s)" in
    MINGW* | MSYS*) sdk=$(cygpath -m "$sdk"); cmd=.cmd; exe=.exe ;;
esac
bin=$(echo "$sdk"/ndk/30.0.16248370/toolchains/llvm/prebuilt/*/bin)
env=$(echo "$target" | tr - _)
export "CC_$env=$bin/${target}30-clang$cmd"
export "AR_$env=$bin/llvm-ar$exe"
export "CARGO_TARGET_$(echo "$env" | tr a-z A-Z)_LINKER=$bin/${target}30-clang$cmd"
cargo build -p rustmius-mobile --lib --target "$target" --profile "${PROFILE:-mobile}"
lib=target/$target/${PROFILE:-mobile}/librustmius_mobile.so
mkdir -p "android/app/src/main/jniLibs/$ABI"
cp "$lib" "android/app/src/main/jniLibs/$ABI/"
cargo run -q -p rustmius-mobile --features bindgen --bin uniffi-bindgen -- \
    generate "$lib" --language kotlin --no-format --out-dir android/app/src/main/java
