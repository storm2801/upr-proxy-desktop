#!/usr/bin/env bash
# Construye "UPR Proxy.app" universal, la firma ad-hoc y genera ZIP, PKG y DMG.
#
# Uso:
#   scripts/bundle-macos.sh            # universal si los targets están disponibles
#   scripts/bundle-macos.sh --native   # solo la arquitectura del equipo
#
# Resultado en dist/:
#   UPR-Proxy-<versión>-macos.zip   (la .app comprimida)
#   UPR-Proxy-<versión>-macos.pkg   (instalador que copia la app a /Applications)
#   UPR-Proxy-<versión>-macos.dmg   (contiene el .pkg y lo explica)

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
APP="$BUILD/$APP_NAME.app"
NATIVE=0
SIGN_IDENTITY="${MACOS_SIGN_IDENTITY:-}"
INSTALLER_IDENTITY="${MACOS_INSTALLER_IDENTITY:-}"
NOTARY_APPLE_ID="${MACOS_NOTARY_APPLE_ID:-}"
NOTARY_TEAM_ID="${MACOS_NOTARY_TEAM_ID:-}"
NOTARY_PASSWORD="${MACOS_NOTARY_PASSWORD:-}"
SKIP_NOTARY="${MACOS_SKIP_NOTARY:-0}"
NOTARIZE=0

if [[ "${1:-}" == "--native" ]]; then
    NATIVE=1
fi

# Detectar identidades Developer ID si están instaladas en el llavero.
if [[ -z "$SIGN_IDENTITY" ]]; then
    SIGN_IDENTITY="$(security find-identity -v -p codesigning 2>/dev/null \
        | sed -n 's/.*"\(Developer ID Application: .*\)"/\1/p' | head -1)"
fi
if [[ -z "$INSTALLER_IDENTITY" ]]; then
    INSTALLER_IDENTITY="$(security find-identity -v 2>/dev/null \
        | sed -n 's/.*"\(Developer ID Installer: .*\)"/\1/p' | head -1)"
fi

if [[ -n "$SIGN_IDENTITY" || -n "$INSTALLER_IDENTITY" ]]; then
    if [[ -z "$SIGN_IDENTITY" || -z "$INSTALLER_IDENTITY" ]]; then
        echo "faltan identidades Developer ID (Application e Installer)" >&2
        exit 1
    fi
    if [[ -n "$NOTARY_APPLE_ID" && -n "$NOTARY_TEAM_ID" && -n "$NOTARY_PASSWORD" ]]; then
        NOTARIZE=1
    elif [[ "$SKIP_NOTARY" != "1" ]]; then
        echo "hay identidades Developer ID pero faltan credenciales de notarización" >&2
        echo "define MACOS_NOTARY_APPLE_ID, MACOS_NOTARY_TEAM_ID y MACOS_NOTARY_PASSWORD" >&2
        echo "o usa MACOS_SKIP_NOTARY=1 solo para pruebas locales" >&2
        exit 1
    fi
else
    if [[ "${MACOS_REQUIRE_SIGNING:-0}" == "1" ]]; then
        echo "se exige firma Developer ID pero no hay identidades en el llavero" >&2
        exit 1
    fi
    echo "==> Sin identidades Developer ID: firma ad-hoc (macOS bloqueará descargas)"
fi

notarize() {
    local file="$1" label="$2" out status
    echo "==> Notarizando $label"
    out="$(xcrun notarytool submit "$file" \
        --apple-id "$NOTARY_APPLE_ID" \
        --team-id "$NOTARY_TEAM_ID" \
        --password "$NOTARY_PASSWORD" \
        --wait --output-format json)"
    status="$(printf '%s' "$out" | python3 -c 'import json,sys; print(json.load(sys.stdin).get("status",""))')"
    if [[ "$status" != "Accepted" ]]; then
        echo "$out" >&2
        echo "notarización rechazada para $label (estado: ${status:-desconocido})" >&2
        exit 1
    fi
    echo "==> $label aceptado por Apple"
}

staple() {
    local file="$1"
    xcrun stapler staple "$file"
    xcrun stapler validate "$file"
}

echo "==> Versión $VERSION"

# No debe quedar una .app suelta en dist/: Spotlight la indexa y aparecen
# copias duplicadas de la app además de la instalada en /Applications.
rm -rf "$BUILD" "$DIST/$APP_NAME.app"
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
MASTER="$ROOT/apps/desktop/assets/app-icon.png"
if [[ ! -f "$MASTER" ]]; then
    MASTER="$BUILD/icon-1024.png"
    if command -v swift >/dev/null 2>&1; then
        swift "$ROOT/scripts/make-icon.swift" "$ROOT/apps/desktop/assets/logo.png" "$MASTER" >/dev/null
    else
        cp "$ROOT/apps/desktop/assets/logo.png" "$MASTER"
    fi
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
    <key>LSMultipleInstancesProhibited</key>
    <true/>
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
if [[ -n "$SIGN_IDENTITY" ]]; then
    echo "==> Firmando con Developer ID Application: $SIGN_IDENTITY"
    codesign --force --options runtime --timestamp --sign "$SIGN_IDENTITY" "$APP"
else
    echo "==> Firmando ad-hoc"
    codesign --force --deep --sign - "$APP"
fi
codesign --verify --deep --strict --verbose=2 "$APP"

