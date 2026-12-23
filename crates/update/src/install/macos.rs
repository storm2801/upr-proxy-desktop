//! Aplicador de macOS: descomprime el ZIP, verifica la firma del bundle y
//! lanza un ayudante externo que espera el cierre de la app, intercambia el
//! bundle con respaldo y relanza la versión nueva.
//!
//! El ayudante es un script `/bin/sh` creado en el directorio de trabajo, nunca
//! un archivo descargado. Si el intercambio falla, restaura el respaldo y
//! vuelve a abrir la versión anterior.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::install::{InstallMethod, InstallTarget};
use crate::manifest::{Arch, AssetKind, AvailableUpdate, Os};
use crate::{InstallResult, UpdateError};

const BUNDLE_NAME: &str = "UPR Proxy.app";
const EXPECTED_IDENTIFIER: &str = "cu.upr.proxy.desktop";

pub fn detect() -> InstallTarget {
    let exe = std::env::current_exe().unwrap_or_default();
    let bundle = bundle_from_exe(&exe);
    let method = if bundle.is_some() {
        InstallMethod::MacApp
    } else {
        InstallMethod::Manual
    };
    InstallTarget {
        os: Os::Macos,
        arch: Arch::Universal,
        method,
        exe,
        bundle,
        prefix: None,
    }
}

fn bundle_from_exe(exe: &Path) -> Option<PathBuf> {
    let contents = exe.parent()?;
    let macos = contents.parent()?;
    if macos.file_name().and_then(|name| name.to_str()) != Some("Contents") {
        return None;
    }
    let bundle = macos.parent()?;
    let is_app = bundle
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("app"));
    (is_app && bundle.is_dir()).then(|| bundle.to_path_buf())
}

pub async fn apply(
    target: &InstallTarget,
    update: &AvailableUpdate,
    archive: &Path,
    work_dir: &Path,
) -> Result<InstallResult, UpdateError> {
    let Some(bundle) = &target.bundle else {
        return Err(UpdateError::Unsupported);
    };
    let Some(asset) = &update.asset else {
        return Err(UpdateError::Unsupported);
    };
    if asset.kind != AssetKind::AppZip {
        return Err(UpdateError::Unsupported);
    }

    let parent = bundle.parent().ok_or_else(|| {
        UpdateError::Install("la app no tiene un directorio padre válido".to_string())
    })?;
    ensure_writable_dir(parent)?;

    let extract_dir = work_dir.join(format!("extract-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&extract_dir);
    std::fs::create_dir_all(&extract_dir)?;

    let result = (|| -> Result<InstallResult, UpdateError> {
        extract_zip(archive, &extract_dir)?;
        let staged = extract_dir.join(BUNDLE_NAME);
        let meta = std::fs::symlink_metadata(&staged)
            .map_err(|_| UpdateError::Install("el ZIP no contiene UPR Proxy.app".to_string()))?;
        if !meta.is_dir() {
            return Err(UpdateError::Install(
                "el ZIP no contiene un bundle de aplicación válido".to_string(),
            ));
        }

        verify_staged_app(&staged, &update.version)?;
        verify_matches_installed(&staged, bundle)?;

        let helper = work_dir.join(format!("apply-{}.sh", std::process::id()));
        let backup = parent.join(format!(
            ".{}.update-backup-{}",
            BUNDLE_NAME,
            std::process::id()
        ));
        let log = work_dir.join("apply.log");
        std::fs::write(&helper, HELPER_SCRIPT)?;
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o700))?;
        }

        // Si ya hay un respaldo viejo de un intento fallido, se reemplaza.
        let _ = std::fs::remove_dir_all(&backup);

        Command::new("/bin/sh")
            .arg(&helper)
            .arg(std::process::id().to_string())
            .arg(bundle)
            .arg(&staged)
            .arg(&backup)
            .arg(&log)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| {
                UpdateError::Install(format!(
                    "no se pudo iniciar el ayudante de instalación: {error}"
                ))
            })?;

        Ok(InstallResult::ExitForHelper)
    })();

    if result.is_err() {
        let _ = std::fs::remove_dir_all(&extract_dir);
    }
    result
}

fn ensure_writable_dir(dir: &Path) -> Result<(), UpdateError> {
    let probe = dir.join(format!(".upr-write-test-{}", std::process::id()));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
            Err(UpdateError::Install(format!(
                "sin permisos para escribir en {}. Arrastra UPR Proxy.app a Aplicaciones o descarga la actualización manualmente.",
                dir.display()
            )))
        }
        Err(error) => Err(UpdateError::Install(format!(
            "no se puede escribir en {}: {error}",
            dir.display()
        ))),
    }
}

fn extract_zip(archive: &Path, dest: &Path) -> Result<(), UpdateError> {
    let output = Command::new("/usr/bin/ditto")
        .args(["-x", "-k"])
        .arg(archive)
        .arg(dest)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| UpdateError::Install(format!("no se pudo ejecutar ditto: {error}")))?;
    if !output.status.success() {
        return Err(UpdateError::Install(
            "no se pudo descomprimir el paquete de macOS".to_string(),
        ));
    }
    Ok(())
}

struct SigningInfo {
    identifier: Option<String>,
    team: Option<String>,
}

