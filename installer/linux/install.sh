#!/usr/bin/env bash
# Instala UPR Proxy en ~/.local sin privilegios de administrador.
#
# Uso: ./install.sh
#      PREFIX=/otra/ruta ./install.sh
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"

mkdir -p \
    "$PREFIX/bin" \
    "$PREFIX/share/applications" \
    "$PREFIX/share/icons/hicolor/256x256/apps"

install -m 755 "$HERE/bin/upr-proxy-desktop" "$PREFIX/bin/upr-proxy-desktop"
install -m 755 "$HERE/bin/upr-proxy-cli" "$PREFIX/bin/upr-proxy-cli"
install -m 644 "$HERE/share/icons/hicolor/256x256/apps/upr-proxy.png" \
    "$PREFIX/share/icons/hicolor/256x256/apps/upr-proxy.png"

EXEC_PATH="$PREFIX/bin/upr-proxy-desktop"
# Escapa los caracteres especiales de `sed` para prefijos con &, | o \.
EXEC_SED="$(printf '%s' "$EXEC_PATH" | sed -e 's/[&|\\]/\\&/g')"
sed "s|@EXEC@|$EXEC_SED|g" \
    "$HERE/share/applications/upr-proxy.desktop.in" \
    > "$PREFIX/share/applications/upr-proxy.desktop"
chmod 644 "$PREFIX/share/applications/upr-proxy.desktop"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q "$PREFIX/share/applications" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t -f "$PREFIX/share/icons/hicolor" >/dev/null 2>&1 || true
fi

echo "UPR Proxy instalado en $PREFIX."
echo "Búscalo en el menú de aplicaciones o ejecuta: $PREFIX/bin/upr-proxy-desktop"
if [[ ":$PATH:" != *":$PREFIX/bin:"* ]]; then
    echo "La CLI queda en $PREFIX/bin/upr-proxy-cli; añade esa carpeta al PATH para usarla por nombre."
fi
