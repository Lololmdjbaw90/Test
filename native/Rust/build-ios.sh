#!/bin/bash
set -euo pipefail

export PATH="$HOME/.cargo/bin:$PATH"
cd "$SRCROOT"
export CARGO_TARGET_DIR="$PROJECT_TEMP_DIR/sugerly-rust"
profile=debug
args=(--locked)
if [[ "$CONFIGURATION" != Debug ]]; then
    profile=release
    args+=(--release)
fi

archives=()
for arch in $ARCHS; do
    case "$PLATFORM_NAME:$arch" in
        iphoneos:arm64) target=aarch64-apple-ios ;;
        iphonesimulator:arm64) target=aarch64-apple-ios-sim ;;
        iphonesimulator:x86_64) target=x86_64-apple-ios ;;
        *) echo "error: Unsupported Rust target $PLATFORM_NAME:$arch"; exit 1 ;;
    esac
    if ! rustup target list --installed | grep -Fxq "$target"; then
        rustup target add "$target"
    fi
    cargo build --target "$target" "${args[@]}"
    archives+=("$CARGO_TARGET_DIR/$target/$profile/libsugerly_core.a")
done
mkdir -p "$DERIVED_FILE_DIR/rust"
xcrun lipo -create "${archives[@]}" -output "$DERIVED_FILE_DIR/rust/libsugerly_core.a"
