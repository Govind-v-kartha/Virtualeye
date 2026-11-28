#!/usr/bin/env bash
# Vigil Ubuntu install script.
# Must be run as root on Ubuntu 20.04+.
set -euo pipefail

BINARY_NAME="vigil"
INSTALL_DIR="/usr/local/bin"
DATA_DIR="/var/lib/vigil"
LOG_DIR="/var/log/vigil"
UNIT_FILE="/etc/systemd/system/vigil.service"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"

echo "=== Vigil Ubuntu Installer ==="

# Check root.
if [[ $EUID -ne 0 ]]; then
  echo "ERROR: Run as root (sudo ./install.sh)."
  exit 1
fi

# Check binary.
BINARY="${SCRIPT_DIR}/${BINARY_NAME}"
if [[ ! -f "$BINARY" ]]; then
  BINARY="${SCRIPT_DIR}/target/release/${BINARY_NAME}"
fi
if [[ ! -f "$BINARY" ]]; then
  echo "ERROR: Binary not found. Run ./build.sh first."
  exit 1
fi

# Stop running service if active so the binary can be replaced cleanly.
if systemctl is-active --quiet vigil; then
  systemctl stop vigil
  echo "✓ Stopped running vigil service"
fi

# Create directories.
mkdir -p "$DATA_DIR" "$LOG_DIR"
chmod 700 "$DATA_DIR" "$LOG_DIR"

# Install binary (install -m 755 unlinks before writing to avoid ETXTBSY).
install -m 755 "$BINARY" "${INSTALL_DIR}/${BINARY_NAME}"
echo "✓ Binary installed to ${INSTALL_DIR}/${BINARY_NAME}"

# Install systemd unit.
cp "${SCRIPT_DIR}/vigil.service" "$UNIT_FILE"
echo "✓ Systemd unit installed"

# Reload systemd.
systemctl daemon-reload
systemctl enable vigil
echo "✓ Service enabled"

echo ""
echo "Run setup first (if not already done):"
echo "  vigil setup"
echo ""
echo "Then start the service:"
echo "  systemctl start vigil"
echo "  systemctl status vigil"
