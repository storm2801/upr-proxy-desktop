//! Manifiesto firmado de la release.
//!
//! El manifiesto describe versión, notas, obligatoriedad del aviso y cada
//! artefacto con su tamaño y SHA-256. La firma Ed25519 se publica aparte en
//! `manifest.json.sig` y cubre los bytes exactos de `manifest.json`.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::UpdateError;
use crate::keys::PUBLIC_KEYS;
use crate::version::Version;

pub const SCHEMA: u32 = 1;
pub const PRODUCT: &str = "upr-proxy-desktop";
pub const ANDROID_PRODUCT: &str = "upr-proxy-android";
pub const RELEASE_REPO: &str = "storm2801/upr-proxy-desktop";
pub const ANDROID_RELEASE_REPO: &str = "storm2801/upr-proxy";
pub const RELEASES_LATEST_URL: &str =
    "https://github.com/storm2801/upr-proxy-desktop/releases/latest/download";
pub const RELEASES_DOWNLOAD_URL: &str =
    "https://github.com/storm2801/upr-proxy-desktop/releases/download";
pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;
pub const MAX_SIGNATURE_BYTES: usize = 4096;
pub const MAX_ASSET_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_NAME_LEN: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Macos,
    Windows,
    Linux,
    Android,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Arch {
    #[serde(rename = "x86_64")]
    X86_64,
    #[serde(rename = "i686")]
    I686,
    #[serde(rename = "aarch64")]
    Aarch64,
    #[serde(rename = "universal")]
    Universal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetKind {
    AppZip,
    Pkg,
    Dmg,
    SetupExe,
    PortableZip,
    Deb,
    TarGz,
    Apk,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    pub os: Os,
    pub arch: Arch,
    pub kind: AssetKind,
    pub name: String,
    pub size: u64,
    pub sha256: String,
    /// `versionCode` de Android; solo presente en artefactos APK.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_code: Option<u32>,
    /// Prefijo de 8 hexadecimales de la huella SHA-256 de la firma del APK.
    /// Los APK con prefijo distinto permiten actualizar instalaciones con
    /// otra clave de firma; el APK principal no lleva prefijo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature_prefix: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub schema: u32,
    pub product: String,
    pub version: String,
    pub tag: String,
    pub channel: String,
    pub published_at: String,
    pub mandatory: bool,
    pub notes: String,
    pub assets: Vec<Asset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SignatureFile {
    schema: u32,
    key_id: String,
    signature: String,
}

/// Selección de artefacto que necesita el cliente según su instalación.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub os: Os,
    pub arch: Arch,
    pub kind: AssetKind,
}

/// Actualización disponible lista para mostrar o descargar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvailableUpdate {
    pub version: String,
    pub tag: String,
    pub mandatory: bool,
    pub notes: String,
    pub published_at: String,
    pub release_url: String,
    /// Artefacto aplicable a esta instalación; `None` si solo se puede
    /// descargar manualmente (instalación portable o no gestionada).
    pub asset: Option<Asset>,
}

impl Manifest {
    /// Artefacto que corresponde exactamente a la selección pedida.
    pub fn asset(&self, selection: Selection) -> Option<&Asset> {
        self.assets.iter().find(|asset| {
            asset.os == selection.os && asset.arch == selection.arch && asset.kind == selection.kind
        })
    }

    pub fn release_url(&self) -> String {
        format!(
            "https://github.com/{RELEASE_REPO}/releases/tag/{}",
            self.tag
        )
    }