fn signing_info(bundle: &Path) -> SigningInfo {
    let output = Command::new("/usr/bin/codesign")
        .args(["-d", "--verbose=4"])
        .arg(bundle)
        .stdin(Stdio::null())
        .output();
    let Ok(output) = output else {
        return SigningInfo {
            identifier: None,
            team: None,
        };
    };
    let text = String::from_utf8_lossy(&output.stderr);
    let identifier = text.lines().find_map(|line| {
        line.strip_prefix("Identifier=")
            .map(|value| value.trim().to_string())
    });
    let team = text.lines().find_map(|line| {
        line.strip_prefix("TeamIdentifier=").map(|value| {
            let value = value.trim();
            if value.is_empty() || value == "not set" {
                None
            } else {
                Some(value.to_string())
            }
        })?
    });
    SigningInfo { identifier, team }
}

fn verify_staged_app(app: &Path, expected_version: &str) -> Result<(), UpdateError> {
    let status = Command::new("/usr/bin/codesign")
        .args(["--verify", "--deep", "--strict"])
        .arg(app)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| UpdateError::Install(format!("no se pudo ejecutar codesign: {error}")))?;
    if !status.success() {
        return Err(UpdateError::Install(
            "la firma de la aplicación descargada no es válida".to_string(),
        ));
    }

    let info = signing_info(app);
    if info.identifier.as_deref() != Some(EXPECTED_IDENTIFIER) {
        return Err(UpdateError::Install(
            "el identificador de la aplicación descargada no es el esperado".to_string(),
        ));
    }

    let plist = app.join("Contents/Info.plist");
    let output = Command::new("/usr/libexec/PlistBuddy")
        .args(["-c", "Print :CFBundleShortVersionString"])
        .arg(&plist)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| UpdateError::Install(format!("no se pudo leer Info.plist: {error}")))?;
    let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if !output.status.success() || version != expected_version {
        return Err(UpdateError::Install(
            "la versión del paquete descargado no coincide con el manifiesto".to_string(),
        ));
    }
    Ok(())
}

fn verify_matches_installed(staged: &Path, installed: &Path) -> Result<(), UpdateError> {
    let current = signing_info(installed);
    if let Some(identifier) = &current.identifier
        && identifier != EXPECTED_IDENTIFIER
    {
        return Err(UpdateError::Install(
            "la aplicación instalada no parece ser UPR Proxy".to_string(),
        ));
    }
    let new_info = signing_info(staged);
    if let Some(team) = &current.team
        && new_info.team.as_deref() != Some(team.as_str())
    {
        return Err(UpdateError::Install(
            "el equipo de firma de la aplicación descargada no coincide con el instalado"
                .to_string(),
        ));
    }
    Ok(())
}

const HELPER_SCRIPT: &str = r#"#!/bin/sh
# Ayudante de actualización de UPR Proxy Desktop. Espera a que la app termine,
# cambia el bundle con respaldo y relanza. Ante cualquier fallo restaura.
set -u
APP_PID="$1"
BUNDLE="$2"
STAGED="$3"
BACKUP="$4"
LOG="$5"

i=0
while kill -0 "$APP_PID" 2>/dev/null; do
    i=$((i + 1))
    if [ "$i" -ge 300 ]; then
        echo "tiempo de espera agotado esperando el cierre de la app" >> "$LOG"
        exit 1
    fi
    sleep 0.2
done

rm -rf "$BACKUP"
if [ -e "$BUNDLE" ]; then
    if ! mv "$BUNDLE" "$BACKUP"; then
        echo "no se pudo apartar la versión anterior" >> "$LOG"
        exit 1
    fi
fi

if mv "$STAGED" "$BUNDLE"; then
    /usr/bin/xattr -cr "$BUNDLE" 2>/dev/null || true
    if /usr/bin/codesign --verify --deep --strict "$BUNDLE" >> "$LOG" 2>&1; then
        if /usr/bin/open -n "$BUNDLE" >> "$LOG" 2>&1; then
            rm -rf "$BACKUP"
            echo "ok" >> "$LOG"
            exit 0
        fi
        echo "no se pudo relanzar la versión nueva" >> "$LOG"
    else
        echo "la firma del bundle copiado no es válida" >> "$LOG"
    fi
else
    echo "no se pudo colocar la versión nueva" >> "$LOG"
fi

rm -rf "$BUNDLE"
if [ -e "$BACKUP" ]; then
    if mv "$BACKUP" "$BUNDLE"; then
        /usr/bin/open -n "$BUNDLE" >> "$LOG" 2>&1 || true
    fi
fi
exit 1
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_bundle_from_executable_path() {
        let dir = std::env::temp_dir().join(format!("upr-macos-detect-{}", std::process::id()));
        let macos = dir.join("UPR Proxy.app/Contents/MacOS");
        std::fs::create_dir_all(&macos).unwrap();
        let exe = macos.join("upr-proxy-desktop");
        std::fs::write(&exe, b"").unwrap();
        assert_eq!(bundle_from_exe(&exe), Some(dir.join("UPR Proxy.app")));
        assert_eq!(bundle_from_exe(&dir.join("bin/upr-proxy-desktop")), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
