//! Herramienta para generar, firmar y verificar el manifiesto de release.
//!
//! Uso:
//!   upr-proxy-manifest generate --release-dir dist --version 1.1.0 \
//!       [--published-at 2026-12-24T00:00:00Z] [--notes "..." | --notes-file FILE] \
//!       [--mandatory]
//!   upr-proxy-manifest sign --manifest dist/manifest.json \
//!       --key-id desktop-2026-01 [--key-file clave.pem]
//!   upr-proxy-manifest verify --manifest dist/manifest.json --sig dist/manifest.json.sig
//!
//! La clave privada puede venir de `--key-file` o de la variable de entorno
//! `UPDATE_SIGNING_KEY` (PEM PKCS#8 en texto o en base64). Nunca se imprime.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signer as _, SigningKey};

use upr_proxy_update::keys::{ANDROID_PUBLIC_KEYS, PUBLIC_KEYS};
use upr_proxy_update::manifest::{
    ANDROID_PRODUCT, Arch, Asset, AssetKind, Manifest, Os, PRODUCT, SCHEMA, validate_asset_name,
    verify_manifest_with_keys,
};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = arguments.first().map(String::as_str) else {
        return Err(usage());
    };
    let options = parse_options(&arguments[1..])?;
    match command {
        "generate" => generate(&options),
        "sign" => sign(&options),
        "verify" => verify(&options),
        "-h" | "--help" | "help" => {
            println!("{}", usage());
            Ok(())
        }
        other => Err(format!("subcomando desconocido: {other}\n{}", usage())),
    }
}

fn usage() -> String {
    "uso: upr-proxy-manifest <generate|sign|verify> [opciones]\n\
     \x20 generate --release-dir DIR --version X.Y.Z [--product desktop|android] [--version-code N]\n\
     \x20          [--published-at FECHA] [--notes TEXTO] [--notes-file ARCHIVO] [--mandatory]\n\
     \x20 sign --manifest ARCHIVO --key-id ID [--key-file PEM] [--out ARCHIVO.sig]\n\
     \x20 verify --manifest ARCHIVO --sig ARCHIVO.sig"
        .to_string()
}

fn keys_for_product(product: &str) -> Result<Vec<(String, String)>, String> {
    let source = match product {
        PRODUCT => PUBLIC_KEYS,
        ANDROID_PRODUCT => ANDROID_PUBLIC_KEYS,
        _ => return Err(format!("producto desconocido: {product}")),
    };
    Ok(source
        .iter()
        .map(|(id, key)| ((*id).to_string(), (*key).to_string()))
        .collect())
}

fn parse_options(args: &[String]) -> Result<Vec<(String, String)>, String> {
    let mut options = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if !arg.starts_with("--") {
            return Err(format!("argumento inesperado: {arg}"));
        }
        let name = arg.trim_start_matches("--").to_string();
        if name == "mandatory" {
            options.push((name, "true".to_string()));
            index += 1;
            continue;
        }
        let Some(value) = args.get(index + 1) else {
            return Err(format!("falta el valor de --{name}"));
        };
        options.push((name, value.clone()));
        index += 2;
    }
    Ok(options)
}

fn option<'a>(options: &'a [(String, String)], name: &str) -> Option<&'a str> {
    options
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

fn required<'a>(options: &'a [(String, String)], name: &str) -> Result<&'a str, String> {
    option(options, name).ok_or_else(|| format!("falta --{name}"))
}

