#!/usr/bin/env bash
# Vigil Ubuntu uninstall script.
set -euo pipefail

INSTALL_DIR="/usr/local/bin"
UNIT_FILE="/etc/systemd/system/vigil.service"

echo "=== Vigil Ubuntu Uninstaller ==="

if [[ $EUID -ne 0 ]]; then
  echo "ERROR: Run as root (sudo ./uninstall.sh)."
  exit 1
fi

# Stop and disable service.
if systemctl is-active --quiet vigil 2>/dev/null; then
  systemctl stop vigil
  echo "✓ Service stopped"
fi
if systemctl is-enabled --quiet vigil 2>/dev/null; then
  systemctl disable vigil
  echo "✓ Service disabled"
fi

# Remove files.
rm -f "${INSTALL_DIR}/vigil"
rm -f "$UNIT_FILE"
systemctl daemon-reload
echo "✓ Files removed"

echo ""
echo "Data in /var/lib/vigil and /var/log/vigil was NOT deleted."
echo "Remove manually if no longer needed:"
echo "  rm -rf /var/lib/vigil /var/log/vigil"