    /// Valida invariantes que no dependen de la firma.
    pub fn validate(&self) -> Result<(), UpdateError> {
        if self.schema != SCHEMA {
            return Err(UpdateError::InvalidManifest("esquema desconocido"));
        }
        if self.channel != "stable" {
            return Err(UpdateError::InvalidManifest("canal inesperado"));
        }

        let version: Version = self
            .version
            .parse()
            .map_err(|_| UpdateError::InvalidManifest("versión inválida"))?;
        let expected_tag = match self.product.as_str() {
            PRODUCT => format!("desktop-v{version}"),
            ANDROID_PRODUCT => format!("v{version}"),
            _ => return Err(UpdateError::InvalidManifest("producto inesperado")),
        };
        if self.tag != expected_tag {
            return Err(UpdateError::InvalidManifest(
                "la etiqueta no coincide con la versión",
            ));
        }
        if self.notes.len() > 32 * 1024 {
            return Err(UpdateError::InvalidManifest("notas demasiado largas"));
        }
        if self.published_at.is_empty() || self.published_at.len() > 64 {
            return Err(UpdateError::InvalidManifest(
                "fecha de publicación inválida",
            ));
        }
        if self.assets.is_empty() {
            return Err(UpdateError::InvalidManifest(
                "el manifiesto no lista artefactos",
            ));
        }

        let mut android_version_code: Option<u32> = None;
        for asset in &self.assets {
            validate_asset(asset)?;
            if self.product == ANDROID_PRODUCT {
                if asset.os != Os::Android
                    || asset.arch != Arch::Universal
                    || asset.kind != AssetKind::Apk
                    || !asset.name.ends_with(".apk")
                {
                    return Err(UpdateError::InvalidManifest(
                        "artefacto de Android inválido",
                    ));
                }
                let Some(code) = asset.version_code else {
                    return Err(UpdateError::InvalidManifest(
                        "falta versionCode en el artefacto APK",
                    ));
                };
                match android_version_code {
                    Some(expected) if expected != code => {
                        return Err(UpdateError::InvalidManifest(
                            "versionCode distinto entre APK",
                        ));
                    }
                    _ => android_version_code = Some(code),
                }
            } else if asset.os == Os::Android
                || asset.kind == AssetKind::Apk
                || asset.version_code.is_some()
                || asset.signature_prefix.is_some()
            {
                return Err(UpdateError::InvalidManifest(
                    "artefacto de Android en manifiesto de escritorio",
                ));
            }
        }

        for (index, asset) in self.assets.iter().enumerate() {
            let duplicate = self.assets[..index].iter().any(|other| {
                other.os == asset.os
                    && other.arch == asset.arch
                    && other.kind == asset.kind
                    && other.signature_prefix == asset.signature_prefix
            });
            if duplicate {
                return Err(UpdateError::InvalidManifest("artefacto duplicado"));
            }
        }
        Ok(())
    }
}

/// Valida un nombre de artefacto antes de usarlo en una URL o ruta.
pub fn validate_asset_name(name: &str) -> Result<(), UpdateError> {
    let valid = !name.is_empty()
        && name.len() <= MAX_NAME_LEN
        && name.as_bytes()[0].is_ascii_alphanumeric()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        && !name.contains("..");
    if valid {
        Ok(())
    } else {
        Err(UpdateError::InvalidManifest("nombre de artefacto inválido"))
    }
}

fn validate_asset(asset: &Asset) -> Result<(), UpdateError> {
    validate_asset_name(&asset.name)?;
    if asset.size == 0 || asset.size > MAX_ASSET_BYTES {
        return Err(UpdateError::InvalidManifest(
            "tamaño de artefacto fuera de rango",
        ));
    }
    let sha_ok = asset.sha256.len() == 64
        && asset
            .sha256
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !sha_ok {
        return Err(UpdateError::InvalidManifest(
            "SHA-256 del artefacto inválido",
        ));
    }
    if asset.version_code == Some(0) {
        return Err(UpdateError::InvalidManifest(
            "versionCode del artefacto inválido",
        ));
    }
    if let Some(prefix) = &asset.signature_prefix {
        let valid_prefix = prefix.len() == 8
            && prefix
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if !valid_prefix {
            return Err(UpdateError::InvalidManifest(
                "prefijo de firma del artefacto inválido",
            ));
        }
    }
    Ok(())
}

/// Verifica la firma del manifiesto de escritorio con las claves embebidas.
pub fn verify_manifest(
    manifest_bytes: &[u8],
    signature_bytes: &[u8],
) -> Result<Manifest, UpdateError> {
    let keys: Vec<(String, String)> = PUBLIC_KEYS
        .iter()
        .map(|(id, key)| ((*id).to_string(), (*key).to_string()))
        .collect();
    let manifest = verify_manifest_with_keys(manifest_bytes, signature_bytes, &keys)?;
    if manifest.product != PRODUCT {
        return Err(UpdateError::InvalidManifest("producto inesperado"));
    }
    Ok(manifest)
}