fn generate(options: &[(String, String)]) -> Result<(), String> {
    let release_dir = PathBuf::from(required(options, "release-dir")?);
    let version = required(options, "version")?.to_string();
    let version_parsed = version
        .parse::<upr_proxy_update::Version>()
        .map_err(|error| error.to_string())?;
    let product = match option(options, "product").unwrap_or("desktop") {
        "desktop" | PRODUCT => PRODUCT,
        "android" | ANDROID_PRODUCT => ANDROID_PRODUCT,
        other => return Err(format!("producto desconocido: {other}")),
    };
    let tag = if product == ANDROID_PRODUCT {
        format!("v{version_parsed}")
    } else {
        format!("desktop-v{version_parsed}")
    };
    let published_at = match option(options, "published-at") {
        Some(value) => value.to_string(),
        None => utc_now(),
    };
    let mandatory =
        option(options, "mandatory").is_some_and(|value| value.eq_ignore_ascii_case("true"));
    let notes = match option(options, "notes-file") {
        Some(path) => std::fs::read_to_string(path)
            .map_err(|error| format!("no se pudo leer {path}: {error}"))?,
        None => option(options, "notes").unwrap_or("").to_string(),
    };
    let output_dir = PathBuf::from(
        option(options, "output").unwrap_or_else(|| release_dir.to_str().unwrap_or("dist")),
    );
    std::fs::create_dir_all(&output_dir).map_err(|error| error.to_string())?;

    let assets = if product == ANDROID_PRODUCT {
        let version_code = required(options, "version-code")?
            .parse::<u32>()
            .map_err(|_| "--version-code debe ser un entero positivo".to_string())?;
        if version_code == 0 {
            return Err("--version-code debe ser mayor que cero".to_string());
        }
        collect_android_assets(&release_dir, &version, version_code)?
    } else {
        collect_assets(&release_dir, &version)?
    };
    let manifest = Manifest {
        schema: SCHEMA,
        product: product.to_string(),
        version,
        tag,
        channel: "stable".to_string(),
        published_at,
        mandatory,
        notes,
        assets,
    };
    manifest.validate().map_err(|error| error.to_string())?;

    let mut bytes = serde_json::to_vec_pretty(&manifest)
        .map_err(|error| format!("no se pudo serializar el manifiesto: {error}"))?;
    bytes.push(b'\n');
    let target = output_dir.join("manifest.json");
    write_atomic(&target, &bytes)?;
    println!(
        "manifiesto escrito en {} ({} artefactos, versión {})",
        target.display(),
        manifest.assets.len(),
        manifest.version
    );
    Ok(())
}

fn collect_assets(release_dir: &Path, version: &str) -> Result<Vec<Asset>, String> {
    // (nombre, os, arch, kind). El instalador de Windows sirve para x64 y x86.
    let specs: Vec<(String, Os, Arch, AssetKind)> = vec![
        (
            format!("UPR-Proxy-{version}-macos.zip"),
            Os::Macos,
            Arch::Universal,
            AssetKind::AppZip,
        ),
        (
            format!("UPR-Proxy-{version}-macos.pkg"),
            Os::Macos,
            Arch::Universal,
            AssetKind::Pkg,
        ),
        (
            format!("UPR-Proxy-{version}-macos.dmg"),
            Os::Macos,
            Arch::Universal,
            AssetKind::Dmg,
        ),
        (
            format!("UPR-Proxy-{version}-windows-setup.exe"),
            Os::Windows,
            Arch::X86_64,
            AssetKind::SetupExe,
        ),
        (
            format!("UPR-Proxy-{version}-windows-setup.exe"),
            Os::Windows,
            Arch::I686,
            AssetKind::SetupExe,
        ),
        (
            "upr-proxy-desktop-windows-x86_64.zip".to_string(),
            Os::Windows,
            Arch::X86_64,
            AssetKind::PortableZip,
        ),
        (
            "upr-proxy-desktop-windows-i686.zip".to_string(),
            Os::Windows,
            Arch::I686,
            AssetKind::PortableZip,
        ),
        (
            format!("upr-proxy-desktop_{version}_amd64.deb"),
            Os::Linux,
            Arch::X86_64,
            AssetKind::Deb,
        ),
        (
            format!("upr-proxy-desktop_{version}_arm64.deb"),
            Os::Linux,
            Arch::Aarch64,
            AssetKind::Deb,
        ),
        (
            "upr-proxy-desktop-linux-x86_64.tar.gz".to_string(),
            Os::Linux,
            Arch::X86_64,
            AssetKind::TarGz,
        ),
        (
            "upr-proxy-desktop-linux-aarch64.tar.gz".to_string(),
            Os::Linux,
            Arch::Aarch64,
            AssetKind::TarGz,
        ),
    ];

    let mut assets = Vec::with_capacity(specs.len());
    let mut missing = Vec::new();
    let mut hashes: std::collections::HashMap<String, (u64, String)> =
        std::collections::HashMap::new();

    for (name, os, arch, kind) in specs {
        validate_asset_name(&name).map_err(|error| error.to_string())?;
        let path = release_dir.join(&name);
        let (size, sha256) = match hashes.get(&name) {
            Some(cached) => cached.clone(),
            None => {
                if !path.is_file() {
                    missing.push(name.clone());
                    continue;
                }
                let digest = hash_file(&path).map_err(|error| format!("{name}: {error}"))?;
                hashes.insert(name.clone(), digest.clone());
                digest
            }
        };
        assets.push(Asset {
            os,
            arch,
            kind,
            name,
            size,
            sha256,
            version_code: None,
            signature_prefix: None,
        });
    }

    if !missing.is_empty() {
        return Err(format!(
            "faltan artefactos en {}: {}",
            release_dir.display(),
            missing.join(", ")
        ));
    }
    Ok(assets)
}

