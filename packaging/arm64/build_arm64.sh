#!/usr/bin/env bash
set -euo pipefail

# Build headless (zero GTK/WebKit deps) or native GUI ARM64 binaries for Raspberry Pi 4/5 & ARM64 SBCs.
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
OUT_DIR="${OUT_DIR:-$ROOT/dist}"
mkdir -p "$OUT_DIR"

HOST_ARCH="$(uname -m)"
if [ "$HOST_ARCH" = "aarch64" ] || [ "$HOST_ARCH" = "arm64" ]; then
  echo "=== Native ARM64 Host: Building Headless + GUI Release Binaries ==="
  cargo build --release --no-default-features --manifest-path "$ROOT/siginak-app/Cargo.toml"
  cp "$ROOT/siginak-app/target/release/siginak-app" "$OUT_DIR/SIGINAK_LINUX_ARM64_HEADLESS"
  chmod +x "$OUT_DIR/SIGINAK_LINUX_ARM64_HEADLESS"
  if pkg-config --exists webkit2gtk-4.1 2>/dev/null; then
    cargo build --release --manifest-path "$ROOT/siginak-app/Cargo.toml"
    cargo build --release --manifest-path "$ROOT/acil-harita-app/Cargo.toml"
    cp "$ROOT/siginak-app/target/release/siginak-app" "$OUT_DIR/SIGINAK_LINUX_ARM64"
    cp "$ROOT/acil-harita-app/target/release/acil-harita" "$OUT_DIR/ACIL_HARITA_LINUX_ARM64"
    chmod +x "$OUT_DIR/SIGINAK_LINUX_ARM64" "$OUT_DIR/ACIL_HARITA_LINUX_ARM64"
  fi
else
  echo "=== x86_64 Cross-Compile -> aarch64-unknown-linux-gnu (Headless SBC) ==="
  command -v aarch64-linux-gnu-gcc >/dev/null || { echo "Install gcc-aarch64-linux-gnu first"; exit 1; }
  rustup target list --installed | grep -q "aarch64-unknown-linux-gnu" || { echo "Add rustup target aarch64-unknown-linux-gnu first"; exit 1; }
  cargo build --release --no-default-features --target aarch64-unknown-linux-gnu --manifest-path "$ROOT/siginak-app/Cargo.toml"
  cp "$ROOT/siginak-app/target/aarch64-unknown-linux-gnu/release/siginak-app" "$OUT_DIR/SIGINAK_LINUX_ARM64_HEADLESS"
  chmod +x "$OUT_DIR/SIGINAK_LINUX_ARM64_HEADLESS"
fi

file "$OUT_DIR/SIGINAK_LINUX_ARM64_HEADLESS" || true