/// Verifica la firma con un conjunto explícito de claves y valida el
/// manifiesto para el producto que declara.
pub fn verify_manifest_with_keys(
    manifest_bytes: &[u8],
    signature_bytes: &[u8],
    keys: &[(String, String)],
) -> Result<Manifest, UpdateError> {
    if manifest_bytes.is_empty() || manifest_bytes.len() > MAX_MANIFEST_BYTES {
        return Err(UpdateError::InvalidManifest(
            "tamaño de manifiesto inválido",
        ));
    }
    if signature_bytes.is_empty() || signature_bytes.len() > MAX_SIGNATURE_BYTES {
        return Err(UpdateError::InvalidSignature);
    }

    let sig_file: SignatureFile =
        serde_json::from_slice(signature_bytes).map_err(|_| UpdateError::InvalidSignature)?;
    if sig_file.schema != SCHEMA {
        return Err(UpdateError::InvalidSignature);
    }

    let Some((_, public_b64)) = keys.iter().find(|(id, _)| id == &sig_file.key_id) else {
        return Err(UpdateError::UnknownKey(sig_file.key_id));
    };

    let public_raw = STANDARD
        .decode(public_b64)
        .map_err(|_| UpdateError::InvalidSignature)?;
    let public_bytes: [u8; 32] = public_raw
        .as_slice()
        .try_into()
        .map_err(|_| UpdateError::InvalidSignature)?;
    let verifying_key =
        VerifyingKey::from_bytes(&public_bytes).map_err(|_| UpdateError::InvalidSignature)?;

    let sig_raw = STANDARD
        .decode(sig_file.signature)
        .map_err(|_| UpdateError::InvalidSignature)?;
    let sig_bytes: [u8; 64] = sig_raw
        .as_slice()
        .try_into()
        .map_err(|_| UpdateError::InvalidSignature)?;
    let signature = Signature::from_bytes(&sig_bytes);

    verifying_key
        .verify_strict(manifest_bytes, &signature)
        .map_err(|_| UpdateError::InvalidSignature)?;

    let manifest: Manifest = serde_json::from_slice(manifest_bytes)
        .map_err(|_| UpdateError::InvalidManifest("JSON inválido"))?;
    manifest.validate()?;
    Ok(manifest)
}

/// Calcula el SHA-256 en hexadecimal minúscula de unos bytes.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// Convierte bytes a hexadecimal minúscula.
pub fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

#[cfg(test)]
pub(crate) mod test_support {
    use ed25519_dalek::{Signer, SigningKey};
    use serde_json::json;

    use super::*;

    pub const TEST_KEY_ID: &str = "test-key";

    pub fn signing_key() -> SigningKey {
        SigningKey::from_bytes(&[7u8; 32])
    }

    pub fn public_key_b64() -> String {
        STANDARD.encode(signing_key().verifying_key().to_bytes())
    }

    pub fn keys() -> Vec<(String, String)> {
        vec![(TEST_KEY_ID.to_string(), public_key_b64())]
    }

    pub fn manifest() -> Manifest {
        let payload = b"binario de prueba";
        Manifest {
            schema: SCHEMA,
            product: PRODUCT.to_string(),
            version: "1.1.0".to_string(),
            tag: "desktop-v1.1.0".to_string(),
            channel: "stable".to_string(),
            published_at: "2026-12-24T00:00:00Z".to_string(),
            mandatory: false,
            notes: "Notas de prueba.".to_string(),
            assets: vec![
                Asset {
                    os: Os::Linux,
                    arch: Arch::X86_64,
                    kind: AssetKind::TarGz,
                    name: "upr-proxy-desktop-linux-x86_64.tar.gz".to_string(),
                    size: payload.len() as u64,
                    sha256: sha256_hex(payload),
                    version_code: None,
                    signature_prefix: None,
                },
                Asset {
                    os: Os::Linux,
                    arch: Arch::X86_64,
                    kind: AssetKind::Deb,
                    name: "upr-proxy-desktop_1.1.0_amd64.deb".to_string(),
                    size: payload.len() as u64,
                    sha256: sha256_hex(payload),
                    version_code: None,
                    signature_prefix: None,
                },
                Asset {
                    os: Os::Macos,
                    arch: Arch::Universal,
                    kind: AssetKind::AppZip,
                    name: "UPR-Proxy-1.1.0-macos.zip".to_string(),
                    size: payload.len() as u64,
                    sha256: sha256_hex(payload),
                    version_code: None,
                    signature_prefix: None,
                },
                Asset {
                    os: Os::Windows,
                    arch: Arch::X86_64,
                    kind: AssetKind::SetupExe,
                    name: "UPR-Proxy-1.1.0-windows-setup.exe".to_string(),
                    size: payload.len() as u64,
                    sha256: sha256_hex(payload),
                    version_code: None,
                    signature_prefix: None,
                },
            ],
        }
    }

    pub fn signed(manifest: &Manifest) -> (Vec<u8>, Vec<u8>) {
        let bytes = serde_json::to_vec(manifest).unwrap();
        let signature = signing_key().sign(&bytes);
        let sig_json = json!({
            "schema": SCHEMA,
            "key_id": TEST_KEY_ID,
            "signature": STANDARD.encode(signature.to_bytes()),
        });
        (bytes, serde_json::to_vec(&sig_json).unwrap())
    }
}

#[cfg(test)]
mod tests {
    use ed25519_dalek::{Signer as _, SigningKey};

    use super::test_support::*;
    use super::*;
    use crate::keys::ANDROID_PUBLIC_KEYS;

