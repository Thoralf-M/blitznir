#!/bin/sh
# The app as a signed bundle: target/release/bundle/Blitznir.app.
# Installs nothing. The macOS privacy grants hang on the designated
# requirement: the identifier, and with a certificate its leaf.
#
#   BLITZNIR_SIGN="My Code Signing"  a certificate of yours (README): every
#                                    rebuild keeps the grants
#   unset                            ad hoc: no certificate needed, but each
#                                    rebuild asks for every grant again
set -eu
cd "$(dirname "$0")/.."

sign="${BLITZNIR_SIGN:--}"
id=dev.blitznir.app
min=13.0
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
app=target/release/bundle/Blitznir.app
plist=$app/Contents/Info.plist

# ONNX Runtime's WebGPU plugin (MIT), for the speech model on the GPU: Microsoft's wheel, a zip.
# 0.2.1 is the last one without Microsoft's telemetry in it: do not update it blindly.
gpu=target/webgpu-0.2.1/libonnxruntime_providers_webgpu.dylib
if [ ! -f "$gpu" ]; then
    mkdir -p "${gpu%/*}"
    whl=target/webgpu-0.2.1/plugin.whl
    curl -fsSL --retry 3 -o "$whl" "https://files.pythonhosted.org/packages/f2/b4/39a4acdadbad0e7a57af006b2e7c12e365f8163679f3337f21bfc2aecb61/onnxruntime_ep_webgpu-0.2.1-py3-none-macosx_14_0_universal2.whl"
    echo "3b896f121a54ca89996724abe5891fb00e7c7b9e9be6deebe37f03bad34b7df7  $whl" | shasum -a 256 -c -
    unzip -ojq "$whl" "*/${gpu##*/}" -d "${gpu%/*}"
fi

BLITZNIR_COMMIT="$(git rev-parse --short HEAD 2>/dev/null || true)" \
    cargo build --release -p blitznir
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$app/Contents/Frameworks"
cp target/release/blitznir "$app/Contents/MacOS/"
cp "$gpu" "$app/Contents/Frameworks/"
cp assets/Blitznir.icns "$app/Contents/Resources/"
# the hand-written keys (CFBundleName, LSUIElement, the microphone text), then the rest
cp crates/app/Info.plist "$plist"
while read -r key type value; do
    plutil -insert "$key" "-$type" "$value" "$plist"
done <<PLIST
CFBundleIdentifier string $id
CFBundleExecutable string blitznir
CFBundleDisplayName string Blitznir
CFBundleIconFile string Blitznir.icns
CFBundlePackageType string APPL
CFBundleInfoDictionaryVersion string 6.0
CFBundleShortVersionString string $version
CFBundleVersion string $version
LSMinimumSystemVersion string $min
NSHighResolutionCapable bool true
PLIST
plutil -lint -s "$plist"

codesign --force --deep --options runtime --entitlements crates/app/entitlements.plist \
    --sign "$sign" "$app"
codesign --verify --strict "$app"
codesign -dvv "$app" 2>&1 | grep -E '^(Identifier|Authority)='
echo "designated requirement: $(codesign -d -r- "$app" 2>&1 | sed -n 's/^designated => //p')"
