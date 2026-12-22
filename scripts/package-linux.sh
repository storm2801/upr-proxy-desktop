#!/usr/bin/env bash
# Empaqueta UPR Proxy para Linux (x86_64 o aarch64): .deb (instala en el
# sistema) y .tar.gz con install.sh para ~/.local. Se ejecuta en Ubuntu/Debian
# (CI incluido). La arquitectura se detecta con `dpkg` y `uname -m`.

set -euo pipefail

cd "$(dirname "$0")/.."
ROOT="$PWD"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
if [[ -z "$VERSION" ]]; then
    echo "no se pudo leer la versión del workspace" >&2
    exit 1
fi

DIST="$ROOT/dist"
BUILD="$ROOT/build/linux"
ICON_SMALL="$ROOT/apps/desktop/assets/app-icon-256.png"

if command -v dpkg >/dev/null 2>&1; then
    DEB_ARCH="$(dpkg --print-architecture)"
else
    case "$(uname -m)" in
        x86_64|amd64) DEB_ARCH="amd64" ;;
        aarch64|arm64) DEB_ARCH="arm64" ;;
        *)
            echo "arquitectura no soportada: $(uname -m)" >&2
            exit 1
            ;;
    esac
fi
case "$(uname -m)" in
    x86_64|amd64) TAR_ARCH="x86_64" ;;
    aarch64|arm64) TAR_ARCH="aarch64" ;;
    *)
        echo "arquitectura no soportada: $(uname -m)" >&2
        exit 1
        ;;
esac

echo "==> Versión $VERSION ($DEB_ARCH / $TAR_ARCH)"
mkdir -p "$DIST"
echo "==> Compilando"
cargo build --release --locked -p upr-proxy-desktop -p upr-proxy-cli

# --------------------------------------------------------------- .deb ---
echo "==> Creando .deb"
rm -rf "$BUILD"
DEB_ROOT="$BUILD/deb/upr-proxy-desktop_${VERSION}_${DEB_ARCH}"
mkdir -p \
    "$DEB_ROOT/DEBIAN" \
    "$DEB_ROOT/usr/bin" \
    "$DEB_ROOT/usr/lib/upr-proxy" \
    "$DEB_ROOT/usr/share/applications" \
    "$DEB_ROOT/usr/share/icons/hicolor/256x256/apps" \
    "$DEB_ROOT/usr/share/doc/upr-proxy-desktop"

install -m 755 "$ROOT/target/release/upr-proxy-desktop" "$DEB_ROOT/usr/lib/upr-proxy/upr-proxy-desktop"
install -m 755 "$ROOT/target/release/upr-proxy-cli" "$DEB_ROOT/usr/lib/upr-proxy/upr-proxy-cli"
ln -sf /usr/lib/upr-proxy/upr-proxy-desktop "$DEB_ROOT/usr/bin/upr-proxy-desktop"
ln -sf /usr/lib/upr-proxy/upr-proxy-cli "$DEB_ROOT/usr/bin/upr-proxy-cli"
install -m 644 "$ROOT/installer/linux/upr-proxy.desktop" "$DEB_ROOT/usr/share/applications/upr-proxy.desktop"
install -m 644 "$ICON_SMALL" "$DEB_ROOT/usr/share/icons/hicolor/256x256/apps/upr-proxy.png"
install -m 644 "$ROOT/README.md" "$DEB_ROOT/usr/share/doc/upr-proxy-desktop/README.md"
install -m 644 "$ROOT/LICENSE" "$DEB_ROOT/usr/share/doc/upr-proxy-desktop/copyright"

# Dependencias reales según las bibliotecas enlazadas (dpkg-shlibdeps).
DEPS="libc6, libdbus-1-3"
if command -v dpkg-shlibdeps >/dev/null 2>&1; then
    SHLIB_DIR="$BUILD/shlibdeps"
    mkdir -p "$SHLIB_DIR/debian"
    cat > "$SHLIB_DIR/debian/control" <<'EOF'
