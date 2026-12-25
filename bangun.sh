#!/usr/bin/env bash
# Bangun "dist/Ark Race Monitor.app" untuk Mac Apple Silicon, lengkap dengan penerimanya.
# Perlu Rust, Xcode Command Line Tools dan CMake 3.22 atau lebih baru.
set -euo pipefail
cd "$(dirname "$0")"
[[ $(uname -sm) = "Darwin arm64" ]] || { echo "Paket ini hanya untuk Mac Apple Silicon. Di sistem lain pakai cargo run --release." >&2; exit 1; }
receiver/bangun.sh
goggles/bangun.sh
cargo build --release --locked
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app="dist/Ark Race Monitor.app"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
in=$tmp/app/Contents
mkdir -p "$in/MacOS" "$in/Resources/Lisensi"
cp "${CARGO_TARGET_DIR:-target}/release/ark-race-monitor" receiver/keluaran/ark-rx goggles/keluaran/ark-goggles "$in/MacOS/"
cp design/ikon/Ark.icns receiver/keluaran/BTFL_000.bmp "$in/Resources/"
cp LICENSE "$in/Resources/Lisensi/ark-race-monitor.txt"
cp receiver/LICENSE "$in/Resources/Lisensi/ark-rx-GPL-2.0.txt"
cp receiver/README.md "$in/Resources/Lisensi/ark-rx-asal-kode.md"
cp receiver/LISENSI-FONT.txt "$in/Resources/Lisensi/font-OSD.txt"
cp design/huruf/OFL.txt "$in/Resources/Lisensi/huruf-IBM-Plex.txt"
cp "$(sed -n 's/^SUMBER:PATH=//p' receiver/build/CMakeCache.txt)/libusb/COPYING" "$in/Resources/Lisensi/libusb-LGPL-2.1.txt"
cp goggles/ffmpeg/COPYING.LGPLv2.1 "$in/Resources/Lisensi/ffmpeg-LGPL-2.1.txt"
for manifest in Cargo.toml goggles/Cargo.toml; do
  cargo tree --manifest-path "$manifest" --locked -e normal --prefix none --format '{p}  {l}  {r}'
done | sed 's# (/[^)]*)##; s/ (\*)$//' | sort -u >"$in/Resources/Lisensi/pustaka-rust.txt"
cat >"$in/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
<key>CFBundleExecutable</key><string>ark-race-monitor</string>
<key>CFBundleName</key><string>Ark Race Monitor</string>
<key>CFBundleIdentifier</key><string>com.arkana.race-monitor</string>
<key>CFBundleIconFile</key><string>Ark.icns</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleDevelopmentRegion</key><string>en</string>
<key>CFBundleLocalizations</key><array><string>en</string><string>id</string></array>
<key>LSMinimumSystemVersion</key><string>13.3</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSAppSleepDisabled</key><true/>
<key>NSLocalNetworkUsageDescription</key><string>Finds DJI goggles with TWGlass on this network when you press Sync goggles.</string>
<key>NSHumanReadableCopyright</key><string>Powered by Arkana &amp; Throttle Warriors</string>
</dict>
</plist>
PLIST
plutil -lint -s "$in/Info.plist"
codesign --force --sign - "$in/MacOS/ark-rx"
codesign --force --sign - "$in/MacOS/ark-goggles"
codesign --force --sign - "$tmp/app"
codesign --verify --strict "$tmp/app"
mkdir -p dist
if [[ -e $app ]]; then rm -r "$app"; fi
mv "$tmp/app" "$app"
echo "$PWD/$app"
