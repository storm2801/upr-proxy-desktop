#!/usr/bin/env bash
# Construye "UPR Proxy.app" universal, la firma ad-hoc y genera ZIP y DMG.
#
# Uso:
#   scripts/bundle-macos.sh            # universal si los targets están disponibles
#   scripts/bundle-macos.sh --native   # solo la arquitectura del equipo
#
# Resultado en dist/:
#   UPR Proxy.app
#   UPR-Proxy-<versión>-macos.zip
#   UPR-Proxy-<versión>-macos.dmg (si hdiutil está disponible)

set -euo pipefail

cd "$(dirname "$0")/.."
ROOT="$PWD"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
if [[ -z "$VERSION" ]]; then
    echo "no se pudo leer la versión del workspace" >&2
    exit 1
fi

APP_NAME="UPR Proxy"
BUNDLE_ID="cu.upr.proxy.desktop"
BIN="upr-proxy-desktop"
DIST="$ROOT/dist"
BUILD="$ROOT/build/macos"
APP="$DIST/$APP_NAME.app"
NATIVE=0

if [[ "${1:-}" == "--native" ]]; then
    NATIVE=1
fi

echo "==> Versión $VERSION"

rm -rf "$BUILD" "$APP"
mkdir -p "$BUILD" "$DIST" "$APP/Contents/MacOS" "$APP/Contents/Resources"

# ---------------------------------------------------------------- binario ---
if [[ "$NATIVE" -eq 1 ]]; then
    echo "==> Compilando solo la arquitectura nativa"
    cargo build --release --locked -p upr-proxy-desktop
    cp "target/release/$BIN" "$APP/Contents/MacOS/$BIN"
else
    TARGETS=(aarch64-apple-darwin x86_64-apple-darwin)
    BINARIES=()
    for target in "${TARGETS[@]}"; do
        if ! rustup target list --installed | grep -qx "$target"; then
            echo "==> Instalando target $target"
            rustup target add "$target" >/dev/null
        fi
        echo "==> Compilando $target"
        cargo build --release --locked -p upr-proxy-desktop --target "$target"
        BINARIES+=("target/$target/release/$BIN")
    done

    echo "==> Uniendo binarios con lipo"
    lipo -create -output "$APP/Contents/MacOS/$BIN" "${BINARIES[@]}"
fi

chmod +x "$APP/Contents/MacOS/$BIN"

# ------------------------------------------------------------------ icono ---
echo "==> Generando AppIcon.icns"
MASTER="$BUILD/icon-1024.png"
if command -v swift >/dev/null 2>&1; then
    swift "$ROOT/scripts/make-icon.swift" "$ROOT/apps/desktop/assets/logo.png" "$MASTER" >/dev/null
else
    cp "$ROOT/apps/desktop/assets/logo.png" "$MASTER"
fi

ICONSET="$BUILD/AppIcon.iconset"
mkdir -p "$ICONSET"
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" "$MASTER" --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
    double=$((size * 2))
    sips -z "$double" "$double" "$MASTER" --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"

# -------------------------------------------------------------- Info.plist ---
echo "==> Escribiendo Info.plist"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>es</string>
    <key>CFBundleDisplayName</key>
    <string>$APP_NAME</string>
    <key>CFBundleExecutable</key>
    <string>$BIN</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundleIdentifier</key>
    <string>$BUNDLE_ID</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>$APP_NAME</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$VERSION</string>
    <key>CFBundleVersion</key>
    <string>$VERSION</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.utilities</string>
    <key>LSMinimumSystemVersion</key>
    <string>11.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSHumanReadableCopyright</key>
    <string>UPR Proxy · idea y desarrollo @storm2801</string>
    <key>NSPrincipalClass</key>
    <string>NSApplication</string>
    <key>NSSupportsAutomaticGraphicsSwitching</key>
    <true/>
</dict>
</plist>
PLIST

# ------------------------------------------------------------------ firma ---
echo "==> Firmando ad-hoc"
codesign --force --deep --sign - "$APP"
codesign --verify --deep --strict --verbose=2 "$APP"

# --------------------------------------------------------------- paquetes ---
echo "==> Creando ZIP"
ZIP="$DIST/UPR-Proxy-$VERSION-macos.zip"
ditto -c -k --keepParent "$APP" "$ZIP"

if command -v hdiutil >/dev/null 2>&1; then
    echo "==> Creando DMG"
    STAGE="$BUILD/dmg"
    rm -rf "$STAGE"
    mkdir -p "$STAGE"
    cp -R "$APP" "$STAGE/"
    ln -s /Applications "$STAGE/Applications"
    DMG="$DIST/UPR-Proxy-$VERSION-macos.dmg"
    rm -f "$DMG"
    hdiutil create -quiet -volname "$APP_NAME" -srcfolder "$STAGE" -ov -format UDZO "$DMG"
    echo "==> DMG: $DMG"
fi

echo
echo "Listo:"
ls -lh "$ZIP"
[[ -f "$DIST/UPR-Proxy-$VERSION-macos.dmg" ]] && ls -lh "$DIST/UPR-Proxy-$VERSION-macos.dmg"
echo "$APP"
