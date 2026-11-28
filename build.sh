#!/usr/bin/env bash
# Build Vigil for Ubuntu (x86_64 or native arch).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$SCRIPT_DIR"

echo "=== Building Vigil Ubuntu ==="

# Check Rust.
if ! command -v cargo &>/dev/null; then
  echo "ERROR: Rust not found. Install from https://rustup.rs"
  exit 1
fi

RUST_VERSION=$(rustc --version | awk '{print $2}')
echo "Rust: $RUST_VERSION"
echo "Target: $(rustc -vV | grep host | awk '{print $2}')"
echo ""

# Build release binary.
cargo build --release

BINARY="target/release/vigil"
if [[ -f "$BINARY" ]]; then
  SIZE=$(du -sh "$BINARY" | cut -f1)
  echo ""
  echo "✓ Build complete: ${BINARY} (${SIZE})"
  echo ""
  echo "Install: sudo ./install.sh"
else
  echo "ERROR: build succeeded but binary not found at ${BINARY}"
  exit 1
fi
