//! Extracción segura de paquetes `.tar.gz`.
//!
//! Se rechazan rutas absolutas, `..`, enlaces simbólicos, dispositivos y
//! cualquier entrada que no sea un directorio o un archivo regular. También se
//! limitan el número de entradas y el tamaño descomprimido.

use std::fs::{self, File};
use std::path::{Component, Path, PathBuf};

use flate2::read::GzDecoder;

use crate::UpdateError;

pub const MAX_UNPACKED_BYTES: u64 = 256 * 1024 * 1024;
pub const MAX_UNPACKED_ENTRIES: usize = 10_000;

/// Extrae `archive` dentro de `dest`, que debe estar vacío o no existir.
pub fn extract_tar_gz(archive: &Path, dest: &Path) -> Result<(), UpdateError> {
    fs::create_dir_all(dest)?;
    let file = File::open(archive)?;
    let decoder = GzDecoder::new(file);
    let mut tar = tar::Archive::new(decoder);

    let mut total: u64 = 0;
    let mut entries: usize = 0;

    for entry in tar.entries()? {
        let mut entry = entry?;
        entries += 1;
        if entries > MAX_UNPACKED_ENTRIES {
            return Err(UpdateError::Install(
                "el paquete contiene demasiados archivos".to_string(),
            ));
        }

        let path = entry.path()?.into_owned();
        let relative = validate_relative(&path)?;
        let kind = entry.header().entry_type();

        match kind {
            tar::EntryType::Directory => {
                fs::create_dir_all(dest.join(relative))?;
            }
            tar::EntryType::Regular | tar::EntryType::Continuous => {
                let size = entry.size();
                total = total.checked_add(size).ok_or_else(|| {
                    UpdateError::Install("tamaño de paquete inválido".to_string())
                })?;
                if total > MAX_UNPACKED_BYTES {
                    return Err(UpdateError::TooLarge);
                }
                let out_path = dest.join(relative);
                if let Some(parent) = out_path.parent() {
                    fs::create_dir_all(parent)?;
                }
                let mut out = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&out_path)?;
                std::io::copy(&mut entry, &mut out)?;
            }
            _ => {
                return Err(UpdateError::Install(
                    "el paquete contiene una entrada no permitida".to_string(),
                ));
            }
        }
    }

    Ok(())
}

fn validate_relative(path: &Path) -> Result<PathBuf, UpdateError> {
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => clean.push(part),
            _ => {
                return Err(UpdateError::Install(
                    "el paquete contiene una ruta no permitida".to_string(),
                ));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(UpdateError::Install(
            "el paquete contiene una ruta vacía".to_string(),
        ));
    }
    Ok(clean)
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use flate2::Compression;
    use flate2::write::GzEncoder;

    use super::*;

    fn tar_gz(entries: &[(&str, &[u8], bool)]) -> Vec<u8> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
        {
            let mut builder = tar::Builder::new(&mut encoder);
            for (name, content, directory) in entries {
                let mut header = tar::Header::new_gnu();
                header.set_size(content.len() as u64);
                header.set_mode(0o644);
                header.set_cksum();
                let entry_type = if *directory {
                    header.set_entry_type(tar::EntryType::Directory);
                    tar::EntryType::Directory
                } else {
                    tar::EntryType::Regular
                };
                let _ = entry_type;
                if *directory {
                    let mut dir_header = tar::Header::new_gnu();
                    dir_header.set_entry_type(tar::EntryType::Directory);
                    dir_header.set_size(0);
                    dir_header.set_mode(0o755);
                    dir_header.set_cksum();
                    builder.append_data(&mut dir_header, name, &[][..]).unwrap();
                } else {
                    builder.append_data(&mut header, name, *content).unwrap();
                }
            }
            builder.finish().unwrap();
        }
        encoder.finish().unwrap()
    }

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("upr-archive-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn extracts_regular_files_and_directories() {
        let dir = temp_dir("ok");
        let archive = dir.join("pkg.tar.gz");
        fs::write(
            &archive,
            tar_gz(&[
                ("pkg/", b"", true),
                ("pkg/bin/herramienta", b"contenido", false),
            ]),
        )
        .unwrap();
        let dest = dir.join("out");
        extract_tar_gz(&archive, &dest).unwrap();
        assert_eq!(
            fs::read(dest.join("pkg/bin/herramienta")).unwrap(),
            b"contenido"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// Construye un tar crudo para poder incluir rutas maliciosas que el
    /// constructor seguro de `tar` rechaza al crear el archivo.
    fn raw_tar(entries: &[(&[u8], &[u8], u8)]) -> Vec<u8> {
        let mut tar = Vec::new();
        for (name, content, typeflag) in entries {
            let mut header = [0u8; 512];
            let name_end = name.len().min(100);
            header[..name_end].copy_from_slice(&name[..name_end]);
            header[100..108].copy_from_slice(b"0000644\0");
            header[108..116].copy_from_slice(b"0000000\0");
            header[116..124].copy_from_slice(b"0000000\0");
            let size = format!("{:011o}\0", content.len());
            header[124..136].copy_from_slice(size.as_bytes());
            header[136..148].copy_from_slice(b"00000000000\0");
            header[148..156].copy_from_slice(b"        ");
            header[156] = *typeflag;
            header[257..263].copy_from_slice(b"ustar\0");
            header[263..265].copy_from_slice(b"00");
            let checksum: u32 = header.iter().map(|byte| u32::from(*byte)).sum();
            let checksum_text = format!("{checksum:06o}\0 ");
            header[148..156].copy_from_slice(checksum_text.as_bytes());
            tar.extend_from_slice(&header);
            tar.extend_from_slice(content);
            let padding = (512 - (content.len() % 512)) % 512;
            tar.extend(std::iter::repeat_n(0u8, padding));
        }
        tar.extend_from_slice(&[0u8; 1024]);
        let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(&tar).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn rejects_parent_directory_traversal() {
        let dir = temp_dir("dotdot");
        let archive = dir.join("evil.tar.gz");
        fs::write(&archive, raw_tar(&[(b"../evil", b"x", b'0')])).unwrap();
        let error = extract_tar_gz(&archive, &dir.join("out")).unwrap_err();
        assert!(matches!(error, UpdateError::Install(_)));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_absolute_paths() {
        let dir = temp_dir("abs");
        let archive = dir.join("evil.tar.gz");
        fs::write(&archive, raw_tar(&[(b"/tmp/evil", b"x", b'0')])).unwrap();
        let error = extract_tar_gz(&archive, &dir.join("out")).unwrap_err();
        assert!(matches!(error, UpdateError::Install(_)));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_symlinks() {
        let dir = temp_dir("symlink");
        let archive = dir.join("evil.tar.gz");
        let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
        {
            let mut builder = tar::Builder::new(&mut encoder);
            let mut header = tar::Header::new_gnu();
            header.set_entry_type(tar::EntryType::Symlink);
            header.set_size(0);
            header.set_mode(0o777);
            builder
                .append_link(&mut header, "pkg/link", "/etc/passwd")
                .unwrap();
            builder.finish().unwrap();
        }
        fs::write(&archive, encoder.finish().unwrap()).unwrap();
        let error = extract_tar_gz(&archive, &dir.join("out")).unwrap_err();
        assert!(matches!(error, UpdateError::Install(_)));
        let _ = fs::remove_dir_all(&dir);
    }
}