# --------------------------------------------------------------- paquetes ---
# Sin atributos extendidos no aparecen archivos AppleDouble (._*) al
# descomprimir el ZIP ni al inspeccionar el contenido del PKG.
xattr -cr "$APP" 2>/dev/null || true

if [[ "$NOTARIZE" -eq 1 ]]; then
    echo "==> Notarizando la .app"
    TMP_ZIP="$BUILD/app-notarize.zip"
    COPYFILE_DISABLE=1 ditto -c -k --norsrc --noextattr --keepParent "$APP" "$TMP_ZIP"
    notarize "$TMP_ZIP" "app (.zip)"
    staple "$APP"
    rm -f "$TMP_ZIP"
fi

echo "==> Creando ZIP"
ZIP="$DIST/UPR-Proxy-$VERSION-macos.zip"
rm -f "$ZIP"
COPYFILE_DISABLE=1 ditto -c -k --norsrc --noextattr --keepParent "$APP" "$ZIP"

echo "==> Creando PKG (instala en /Applications)"
PKG="$DIST/UPR-Proxy-$VERSION-macos.pkg"
rm -f "$PKG"
SCRIPTS="$BUILD/pkg-scripts"
mkdir -p "$SCRIPTS"
cp "$ROOT/installer/macos/postinstall" "$SCRIPTS/postinstall"
chmod 755 "$SCRIPTS/postinstall"
UNSIGNED_PKG="$BUILD/UPR-Proxy-$VERSION-macos-unsigned.pkg"
rm -f "$UNSIGNED_PKG"
COPYFILE_DISABLE=1 pkgbuild \
    --component "$APP" \
    --install-location "/Applications" \
    --scripts "$SCRIPTS" \
    --identifier "$BUNDLE_ID.pkg" \
    --version "$VERSION" \
    "$UNSIGNED_PKG"
if [[ -n "$INSTALLER_IDENTITY" ]]; then
    echo "==> Firmando PKG con Developer ID Installer: $INSTALLER_IDENTITY"
    productsign --sign "$INSTALLER_IDENTITY" --timestamp "$UNSIGNED_PKG" "$PKG"
    rm -f "$UNSIGNED_PKG"
    pkgutil --check-signature "$PKG"
else
    mv "$UNSIGNED_PKG" "$PKG"
fi
if [[ "$NOTARIZE" -eq 1 ]]; then
    notarize "$PKG" "PKG"
    staple "$PKG"
    spctl -a -vvv -t install "$PKG"
fi

if command -v hdiutil >/dev/null 2>&1; then
    echo "==> Creando DMG (contiene el instalador PKG)"
    STAGE="$BUILD/dmg"
    rm -rf "$STAGE"
    mkdir -p "$STAGE"
    cp "$PKG" "$STAGE/UPR-Proxy-$VERSION-macos.pkg"
    if [[ "$NOTARIZE" -eq 1 ]]; then
        LEEME_NOTA="Firmado y notarizado por Apple: se instala con doble clic, sin avisos de Gatekeeper."
    else
        LEEME_NOTA="Firma ad-hoc sin notarizar (requiere certificado Apple Developer ID).

METODO PRINCIPAL RECOMENDADO (sin avisos de Gatekeeper)
Abre Terminal y ejecuta:
  curl -fsSL https://raw.githubusercontent.com/storm2801/upr-proxy-desktop/main/scripts/install-macos.sh | bash

Si prefieres instalar este DMG/PKG descargado desde el navegador y macOS
muestra «Apple could not verify...» (solo ofrece mover a la papelera):
  1. Pulsa «Listo» (o «Done» en inglés).
  2. Abre Ajustes del Sistema > Privacidad y seguridad.
  3. En la sección Seguridad, pulsa «Abrir de todos modos» junto al aviso
     de UPR Proxy.
  4. Autentica con Touch ID o tu contraseña y confirma «Abrir de todos modos».
  5. Vuelve a abrir el PKG e instálalo.

Alternativa en Terminal (quita la cuarentena de la app ya instalada):
  xattr -dr com.apple.quarantine \"/Applications/UPR Proxy.app\"

O instala el PKG directamente desde Terminal:
  sudo installer -pkg \"/ruta/UPR-Proxy-$VERSION-macos.pkg\" -target /"
    fi
    cat > "$STAGE/LEEME.txt" <<EOF
UPR Proxy $VERSION para macOS

1. Abre "UPR-Proxy-$VERSION-macos.pkg" (doble clic).
2. Pulsa "Instalar" y luego "Cerrar".
3. La app queda en /Aplicaciones y aparece en Launchpad y Spotlight.

Es universal (Apple Silicon e Intel).
$LEEME_NOTA
EOF
    DMG="$DIST/UPR-Proxy-$VERSION-macos.dmg"
    rm -f "$DMG"
    hdiutil create -quiet -volname "UPR Proxy $VERSION" -srcfolder "$STAGE" -ov -format UDZO "$DMG"
    if [[ "$NOTARIZE" -eq 1 ]]; then
        notarize "$DMG" "DMG"
        staple "$DMG"
        spctl -a -vvv -t open --context context:primary-signature "$DMG"
    fi
    echo "==> DMG: $DMG"
fi

# Quita la app de trabajo para que Spotlight no encuentre copias duplicadas.
rm -rf "$BUILD"

echo
echo "Listo:"
ls -lh "$ZIP" "$PKG"
[[ -f "$DIST/UPR-Proxy-$VERSION-macos.dmg" ]] && ls -lh "$DIST/UPR-Proxy-$VERSION-macos.dmg"
