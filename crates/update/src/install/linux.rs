//! Aplicador de Linux: `.tar.gz` de usuario y `.deb` del sistema.

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::archive::extract_tar_gz;
use crate::install::{InstallMethod, InstallTarget};
use crate::manifest::{Arch, AssetKind, AvailableUpdate, Os};
use crate::{InstallResult, UpdateError};

pub fn detect() -> InstallTarget {
    let exe = std::env::current_exe().unwrap_or_default();
    let (method, prefix) = classify(&exe);
    let arch = match std::env::consts::ARCH {
        "x86_64" => Arch::X86_64,
        "aarch64" => Arch::Aarch64,
        _ => Arch::X86_64,
    };
    let method = if matches!(arch, Arch::X86_64 | Arch::Aarch64) {
        method
    } else {
        InstallMethod::Manual
    };
    InstallTarget {
        os: Os::Linux,
        arch,
        method,
        exe,
        bundle: None,
        prefix,
    }
}

fn classify(exe: &Path) -> (InstallMethod, Option<PathBuf>) {
    if exe.starts_with("/usr/lib/upr-proxy") {
        return (InstallMethod::LinuxDeb, None);
    }
    let name_ok = exe.file_name().and_then(|name| name.to_str()) == Some("upr-proxy-desktop");
    let parent_is_bin = exe
        .parent()
        .and_then(|parent| parent.file_name())
        .and_then(|name| name.to_str())
        == Some("bin");
    if name_ok
        && parent_is_bin
        && let Some(prefix) = exe.parent().and_then(Path::parent)
    {
        return (InstallMethod::LinuxTar, Some(prefix.to_path_buf()));
    }
    (InstallMethod::Manual, None)
}

pub async fn apply(
    target: &InstallTarget,
    update: &AvailableUpdate,
    archive: &Path,
    work_dir: &Path,
) -> Result<InstallResult, UpdateError> {
    match target.method {
        InstallMethod::LinuxTar => apply_tar(target, update, archive, work_dir),
        InstallMethod::LinuxDeb => apply_deb(target, update, archive, work_dir).await,
        _ => Err(UpdateError::Unsupported),
    }
}

fn apply_tar(
    target: &InstallTarget,
    update: &AvailableUpdate,
    archive: &Path,
    work_dir: &Path,
) -> Result<InstallResult, UpdateError> {
    let Some(prefix) = &target.prefix else {
        return Err(UpdateError::Unsupported);
    };
    let Some(asset) = &update.asset else {
        return Err(UpdateError::Unsupported);
    };
    if asset.kind != AssetKind::TarGz {
        return Err(UpdateError::Unsupported);
    }

    let staging = work_dir.join(format!("stage-{}", std::process::id()));
    let _ = fs::remove_dir_all(&staging);
    let result = (|| -> Result<InstallResult, UpdateError> {
        extract_tar_gz(archive, &staging)?;

        let root = find_payload_root(&staging)?;
        let bin_dir = prefix.join("bin");
        if !bin_dir.is_dir() {
            return Err(UpdateError::Install(format!(
                "no existe el directorio de binarios {}",
                bin_dir.display()
            )));
        }
        for name in ["upr-proxy-desktop", "upr-proxy-cli"] {
            let source = root.join("bin").join(name);
            let meta = fs::metadata(&source)
                .map_err(|_| UpdateError::Install(format!("el paquete no contiene bin/{name}")))?;
            if !meta.is_file() {
                return Err(UpdateError::Install(format!(
                    "bin/{name} no es un archivo regular"
                )));
            }
            install_file_atomic(&source, &bin_dir.join(name), 0o755)?;
        }

        // El icono y el acceso directo son opcionales: si no se pueden
        // actualizar no invalidan la actualización de los binarios.
        let icon_src = root.join("share/icons/hicolor/256x256/apps/upr-proxy.png");
        let icon_dir = prefix.join("share/icons/hicolor/256x256/apps");
        if icon_src.is_file() && icon_dir.is_dir() {
            let _ = install_file_atomic(&icon_src, &icon_dir.join("upr-proxy.png"), 0o644);
        }
        let exe = bin_dir.join("upr-proxy-desktop");
        let desktop_in = root.join("share/applications/upr-proxy.desktop.in");
        let desktop_dir = prefix.join("share/applications");
        if desktop_in.is_file()
            && desktop_dir.is_dir()
            && let Some(entry) = render_desktop_entry(&desktop_in, &exe)
        {
            let _ = install_bytes_atomic(
                entry.as_bytes(),
                &desktop_dir.join("upr-proxy.desktop"),
                0o644,
            );
        }

        Ok(InstallResult::Relaunch(exe))
    })();
    let _ = fs::remove_dir_all(&staging);
    result
}