fn collect_android_assets(
    release_dir: &Path,
    version: &str,
    version_code: u32,
) -> Result<Vec<Asset>, String> {
    let main_name = format!("UPRProxy-{version}.apk");
    let mut names: Vec<(String, Option<String>)> = vec![(main_name.clone(), None)];
    let mut keyed: Vec<(String, String)> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(release_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name == main_name || !name.starts_with("UPRProxy-key") || !name.ends_with(".apk") {
                continue;
            }
            if !entry.path().is_file() {
                continue;
            }
            let prefix = name["UPRProxy-key".len()..name.len() - ".apk".len()].to_string();
            let valid = prefix.len() == 8
                && prefix
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
            if valid {
                keyed.push((name, prefix));
            }
        }
    }
    keyed.sort();
    names.extend(keyed.into_iter().map(|(name, prefix)| (name, Some(prefix))));

    let mut assets = Vec::with_capacity(names.len());
    let mut missing = Vec::new();
    for (name, signature_prefix) in names {
        validate_asset_name(&name).map_err(|error| error.to_string())?;
        let path = release_dir.join(&name);
        if !path.is_file() {
            missing.push(name.clone());
            continue;
        }
        let (size, sha256) = hash_file(&path).map_err(|error| format!("{name}: {error}"))?;
        assets.push(Asset {
            os: Os::Android,
            arch: Arch::Universal,
            kind: AssetKind::Apk,
            name,
            size,
            sha256,
            version_code: Some(version_code),
            signature_prefix,
        });
    }
    if !missing.is_empty() {
        return Err(format!(
            "faltan artefactos en {}: {}",
            release_dir.display(),
            missing.join(", ")
        ));
    }
    Ok(assets)
}

fn hash_file(path: &Path) -> Result<(u64, String), std::io::Error> {
    use sha2::Digest as _;
    use std::io::Read as _;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = sha2::Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut size = 0u64;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        size += read as u64;
    }
    Ok((size, upr_proxy_update::manifest::hex(&hasher.finalize())))
}

