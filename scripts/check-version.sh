#!/usr/bin/env bash
# Comprueba que la versión del workspace y las referencias publicadas coinciden.
set -euo pipefail

cd "$(dirname "$0")/.."

VERSION="$(awk '
    /^\[workspace.package\]/ { in_section = 1; next }
    in_section && /^\[/ { in_section = 0 }
    in_section && /^version = "/ { gsub(/"/, "", $3); print $3; exit }
' Cargo.toml)"
if [[ -z "$VERSION" ]]; then
    echo "No se pudo leer la versión de Cargo.toml" >&2
    exit 1
fi

fail=0
contains() {
    local file="$1" needle="$2"
    if ! grep -qF -- "$needle" "$file"; then
        echo "Falta '$needle' en $file" >&2
        fail=1
    fi
}

if ! grep -qE "^## \[$VERSION\] " CHANGELOG.md; then
    echo "CHANGELOG.md no tiene sección [$VERSION]" >&2
    fail=1
fi

contains README.md "versión estable **$VERSION**"
contains README.md "UPR-Proxy-$VERSION-windows-setup.exe"
contains docs/ACTUALIZACIONES.md "**$VERSION**"
contains docs/FAQ.md "**$VERSION**"
contains docs/VALIDACION-WINDOWS.md "$VERSION"
contains docs/VALIDACION-LINUX.md "$VERSION"
contains docs/VALIDACION-CAMPUS.md "$VERSION"
contains .github/ISSUE_TEMPLATE/bug_report.yml "\"$VERSION\""

for pkg in upr-proxy-app upr-proxy-cli upr-proxy-core upr-proxy-desktop upr-proxy-update; do
    locked="$(awk -v pkg="$pkg" '
        $0 == "name = \"" pkg "\"" { found = 1; next }
        found && /^version = "/ { gsub(/"/, "", $3); print $3; exit }
    ' Cargo.lock)"
    if [[ "$locked" != "$VERSION" ]]; then
        echo "Cargo.lock fija $pkg en '$locked', se esperaba '$VERSION'" >&2
        fail=1
    fi
done

if [[ "$fail" -ne 0 ]]; then
    exit 1
fi
echo "Versión coherente: $VERSION"
