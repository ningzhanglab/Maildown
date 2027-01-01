#!/bin/bash
# Build the Mac app on Linux, without an Apple SDK.
# Needs: rustup target add aarch64-apple-darwin; clang, llvm-ar and ld64.lld (LLVM 18);
# and rcodesign (https://github.com/indygreg/apple-platform-rs). Override the tool
# names with CLANG, LLVM_AR, LD64 and RCODESIGN.
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=14.0
export CC_aarch64_apple_darwin="${CLANG:-clang-18}" AR_aarch64_apple_darwin="${LLVM_AR:-llvm-ar-18}"
export LD64="${LD64:-/usr/lib/llvm-18/bin/ld64.lld}"
export CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER="$PWD/scripts/cross/link.py"
python3 scripts/cross/stubs.py
cargo build --release --locked --target aarch64-apple-darwin
scripts/bundle.sh target/aarch64-apple-darwin/release/maildown
"${RCODESIGN:-rcodesign}" sign dist/Maildown.app
echo "Built dist/Maildown.app"
