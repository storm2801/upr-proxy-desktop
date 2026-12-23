#!/usr/bin/env bash
# Instalador de UPR Proxy para Linux (x86_64 y aarch64) con un solo comando.
#
# Descarga el paquete oficial de la última release, verifica su SHA-256 y lo
# instala en ~/.local sin privilegios de administrador.
#
# Uso:
#   scripts/install-linux.sh              # instala la última release
#   scripts/install-linux.sh --local      # usa dist/upr-proxy-desktop-linux-<arquitectura>.tar.gz
#
# Variables opcionales:
#   UPR_PROXY_TAG            etiqueta concreta (p. ej. desktop-v1.0.5)
#   UPR_PROXY_LOCAL_TARBALL  ruta a un .tar.gz concreto
#   UPR_PROXY_INSTALL_PREFIX prefijo de instalación (por defecto ~/.local)

set -euo pipefail

REPO="storm2801/upr-proxy-desktop"
case "$(uname -m)" in
    x86_64|amd64) ARCH="x86_64" ;;
    aarch64|arm64) ARCH="aarch64" ;;
    *)
        echo "arquitectura no soportada: $(uname -m) (se esperaba x86_64 o aarch64)" >&2
        exit 1
        ;;
esac
TARBALL="upr-proxy-desktop-linux-$ARCH.tar.gz"
LOCAL="${UPR_PROXY_LOCAL:-0}"
TAG="${UPR_PROXY_TAG:-}"

for arg in "$@"; do
    case "$arg" in
        --local) LOCAL=1 ;;
        -h|--help)
            sed -n '2,14p' "$0"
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

if [[ "$LOCAL" -eq 1 || -n "${UPR_PROXY_LOCAL_TARBALL:-}" ]]; then
    TAR_PATH="${UPR_PROXY_LOCAL_TARBALL:-}"
    if [[ -z "$TAR_PATH" ]]; then
        TAR_PATH="$(ls -t \
            "$ROOT"/dist/"$TARBALL" \
            "$PWD"/dist/"$TARBALL" \
            "$PWD"/"$TARBALL" \
            "$(dirname "$0")"/"$TARBALL" \
            2>/dev/null | head -1 || true)"
    fi
    if [[ ! -f "$TAR_PATH" ]]; then
        echo "no hay paquete local $TARBALL (dist/ o el directorio actual)" >&2
        exit 1
    fi
    SUM_FILE="$(dirname "$TAR_PATH")/SHA256SUMS.txt"
    echo "==> Usando paquete local: $TAR_PATH"
else
    if ! command -v curl >/dev/null 2>&1; then
        echo "falta curl; instálalo o descarga el .tar.gz desde Releases" >&2
        exit 1
    fi
    echo "==> Buscando release de $REPO"
    if [[ -z "$TAG" ]]; then
        TAG="$(curl -fsSL "https://api.github.com/repos/$REPO/releases/latest" \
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
    echo "==> Arquitectura detectada: $ARCH"
    BASE_URL="https://github.com/$REPO/releases/download/$TAG"
    echo "==> Descargando $TAG"
    curl -fL --retry 3 -o "$TMP/$TARBALL" "$BASE_URL/$TARBALL"
    curl -fL --retry 3 -o "$TMP/SHA256SUMS.txt" "$BASE_URL/SHA256SUMS.txt"
    TAR_PATH="$TMP/$TARBALL"
    SUM_FILE="$TMP/SHA256SUMS.txt"
fi

if [[ -f "$SUM_FILE" ]]; then
    EXPECTED="$(awk -v f="$TARBALL" '$2 == f || $2 == "*" f {print $1; exit}' "$SUM_FILE")"
    if [[ -n "$EXPECTED" ]]; then
        if command -v sha256sum >/dev/null 2>&1; then
            ACTUAL="$(sha256sum "$TAR_PATH" | awk '{print $1}')"
        else
            ACTUAL="$(shasum -a 256 "$TAR_PATH" | awk '{print $1}')"
        fi
        if [[ "$ACTUAL" != "$EXPECTED" ]]; then
            echo "SHA-256 no coincide para $TARBALL" >&2
            exit 1
        fi
        echo "==> SHA-256 verificado"
    else
        echo "==> Aviso: $TARBALL no aparece en $SUM_FILE" >&2
    fi
else
    echo "==> Aviso: sin SHA256SUMS.txt para verificar" >&2
fi

mkdir -p "$TMP/unpack"
tar -xzf "$TAR_PATH" -C "$TMP/unpack"
DIR="$TMP/unpack/upr-proxy-desktop-linux-$ARCH"
if [[ ! -x "$DIR/install.sh" ]]; then
    echo "el paquete no contiene install.sh" >&2
    exit 1
fi

if [[ -n "${UPR_PROXY_INSTALL_PREFIX:-}" ]]; then
    PREFIX="$UPR_PROXY_INSTALL_PREFIX" "$DIR/install.sh"
else
    "$DIR/install.sh"
fi
