#!/bin/sh
# Builds the Rust library for arm64 phones and generates its Kotlin bindings.
# Needs ANDROID_HOME, the NDK below and: rustup target add aarch64-linux-android
set -eu
cd "$(dirname "$0")/.."
bin=$(echo "$ANDROID_HOME"/ndk/30.0.16248370/toolchains/llvm/prebuilt/*/bin)
export CC_aarch64_linux_android="$bin/aarch64-linux-android30-clang"
export AR_aarch64_linux_android="$bin/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CC_aarch64_linux_android"
cargo build -p rustmius-mobile --lib --target aarch64-linux-android --profile "${PROFILE:-mobile}"
lib=target/aarch64-linux-android/${PROFILE:-mobile}/librustmius_mobile.so
mkdir -p android/app/src/main/jniLibs/arm64-v8a
cp "$lib" android/app/src/main/jniLibs/arm64-v8a/
cargo run -q -p rustmius-mobile --features bindgen --bin uniffi-bindgen -- \
    generate "$lib" --language kotlin --no-format --out-dir android/app/src/main/java