Source: upr-proxy-desktop
Section: net
Priority: optional
Maintainer: storm2801
Standards-Version: 4.6.2

Package: upr-proxy-desktop
Architecture: any
Description: Proxy local para la red de la UPR
EOF
    if OUT=$(cd "$SHLIB_DIR" && dpkg-shlibdeps -O \
        -e"$ROOT/target/release/upr-proxy-desktop" \
        -e"$ROOT/target/release/upr-proxy-cli" 2>/dev/null); then
        COMPUTED="$(printf '%s\n' "$OUT" | sed -n 's/^shlibs:Depends=//p' | head -1)"
        if [[ -n "$COMPUTED" ]]; then
            DEPS="$COMPUTED"
        fi
    else
        echo "    aviso: dpkg-shlibdeps falló; usando dependencias base" >&2
    fi
fi

SIZE="$(du -sk "$DEB_ROOT/usr" | cut -f1)"
cat > "$DEB_ROOT/DEBIAN/control" <<EOF
Package: upr-proxy-desktop
Version: $VERSION
Section: net
Priority: optional
Architecture: $DEB_ARCH
Maintainer: storm2801 <https://github.com/storm2801>
Homepage: https://github.com/storm2801/upr-proxy-desktop
Installed-Size: $SIZE
Depends: $DEPS
Description: Proxy local para la red de la Universidad de Pinar del Río (UPR)
 Aplicación de escritorio con proxy local HTTP CONNECT/SOCKS5, autenticación
 contra el proxy de la UPR, auto-login del portal cautivo, bandeja del sistema
 y activación/restauración del proxy del sistema.
EOF

cat > "$DEB_ROOT/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
exit 0
EOF
cp "$DEB_ROOT/DEBIAN/postinst" "$DEB_ROOT/DEBIAN/postrm"
chmod 755 "$DEB_ROOT/DEBIAN/postinst" "$DEB_ROOT/DEBIAN/postrm"

DEB="$DIST/upr-proxy-desktop_${VERSION}_${DEB_ARCH}.deb"
if command -v dpkg-deb >/dev/null 2>&1; then
    rm -f "$DEB"
    dpkg-deb --build --root-owner-group "$DEB_ROOT" "$DEB"
    echo "==> DEB: $DEB"
else
    echo "aviso: dpkg-deb no está instalado; se omite el .deb" >&2
fi

# ------------------------------------------------------------- .tar.gz ---
echo "==> Creando .tar.gz con install.sh"
TAR_ROOT="$BUILD/tar/upr-proxy-desktop-linux-${TAR_ARCH}"
mkdir -p \
    "$TAR_ROOT/bin" \
    "$TAR_ROOT/share/applications" \
    "$TAR_ROOT/share/icons/hicolor/256x256/apps"
install -m 755 "$ROOT/target/release/upr-proxy-desktop" "$TAR_ROOT/bin/upr-proxy-desktop"
install -m 755 "$ROOT/target/release/upr-proxy-cli" "$TAR_ROOT/bin/upr-proxy-cli"
install -m 755 "$ROOT/installer/linux/install.sh" "$TAR_ROOT/install.sh"
install -m 644 "$ROOT/installer/linux/upr-proxy.desktop.in" "$TAR_ROOT/share/applications/upr-proxy.desktop.in"
install -m 644 "$ICON_SMALL" "$TAR_ROOT/share/icons/hicolor/256x256/apps/upr-proxy.png"
install -m 644 "$ROOT/README.md" "$TAR_ROOT/README.md"
install -m 644 "$ROOT/LICENSE" "$TAR_ROOT/LICENSE"

TAR="$DIST/upr-proxy-desktop-linux-${TAR_ARCH}.tar.gz"
rm -f "$TAR"
tar -czf "$TAR" -C "$BUILD/tar" "upr-proxy-desktop-linux-${TAR_ARCH}"
echo "==> TAR: $TAR"

rm -rf "$BUILD"
ls -lh "$DIST"/*.deb "$TAR" 2>/dev/null || ls -lh "$TAR"