fn render_desktop_entry(template: &Path, executable: &Path) -> Option<String> {
    let text = fs::read_to_string(template).ok()?;
    let executable = executable.to_string_lossy();
    if !text.contains("@EXEC@")
        || executable
            .chars()
            .any(|c| c.is_control() || matches!(c, '"' | '`' | '$'))
    {
        return None;
    }
    Some(text.replace("@EXEC@", &executable))
}

fn find_payload_root(staging: &Path) -> Result<PathBuf, UpdateError> {
    let mut directories = fs::read_dir(staging)?
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .collect::<Vec<_>>();
    if directories.len() != 1 {
        return Err(UpdateError::Install(
            "estructura del paquete inesperada".to_string(),
        ));
    }
    let root = directories.remove(0).path();
    let name = root
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    if !name.starts_with("upr-proxy-desktop-linux-") {
        return Err(UpdateError::Install(
            "el paquete no corresponde a UPR Proxy Desktop".to_string(),
        ));
    }
    Ok(root)
}

fn install_file_atomic(source: &Path, destination: &Path, mode: u32) -> Result<(), UpdateError> {
    let bytes = fs::read(source)?;
    install_bytes_atomic(&bytes, destination, mode)
}

fn install_bytes_atomic(bytes: &[u8], destination: &Path, mode: u32) -> Result<(), UpdateError> {
    use std::io::Write as _;
    let parent = destination
        .parent()
        .ok_or_else(|| UpdateError::Install("ruta de instalación inválida".to_string()))?;
    let file_name = destination
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("upr-proxy");
    let temp = parent.join(format!(".{file_name}.new-{}", std::process::id()));
    let _ = fs::remove_file(&temp);
    let result = (|| -> Result<(), UpdateError> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|error| permission_error(parent, error))?;
        file.write_all(bytes)?;
        file.sync_all()?;
        file.set_permissions(fs::Permissions::from_mode(mode))?;
        drop(file);
        fs::rename(&temp, destination).map_err(|error| permission_error(parent, error))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn permission_error(parent: &Path, error: std::io::Error) -> UpdateError {
    if error.kind() == std::io::ErrorKind::PermissionDenied {
        UpdateError::Install(format!(
            "sin permisos para escribir en {}. Descarga la nueva versión manualmente",
            parent.display()
        ))
    } else {
        UpdateError::Install(format!("no se pudo reemplazar el archivo: {error}"))
    }
}

async fn apply_deb(
    _target: &InstallTarget,
    update: &AvailableUpdate,
    archive: &Path,
    work_dir: &Path,
) -> Result<InstallResult, UpdateError> {
    let Some(asset) = &update.asset else {
        return Err(UpdateError::Unsupported);
    };
    if asset.kind != AssetKind::Deb {
        return Err(UpdateError::Unsupported);
    }

    // apt-get necesita leer el .deb aunque baje privilegios a `_apt`; se copia
    // a un directorio temporal legible y se conserva si falla para que el
    // usuario pueda instalarlo a mano.
    let temp_dir = std::env::temp_dir().join(format!("upr-proxy-update-{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir)?;
    fs::set_permissions(&temp_dir, fs::Permissions::from_mode(0o755))?;
    let deb_path = temp_dir.join(&asset.name);
    fs::copy(archive, &deb_path)?;
    fs::set_permissions(&deb_path, fs::Permissions::from_mode(0o644))?;
    let deb_display = deb_path.display().to_string();
    let manual = format!("sudo apt install \"{deb_display}\"");

    let _ = work_dir;
    let deb_for_task = deb_path.clone();
    let outcome = tokio::task::spawn_blocking(move || {
        Command::new("pkexec")
            .args([
                "env",
                "DEBIAN_FRONTEND=noninteractive",
                "apt-get",
                "install",
                "-y",
            ])
            .arg(&deb_for_task)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
    })
    .await
    .map_err(|error| UpdateError::Install(error.to_string()))?;

    match outcome {
        Ok(status) if status.success() => {
            let _ = fs::remove_dir_all(&temp_dir);
            let exe = PathBuf::from("/usr/bin/upr-proxy-desktop");
            if !exe.exists() {
                return Err(UpdateError::Install(
                    "el paquete se instaló pero no se encontró /usr/bin/upr-proxy-desktop"
                        .to_string(),
                ));
            }
            Ok(InstallResult::Relaunch(exe))
        }
        Ok(status) => {
            let code = status.code().unwrap_or(-1);
            Err(UpdateError::Install(format!(
                "la instalación del .deb no se completó (código {code}). Puedes instalarla manualmente con: {manual}"
            )))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Err(UpdateError::Install(
            format!("no se encontró pkexec; instala el paquete manualmente con: {manual}"),
        )),
        Err(error) => Err(UpdateError::Install(format!(
            "no se pudo ejecutar pkexec ({error}); instala manualmente con: {manual}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_deb_and_tar_layouts() {
        assert_eq!(
            classify(Path::new("/usr/lib/upr-proxy/upr-proxy-desktop")),
            (InstallMethod::LinuxDeb, None)
        );
        assert_eq!(
            classify(Path::new("/home/u/.local/bin/upr-proxy-desktop")),
            (
                InstallMethod::LinuxTar,
                Some(PathBuf::from("/home/u/.local"))
            )
        );
        assert_eq!(
            classify(Path::new("/opt/app/upr-proxy-desktop")),
            (InstallMethod::Manual, None)
        );
    }

    #[test]
    fn replaces_binaries_atomically_in_user_prefix() {
        let base = std::env::temp_dir().join(format!("upr-linux-apply-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let prefix = base.join("prefix");
        fs::create_dir_all(prefix.join("bin")).unwrap();
        fs::create_dir_all(prefix.join("share/applications")).unwrap();
        fs::create_dir_all(prefix.join("share/icons/hicolor/256x256/apps")).unwrap();
        fs::write(prefix.join("bin/upr-proxy-desktop"), b"viejo").unwrap();
        fs::write(prefix.join("bin/upr-proxy-cli"), b"viejo-cli").unwrap();
        fs::write(
            prefix.join("share/applications/upr-proxy.desktop"),
            b"viejo acceso",
        )
        .unwrap();

        let staging = base.join("staging");
        let root = staging.join("upr-proxy-desktop-linux-x86_64");
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::create_dir_all(root.join("share/applications")).unwrap();
        fs::create_dir_all(root.join("share/icons/hicolor/256x256/apps")).unwrap();
        fs::write(root.join("bin/upr-proxy-desktop"), b"nuevo").unwrap();
        fs::write(root.join("bin/upr-proxy-cli"), b"nuevo-cli").unwrap();
        fs::write(
            root.join("share/applications/upr-proxy.desktop.in"),
            "[Desktop Entry]\nExec=\"@EXEC@\"\nTryExec=@EXEC@\n",
        )
        .unwrap();
        fs::write(
            root.join("share/icons/hicolor/256x256/apps/upr-proxy.png"),
            b"png-nuevo",
        )
        .unwrap();
        let archive = base.join("paquete.tar.gz");
        {
            let file = fs::File::create(&archive).unwrap();
            let encoder = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
            let mut builder = tar::Builder::new(encoder);
            builder
                .append_dir_all("upr-proxy-desktop-linux-x86_64", &root)
                .unwrap();
            builder.into_inner().unwrap().finish().unwrap();
        }
        let _ = fs::remove_dir_all(&staging);

        let target = InstallTarget {
            os: Os::Linux,
            arch: Arch::X86_64,
            method: InstallMethod::LinuxTar,
            exe: prefix.join("bin/upr-proxy-desktop"),
            bundle: None,
            prefix: Some(prefix.clone()),
        };
        let payload = fs::read(&archive).unwrap();
        let update = AvailableUpdate {
            version: "1.1.0".to_string(),
            tag: "desktop-v1.1.0".to_string(),
            mandatory: false,
            notes: String::new(),
            published_at: "2026-12-24T00:00:00Z".to_string(),
            release_url: String::new(),
            asset: Some(crate::manifest::Asset {
                os: Os::Linux,
                arch: Arch::X86_64,
                kind: AssetKind::TarGz,
                name: "paquete.tar.gz".to_string(),
                size: payload.len() as u64,
                sha256: crate::manifest::sha256_hex(&payload),
                version_code: None,
                signature_prefix: None,
            }),
        };
        let work = base.join("work");
        let outcome = apply_tar(&target, &update, &archive, &work).unwrap();
        assert_eq!(
            outcome,
            InstallResult::Relaunch(prefix.join("bin/upr-proxy-desktop"))
        );
        assert_eq!(
            fs::read(prefix.join("bin/upr-proxy-desktop")).unwrap(),
            b"nuevo"
        );
        assert_eq!(
            fs::read(prefix.join("bin/upr-proxy-cli")).unwrap(),
            b"nuevo-cli"
        );
        let mode = fs::metadata(prefix.join("bin/upr-proxy-desktop"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o755);

        let exe = prefix.join("bin/upr-proxy-desktop");
        let desktop =
            fs::read_to_string(prefix.join("share/applications/upr-proxy.desktop")).unwrap();
        assert_eq!(
            desktop,
            format!(
                "[Desktop Entry]\nExec=\"{}\"\nTryExec={}\n",
                exe.display(),
                exe.display()
            )
        );
        let desktop_mode = fs::metadata(prefix.join("share/applications/upr-proxy.desktop"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(desktop_mode, 0o644);
        assert_eq!(
            fs::read(prefix.join("share/icons/hicolor/256x256/apps/upr-proxy.png")).unwrap(),
            b"png-nuevo"
        );
        let _ = fs::remove_dir_all(&base);
    }
}
