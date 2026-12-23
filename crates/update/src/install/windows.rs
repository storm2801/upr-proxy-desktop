//! Aplicador de Windows: detecta instalación Inno Setup y lanza un ayudante
//! `.cmd` oculto que espera el cierre de la app, ejecuta el instalador en
//! silencio y relanza la app si el instalador terminó bien.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::install::{InstallMethod, InstallTarget};
use crate::manifest::{Arch, AssetKind, AvailableUpdate, Os};
use crate::{InstallResult, UpdateError};

const APP_ID: &str = "{8B4E6F7A-7E2D-4C9B-A1F5-6D3C9E8A0B21}_is1";
const EXE_NAME: &str = "upr-proxy-desktop.exe";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn hidden(mut command: Command) -> Command {
    use std::os::windows::process::CommandExt as _;
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

pub fn detect() -> InstallTarget {
    let exe = std::env::current_exe().unwrap_or_default();
    let arch = match std::env::consts::ARCH {
        "x86_64" => Arch::X86_64,
        "x86" => Arch::I686,
        "aarch64" => Arch::Aarch64,
        _ => Arch::X86_64,
    };
    let installed_dir = install_dir_for(&exe);
    let method = if installed_dir.is_some() {
        InstallMethod::WindowsSetup
    } else {
        InstallMethod::Manual
    };
    InstallTarget {
        os: Os::Windows,
        arch,
        method,
        exe,
        bundle: None,
        prefix: None,
    }
}

fn install_dir_for(exe: &Path) -> Option<PathBuf> {
    let parent = exe.parent()?;
    if !exe
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case(EXE_NAME))
    {
        return None;
    }
    let parent_norm = normalize(parent);
    let mut candidates: Vec<PathBuf> = Vec::new();
    for key in [
        format!(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\{APP_ID}"),
        format!(r"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\{APP_ID}"),
        format!(r"HKLM\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\{APP_ID}"),
        format!(r"HKCU\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\{APP_ID}"),
    ] {
        if let Some(location) = query_install_location(&key) {
            candidates.push(location);
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(PathBuf::from(local).join(r"Programs\UPR Proxy"));
    }
    if let Ok(program_files) = std::env::var("ProgramFiles") {
        candidates.push(PathBuf::from(program_files).join("UPR Proxy"));
    }
    if let Ok(program_files) = std::env::var("ProgramFiles(x86)") {
        candidates.push(PathBuf::from(program_files).join("UPR Proxy"));
    }

    candidates
        .into_iter()
        .find(|candidate| normalize(candidate) == parent_norm)
        .map(|_| parent.to_path_buf())
}

fn query_install_location(key: &str) -> Option<PathBuf> {
    for view in ["/reg:64", "/reg:32"] {
        let Ok(output) = hidden(Command::new("reg.exe"))
            .args(["query", key, "/v", "InstallLocation", view])
            .stdin(Stdio::null())
            .output()
        else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        for line in text.lines() {
            if let Some(index) = line.find("REG_SZ") {
                let value = line[index + "REG_SZ".len()..].trim();
                if !value.is_empty() {
                    return Some(PathBuf::from(value));
                }
            }
        }
    }
    None
}

fn normalize(path: &Path) -> String {
    let mut text = path.to_string_lossy().replace('/', "\\");
    if let Some(stripped) = text.strip_prefix(r"\\?\") {
        text = stripped.to_string();
    }
    while text.len() > 3 && text.ends_with('\\') {
        text.pop();
    }
    text.to_ascii_lowercase()
}

pub async fn apply(
    target: &InstallTarget,
    update: &AvailableUpdate,
    archive: &Path,
    work_dir: &Path,
) -> Result<InstallResult, UpdateError> {
    let Some(asset) = &update.asset else {
        return Err(UpdateError::Unsupported);
    };
    if asset.kind != AssetKind::SetupExe {
        return Err(UpdateError::Unsupported);
    }
    let _ = work_dir;

    let exe = if target.exe.as_os_str().is_empty() {
        std::env::current_exe().map_err(|error| {
            UpdateError::Install(format!(
                "no se pudo localizar el ejecutable actual: {error}"
            ))
        })?
    } else {
        target.exe.clone()
    };
    if !exe.is_file() {
        return Err(UpdateError::Install(
            "no se pudo localizar el ejecutable instalado".to_string(),
        ));
    }

    let temp_root = std::env::temp_dir();
    cleanup_old_helpers(&temp_root);
    let helper_dir = temp_root.join(format!(
        "upr-proxy-update-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&helper_dir)?;

    // El instalador y el ayudante van juntos en %TEMP%; el script usa %~dp0
    // para encontrarlo y no depende de argumentos con comillas.
    let installer = helper_dir.join(&asset.name);
    if let Err(error) = std::fs::copy(archive, &installer) {
        let _ = std::fs::remove_dir_all(&helper_dir);
        return Err(UpdateError::Install(format!(
            "no se pudo preparar el instalador: {error}"
        )));
    }

    let script_path = helper_dir.join("apply.cmd");
    let script = format!(
        "@echo off\r\nsetlocal enableextensions\r\nset \"APP_PID={pid}\"\r\nset \"INSTALLER=%~dp0{installer}\"\r\nset /a TRIES=0\r\n:wait\r\nset /a TRIES+=1\r\nif %TRIES% GTR 120 exit /b 1\r\ntasklist /FI \"PID eq %APP_PID%\" /NH 2>NUL | find \"%APP_PID%\" >NUL\r\nif not errorlevel 1 (\r\n  ping -n 2 127.0.0.1 >NUL\r\n  goto wait\r\n)\r\nstart \"\" /wait \"%INSTALLER%\" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /NOCANCEL\r\nif errorlevel 1 exit /b 1\r\nstart \"\" \"{exe}\"\r\nexit /b 0\r\n",
        pid = std::process::id(),
        installer = escape_batch(&asset.name),
        exe = escape_batch(&exe.to_string_lossy()),
    );
    std::fs::write(&script_path, script)?;

    let spawned = hidden(Command::new("cmd.exe"))
        .current_dir(&helper_dir)
        .args(["/D", "/Q", "/C", "apply.cmd"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match spawned {
        Ok(_) => Ok(InstallResult::ExitForHelper),
        Err(error) => {
            let _ = std::fs::remove_dir_all(&helper_dir);
            Err(UpdateError::Install(format!(
                "no se pudo iniciar el ayudante de instalación: {error}"
            )))
        }
    }
}

fn escape_batch(value: &str) -> String {
    value.replace('%', "%%")
}

fn cleanup_old_helpers(temp_root: &Path) {
    let Ok(entries) = std::fs::read_dir(temp_root) else {
        return;
    };
    let cutoff =
        std::time::SystemTime::now().checked_sub(std::time::Duration::from_secs(24 * 3600));
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !name.starts_with("upr-proxy-update-") {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_dir() {
            continue;
        }
        if let (Some(cutoff), Ok(modified)) = (cutoff, meta.modified())
            && modified < cutoff
        {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_windows_paths_for_comparison() {
        assert_eq!(
            normalize(Path::new(r"\\?\C:\Program Files\UPR Proxy\")),
            normalize(Path::new(r"c:/program files/upr proxy"))
        );
        assert_ne!(
            normalize(Path::new(r"C:\A\UPR Proxy")),
            normalize(Path::new(r"C:\A\UPR Proxy2"))
        );
    }

    #[test]
    fn escapes_percent_in_batch_paths() {
        assert_eq!(
            escape_batch(r"C:\Users\100%\upr-proxy-desktop.exe"),
            r"C:\Users\100%%\upr-proxy-desktop.exe"
        );
    }
}