fn sign(options: &[(String, String)]) -> Result<(), String> {
    let manifest_path = PathBuf::from(required(options, "manifest")?);
    let key_id = required(options, "key-id")?.to_string();
    let manifest_bytes = std::fs::read(&manifest_path)
        .map_err(|error| format!("no se pudo leer {}: {error}", manifest_path.display()))?;
    let manifest: Manifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|error| format!("manifiesto JSON inválido: {error}"))?;
    let keys = keys_for_product(&manifest.product)?;
    manifest.validate().map_err(|error| error.to_string())?;

    let key_pem = load_key_material(options)?;
    let signing_key = parse_pkcs8_ed25519(&key_pem)?;
    let signature = signing_key.sign(&manifest_bytes);

    let sig_json = serde_json::json!({
        "schema": SCHEMA,
        "key_id": key_id,
        "signature": STANDARD.encode(signature.to_bytes()),
    });
    let mut sig_bytes = serde_json::to_vec_pretty(&sig_json)
        .map_err(|error| format!("no se pudo serializar la firma: {error}"))?;
    sig_bytes.push(b'\n');

    // Autoverificación con las claves embebidas en el binario: evita publicar
    // una firma que los clientes no podrán validar.
    verify_manifest_with_keys(&manifest_bytes, &sig_bytes, &keys)
        .map_err(|error| format!("la firma no verifica con las claves embebidas: {error}"))?;

    let out_path = option(options, "out")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let mut name = manifest_path.as_os_str().to_os_string();
            name.push(".sig");
            PathBuf::from(name)
        });
    write_atomic(&out_path, &sig_bytes)?;
    println!(
        "firma escrita en {} (key_id {})",
        out_path.display(),
        key_id
    );
    Ok(())
}

fn verify(options: &[(String, String)]) -> Result<(), String> {
    let manifest_path = PathBuf::from(required(options, "manifest")?);
    let sig_path = PathBuf::from(required(options, "sig")?);
    let manifest_bytes = std::fs::read(&manifest_path)
        .map_err(|error| format!("no se pudo leer {}: {error}", manifest_path.display()))?;
    let sig_bytes = std::fs::read(&sig_path)
        .map_err(|error| format!("no se pudo leer {}: {error}", sig_path.display()))?;
    let product = serde_json::from_slice::<serde_json::Value>(&manifest_bytes)
        .ok()
        .and_then(|value| value.get("product")?.as_str().map(str::to_string))
        .ok_or_else(|| "manifiesto sin campo product".to_string())?;
    let keys = keys_for_product(&product)?;
    let manifest = verify_manifest_with_keys(&manifest_bytes, &sig_bytes, &keys)
        .map_err(|error| error.to_string())?;
    println!(
        "firma válida: producto {} · versión {} ({})",
        manifest.product, manifest.version, manifest.tag
    );
    Ok(())
}

fn load_key_material(options: &[(String, String)]) -> Result<String, String> {
    if let Some(path) = option(options, "key-file") {
        return std::fs::read_to_string(path)
            .map_err(|error| format!("no se pudo leer la clave {path}: {error}"));
    }
    let raw = std::env::var("UPDATE_SIGNING_KEY")
        .map_err(|_| "falta --key-file o la variable UPDATE_SIGNING_KEY".to_string())?;
    let trimmed = raw.trim();
    if trimmed.contains("-----BEGIN") {
        Ok(trimmed.to_string())
    } else {
        let decoded = STANDARD
            .decode(trimmed)
            .map_err(|_| "UPDATE_SIGNING_KEY no es PEM válido ni base64".to_string())?;
        String::from_utf8(decoded)
            .map_err(|_| "UPDATE_SIGNING_KEY no contiene texto PEM válido".to_string())
    }
}

fn parse_pkcs8_ed25519(pem: &str) -> Result<SigningKey, String> {
    let body: String = pem
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with("-----") && !line.is_empty())
        .collect();
    let der = STANDARD
        .decode(body)
        .map_err(|_| "la clave PEM no es base64 válido".to_string())?;
    const PREFIX: &[u8] = &[
        0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04,
        0x20,
    ];
    if der.len() < 48 || &der[..16] != PREFIX {
        return Err("la clave no es una clave privada Ed25519 PKCS#8".to_string());
    }
    let seed: [u8; 32] = der[16..48]
        .try_into()
        .map_err(|_| "clave Ed25519 inválida".to_string())?;
    Ok(SigningKey::from_bytes(&seed))
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let tmp = path.with_extension(format!(
        "{}.tmp-{}",
        path.extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("tmp"),
        std::process::id()
    ));
    std::fs::write(&tmp, bytes).map_err(|error| error.to_string())?;
    match std::fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(error) if path.exists() => {
            std::fs::remove_file(path).map_err(|error| error.to_string())?;
            std::fs::rename(&tmp, path).map_err(|error| error.to_string())?;
            let _ = error;
            Ok(())
        }
        Err(error) => Err(error.to_string()),
    }
}