    #[test]
    fn embedded_ed25519_public_keys_are_valid() {
        for (id, key) in PUBLIC_KEYS.iter().chain(ANDROID_PUBLIC_KEYS.iter()) {
            let raw = STANDARD
                .decode(key)
                .unwrap_or_else(|_| panic!("clave base64 inválida: {id}"));
            let bytes: [u8; 32] = raw
                .as_slice()
                .try_into()
                .unwrap_or_else(|_| panic!("clave de 32 bytes esperada: {id}"));
            VerifyingKey::from_bytes(&bytes)
                .unwrap_or_else(|_| panic!("clave Ed25519 inválida: {id}"));
        }
    }

    #[test]
    fn accepts_valid_signature() {
        let manifest = manifest();
        let (bytes, sig) = signed(&manifest);
        let verified = verify_manifest_with_keys(&bytes, &sig, &keys()).unwrap();
        assert_eq!(verified, manifest);
    }

    #[test]
    fn rejects_tampered_manifest() {
        let manifest = manifest();
        let (mut bytes, sig) = signed(&manifest);
        let position = bytes.iter().position(|b| *b == b'1').unwrap();
        bytes[position] = b'2';
        assert_eq!(
            verify_manifest_with_keys(&bytes, &sig, &keys()).unwrap_err(),
            UpdateError::InvalidSignature
        );
    }

    #[test]
    fn rejects_other_key() {
        let manifest = manifest();
        let (bytes, mut sig) = signed(&manifest);
        let other = SigningKey::from_bytes(&[9u8; 32]);
        let signature = other.sign(&bytes);
        let mut sig_json: serde_json::Value = serde_json::from_slice(&sig).unwrap();
        sig_json["signature"] = serde_json::Value::String(STANDARD.encode(signature.to_bytes()));
        sig = serde_json::to_vec(&sig_json).unwrap();
        assert_eq!(
            verify_manifest_with_keys(&bytes, &sig, &keys()).unwrap_err(),
            UpdateError::InvalidSignature
        );
    }

    #[test]
    fn rejects_unknown_key_and_bad_schema() {
        let manifest = manifest();
        let (bytes, sig) = signed(&manifest);
        assert_eq!(
            verify_manifest_with_keys(&bytes, &sig, &[]).unwrap_err(),
            UpdateError::UnknownKey(TEST_KEY_ID.to_string())
        );
        let mut sig_json: serde_json::Value = serde_json::from_slice(&sig).unwrap();
        sig_json["schema"] = serde_json::json!(2);
        let bad_sig = serde_json::to_vec(&sig_json).unwrap();
        assert_eq!(
            verify_manifest_with_keys(&bytes, &bad_sig, &keys()).unwrap_err(),
            UpdateError::InvalidSignature
        );
    }

    #[test]
    fn signed_manifest_still_validates_invariants() {
        let mut manifest = manifest();
        manifest.tag = "desktop-v9.9.9".to_string();
        let (bytes, sig) = signed(&manifest);
        assert_eq!(
            verify_manifest_with_keys(&bytes, &sig, &keys()).unwrap_err(),
            UpdateError::InvalidManifest("la etiqueta no coincide con la versión")
        );

        let mut manifest = self::manifest();
        manifest.assets[0].name = "../evil.tar.gz".to_string();
        let (bytes, sig) = signed(&manifest);
        assert_eq!(
            verify_manifest_with_keys(&bytes, &sig, &keys()).unwrap_err(),
            UpdateError::InvalidManifest("nombre de artefacto inválido")
        );

        let mut manifest = self::manifest();
        manifest.assets.push(manifest.assets[0].clone());
        let (bytes, sig) = signed(&manifest);
        assert_eq!(
            verify_manifest_with_keys(&bytes, &sig, &keys()).unwrap_err(),
            UpdateError::InvalidManifest("artefacto duplicado")
        );
    }

    #[test]
    fn selects_asset_by_os_arch_and_kind() {
        let manifest = manifest();
        let deb = manifest
            .asset(Selection {
                os: Os::Linux,
                arch: Arch::X86_64,
                kind: AssetKind::Deb,
            })
            .unwrap();
        assert!(deb.name.ends_with("_amd64.deb"));
        assert!(
            manifest
                .asset(Selection {
                    os: Os::Linux,
                    arch: Arch::Aarch64,
                    kind: AssetKind::Deb,
                })
                .is_none()
        );
        assert_eq!(
            manifest.release_url(),
            "https://github.com/storm2801/upr-proxy-desktop/releases/tag/desktop-v1.1.0"
        );
    }

    #[test]
    fn rejects_oversized_or_short_manifest() {
        let big = vec![b' '; MAX_MANIFEST_BYTES + 1];
        assert!(verify_manifest_with_keys(&big, b"{}", &keys()).is_err());
        assert!(verify_manifest_with_keys(&[], b"{}", &keys()).is_err());
    }
}
