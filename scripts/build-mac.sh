#!/bin/bash
# Build on a Mac with Apple silicon. Needs Rust and the Xcode Command Line Tools.
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=14.0
cargo build --release --locked --target aarch64-apple-darwin
scripts/bundle.sh target/aarch64-apple-darwin/release/maildown
codesign --force --sign - dist/Maildown.app
echo "Built dist/Maildown.app"
