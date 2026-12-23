#!/usr/bin/env bash
# Instalador gratuito para macOS, sin cuenta Apple Developer.
#
# Descarga el ZIP oficial de la release (o usa uno local), verifica su
# SHA-256, quita la cuarentena de Gatekeeper y copia "UPR Proxy.app" a
# /Applications (o a ~/Applications si /Applications no es escribible).
#
# Uso:
#   scripts/install-macos.sh              # instala la última release
#   scripts/install-macos.sh --local      # usa dist/UPR-Proxy-*-macos.zip
#   scripts/install-macos.sh --no-open    # no abre la app al terminar
#
# Variables opcionales:
#   UPR_PROXY_TAG          etiqueta concreta (p. ej. desktop-v1.0.6)
#   UPR_PROXY_LOCAL_ZIP    ruta a un UPR-Proxy-*-macos.zip concreto
#   UPR_PROXY_INSTALL_DIR  directorio de instalación alternativo
#   GH_TOKEN               token opcional para la API de GitHub (límites de tasa)

set -euo pipefail

REPO="storm2801/upr-proxy-desktop"
APP_NAME="UPR Proxy.app"
LOCAL="${UPR_PROXY_LOCAL:-0}"
OPEN_APP=1
TAG="${UPR_PROXY_TAG:-}"

for arg in "$@"; do
    case "$arg" in
        --local) LOCAL=1 ;;
        --no-open) OPEN_APP=0 ;;
        --tag)
            echo "usa UPR_PROXY_TAG=desktop-vX.Y.Z en lugar de --tag" >&2
            exit 2
            ;;
        -h|--help)
            sed -n '2,17p' "$0"
            exit 0
            ;;
        *)
            echo "opción desconocida: $arg" >&2
            exit 2
            ;;
    esac
done

ROOT="$(cd "$(dirname "$0")/.." 2>/dev/null && pwd || pwd)"
TMP="$(mktemp -d "${TMPDIR:-/tmp}/upr-proxy-install.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT

if [[ "$LOCAL" -eq 1 || -n "${UPR_PROXY_LOCAL_ZIP:-}" ]]; then
    ZIP_PATH="${UPR_PROXY_LOCAL_ZIP:-}"
    if [[ -z "$ZIP_PATH" ]]; then
        ZIP_PATH="$(ls -t \
            "$ROOT"/dist/UPR-Proxy-*-macos.zip \
            "$PWD"/dist/UPR-Proxy-*-macos.zip \
            "$PWD"/UPR-Proxy-*-macos.zip \
            "$(dirname "$0")"/UPR-Proxy-*-macos.zip \
            2>/dev/null | head -1 || true)"
    fi
    if [[ ! -f "$ZIP_PATH" ]]; then
        echo "no hay ZIP local (dist/UPR-Proxy-*-macos.zip o UPR-Proxy-*-macos.zip en el directorio actual)" >&2
        exit 1
    fi
    SUM_FILE="$(dirname "$ZIP_PATH")/SHA256SUMS.txt"
    echo "==> Usando ZIP local: $ZIP_PATH"
else
    echo "==> Buscando release de $REPO"
    if command -v gh >/dev/null 2>&1 && gh auth status >/dev/null 2>&1; then
        if [[ -z "$TAG" ]]; then
            TAG="$(gh release view --repo "$REPO" --json tagName --jq .tagName)"
        fi
        echo "==> Descargando $TAG con gh"
        gh release download "$TAG" --repo "$REPO" --dir "$TMP" \
            --pattern "UPR-Proxy-*-macos.zip" --pattern "SHA256SUMS.txt" --clobber
        ZIP_PATH="$(ls "$TMP"/UPR-Proxy-*-macos.zip | head -1)"
        SUM_FILE="$TMP/SHA256SUMS.txt"
    else
        API_HOST="${GITHUB_API_URL:-https://api.github.com}"
        if [[ -z "$TAG" ]]; then
            # Sin python3: macOS recién instalado no trae intérpretes hasta
            # instalar las herramientas de desarrollo. `sed` siempre existe.
            TAG="$(curl -fsSL "$API_HOST/repos/$REPO/releases/latest" \
                | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' \
                | head -1)" || {
                echo "no se pudo consultar la release; comprueba tu conexión o define UPR_PROXY_TAG=desktop-vX.Y.Z" >&2
                exit 1
            }
        fi
        if [[ -z "$TAG" ]]; then
            echo "la release no tiene etiqueta; define UPR_PROXY_TAG=desktop-vX.Y.Z" >&2
            exit 1
        fi
        VERSION="${TAG#desktop-v}"
        ZIP_NAME="UPR-Proxy-$VERSION-macos.zip"
        BASE_URL="https://github.com/$REPO/releases/download/$TAG"
        curl -fL --retry 3 -o "$TMP/$ZIP_NAME" "$BASE_URL/$ZIP_NAME"
        curl -fL --retry 3 -o "$TMP/SHA256SUMS.txt" "$BASE_URL/SHA256SUMS.txt"
        ZIP_PATH="$TMP/$ZIP_NAME"
        SUM_FILE="$TMP/SHA256SUMS.txt"
    fi
fi

ZIP_BASE="$(basename "$ZIP_PATH")"
if [[ -f "$SUM_FILE" ]]; then
    EXPECTED="$(awk -v f="$ZIP_BASE" '$2 == f || $2 == "*" f {print $1; exit}' "$SUM_FILE")"
    if [[ -n "$EXPECTED" ]]; then
        ACTUAL="$(shasum -a 256 "$ZIP_PATH" | awk '{print $1}')"
        if [[ "$ACTUAL" != "$EXPECTED" ]]; then
            echo "SHA-256 no coincide para $ZIP_BASE" >&2
            exit 1
        fi
        echo "==> SHA-256 verificado"
    else
        echo "==> Aviso: $ZIP_BASE no aparece en $SUM_FILE" >&2
    fi
else
    echo "==> Aviso: sin SHA256SUMS.txt para verificar" >&2
fi

mkdir -p "$TMP/unpack"
ditto -x -k "$ZIP_PATH" "$TMP/unpack"
APP_SRC="$TMP/unpack/$APP_NAME"
if [[ ! -d "$APP_SRC" ]]; then
    echo "el ZIP no contiene $APP_NAME" >&2
    exit 1
fi

if [[ -n "${UPR_PROXY_INSTALL_DIR:-}" ]]; then
    mkdir -p "$UPR_PROXY_INSTALL_DIR"
    APP_DEST="$UPR_PROXY_INSTALL_DIR/$APP_NAME"
elif [[ -w "/Applications" ]]; then
    APP_DEST="/Applications/$APP_NAME"
else
    mkdir -p "$HOME/Applications"
    APP_DEST="$HOME/Applications/$APP_NAME"
fi

if pgrep -x upr-proxy-desktop >/dev/null 2>&1; then
    echo "==> Cerrando UPR Proxy en ejecución"
    pkill -x upr-proxy-desktop 2>/dev/null || true
    sleep 1
fi

rm -rf "$APP_DEST"
ditto "$APP_SRC" "$APP_DEST"
xattr -cr "$APP_DEST" 2>/dev/null || true

LSREGISTER="/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"
if [[ -x "$LSREGISTER" ]]; then
    "$LSREGISTER" -f "$APP_DEST" >/dev/null 2>&1 || true
fi

echo "==> Instalado en: $APP_DEST"
"$APP_DEST/Contents/MacOS/upr-proxy-desktop" --version 2>/dev/null || true

if [[ "$OPEN_APP" -eq 1 ]]; then
    open "$APP_DEST"
fi
