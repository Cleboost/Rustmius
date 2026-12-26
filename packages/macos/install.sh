#!/bin/bash
# Builds Rustmius on this Mac and installs it as an app. Usage: packages/macos/install.sh [folder]
# Set RUSTMIUS_BIN to package an already built binary instead of compiling.
# Needs the Xcode command line tools (xcode-select --install) and Rust (https://rustup.rs).
set -euo pipefail
cd "$(dirname "$0")/../.."
dest="${1:-/Applications}"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)

bin="${RUSTMIUS_BIN:-}"
if [ -z "$bin" ]; then
    cargo build --release --locked
    bin="${CARGO_TARGET_DIR:-target}/release/rustmius"
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app="$work/Rustmius.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$work/icon.iconset"
install -m 755 "$bin" "$app/Contents/MacOS/rustmius"
for size in 16 32 128 256; do
    sips -z $size $size packages/rustmius.png --out "$work/icon.iconset/icon_${size}x${size}.png" >/dev/null
    double=$((size * 2))
    sips -z $double $double packages/rustmius.png --out "$work/icon.iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$work/icon.iconset" -o "$app/Contents/Resources/rustmius.icns"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>Rustmius</string>
    <key>CFBundleIdentifier</key><string>org.rustmius.Rustmius</string>
    <key>CFBundleExecutable</key><string>rustmius</string>
    <key>CFBundleIconFile</key><string>rustmius</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSLocalNetworkUsageDescription</key><string>Rustmius connects to SSH servers on your network.</string>
</dict>
</plist>
PLIST
# Signed only for this Mac; an app to give to others needs an Apple Developer certificate.
codesign --force --sign - "$app"

mkdir -p "$dest"
# Swap only once the new copy is complete, so a failure leaves the installed app alone.
rm -rf "$dest/.Rustmius.app.new"
ditto "$app" "$dest/.Rustmius.app.new"
rm -rf "$dest/Rustmius.app"
mv "$dest/.Rustmius.app.new" "$dest/Rustmius.app"
echo "Installed $dest/Rustmius.app"