/// Fecha actual en UTC con formato `YYYY-MM-DDTHH:MM:SSZ`.
fn utc_now() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let days = (seconds / 86_400) as i64;
    let second_of_day = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        second_of_day / 3600,
        (second_of_day % 3600) / 60,
        second_of_day % 60
    )
}

fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = (z - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_utc_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_723), (2024, 1, 1));
        assert_eq!(civil_from_days(20_088), (2024, 12, 31));
        assert_eq!(civil_from_days(20_000), (2024, 10, 4));
        assert!(utc_now().ends_with('Z'));
        assert_eq!(utc_now().len(), 20);
    }

    #[test]
    fn parses_pkcs8_ed25519() {
        let seed = [42u8; 32];
        let mut der = vec![
            0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22,
            0x04, 0x20,
        ];
        der.extend_from_slice(&seed);
        let pem = format!(
            "-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----\n",
            STANDARD.encode(&der)
        );
        let key = parse_pkcs8_ed25519(&pem).unwrap();
        assert_eq!(key.to_bytes(), seed);
        assert!(parse_pkcs8_ed25519("no es una clave").is_err());
    }

    #[test]
    fn generates_manifest_with_all_assets() {
        let dir = std::env::temp_dir().join(format!(
            "upr-manifest-cli-{}-{}",
            std::process::id(),
            utc_now().replace(':', "-")
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let version = "9.9.9";
        let names = [
            format!("UPR-Proxy-{version}-macos.zip"),
            format!("UPR-Proxy-{version}-macos.pkg"),
            format!("UPR-Proxy-{version}-macos.dmg"),
            format!("UPR-Proxy-{version}-windows-setup.exe"),
            "upr-proxy-desktop-windows-x86_64.zip".to_string(),
            "upr-proxy-desktop-windows-i686.zip".to_string(),
            format!("upr-proxy-desktop_{version}_amd64.deb"),
            format!("upr-proxy-desktop_{version}_arm64.deb"),
            "upr-proxy-desktop-linux-x86_64.tar.gz".to_string(),
            "upr-proxy-desktop-linux-aarch64.tar.gz".to_string(),
        ];
        for name in &names {
            std::fs::write(dir.join(name), b"contenido de prueba").unwrap();
        }
        let options = vec![
            ("release-dir".to_string(), dir.to_string_lossy().to_string()),
            ("version".to_string(), version.to_string()),
            (
                "published-at".to_string(),
                "2026-12-24T00:00:00Z".to_string(),
            ),
            ("notes".to_string(), "Notas".to_string()),
        ];
        generate(&options).unwrap();
        let manifest: Manifest =
            serde_json::from_slice(&std::fs::read(dir.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(manifest.assets.len(), 11);
        assert_eq!(
            manifest
                .asset(upr_proxy_update::Selection {
                    os: Os::Windows,
                    arch: Arch::I686,
                    kind: AssetKind::SetupExe,
                })
                .unwrap()
                .name,
            format!("UPR-Proxy-{version}-windows-setup.exe")
        );
        assert!(
            manifest
                .asset(upr_proxy_update::Selection {
                    os: Os::Windows,
                    arch: Arch::X86_64,
                    kind: AssetKind::SetupExe,
                })
                .is_some()
        );
        // Falta un artefacto: debe fallar.
        std::fs::remove_file(dir.join("upr-proxy-desktop-linux-aarch64.tar.gz")).unwrap();
        let error = generate(&options).unwrap_err();
        assert!(error.contains("upr-proxy-desktop-linux-aarch64.tar.gz"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
