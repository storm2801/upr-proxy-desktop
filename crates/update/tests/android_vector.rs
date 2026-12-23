//! Verifica el mismo vector firmado que usan las pruebas JVM de Android.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use upr_proxy_update::UpdateError;
use upr_proxy_update::manifest::{ANDROID_PRODUCT, Arch, AssetKind, Os, verify_manifest_with_keys};

fn vector() -> serde_json::Value {
    serde_json::from_str(include_str!("fixtures/android-vector.json")).unwrap()
}

#[test]
fn shared_android_vector_verifies_and_selects_assets() {
    let vector = vector();
    let key_id = vector["key_id"].as_str().unwrap().to_string();
    let public_key = vector["public_key"].as_str().unwrap().to_string();
    let manifest_bytes = STANDARD
        .decode(vector["manifest_b64"].as_str().unwrap())
        .unwrap();
    let signature_bytes = STANDARD
        .decode(vector["signature_b64"].as_str().unwrap())
        .unwrap();

    let keys = [(key_id, public_key)];
    let manifest = verify_manifest_with_keys(&manifest_bytes, &signature_bytes, &keys).unwrap();
    assert_eq!(manifest.product, ANDROID_PRODUCT);
    assert_eq!(manifest.version, vector["expected"]["version"]);
    assert_eq!(manifest.tag, vector["expected"]["tag"]);
    assert!(manifest.mandatory);
    assert_eq!(manifest.assets.len(), 3);
    let asset = manifest
        .asset(upr_proxy_update::manifest::Selection {
            os: Os::Android,
            arch: Arch::Universal,
            kind: AssetKind::Apk,
        })
        .unwrap();
    assert_eq!(asset.name, vector["expected"]["main_apk"]);
    assert_eq!(asset.version_code, Some(70));
    let keyed = manifest
        .assets
        .iter()
        .find(|asset| asset.signature_prefix.as_deref() == Some("8e637c7c"))
        .unwrap();
    assert_eq!(keyed.name, vector["expected"]["keyed_apk"]);

    let mut tampered = manifest_bytes.clone();
    tampered[0] = b' ';
    assert_eq!(
        verify_manifest_with_keys(&tampered, &signature_bytes, &keys).unwrap_err(),
        UpdateError::InvalidSignature
    );
}

#[test]
fn shared_vector_rejects_tampering_and_wrong_product_rules() {
    let vector = vector();
    let key_id = vector["key_id"].as_str().unwrap().to_string();
    let public_key = vector["public_key"].as_str().unwrap().to_string();
    let manifest_bytes = STANDARD
        .decode(vector["manifest_b64"].as_str().unwrap())
        .unwrap();
    let signature_bytes = STANDARD
        .decode(vector["signature_b64"].as_str().unwrap())
        .unwrap();
    let needle = b"2.1.0";
    let position = manifest_bytes
        .windows(needle.len())
        .position(|window| window == needle)
        .unwrap();
    let mut tampered = manifest_bytes.clone();
    tampered[position + 2] = b'9';
    assert_eq!(
        verify_manifest_with_keys(&tampered, &signature_bytes, &[(key_id, public_key)])
            .unwrap_err(),
        UpdateError::InvalidSignature
    );
}
