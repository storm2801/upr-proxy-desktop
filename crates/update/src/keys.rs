//! Claves públicas Ed25519 del manifiesto de actualizaciones.
//!
//! Las claves privadas nunca viven en el repositorio: solo existen en el
//! secreto `UPDATE_SIGNING_KEY` de GitHub Actions. Para rotar una clave hay
//! que publicar antes una versión que incluya la clave nueva aquí.
//!
//! Cada entrada es `(key_id, clave pública cruda de 32 bytes en base64)`.

pub const PUBLIC_KEYS: &[(&str, &str)] = &[
    (
        "desktop-2026-01",
        "Ti3Sh7iA0Y254YlqSqjOUqapFVuQoRS3nn9WE2BqUxc=",
    ),
    (
        "desktop-2027-01",
        "zuaq9CALr7+yMdQD1OIrXX3dc/xyj0b3b7Ep18H2TLk=",
    ),
];

/// Claves públicas de los manifiestos de la app Android. Solo las usa la
/// herramienta de firma/verificación de releases; el cliente de escritorio no
/// las consulta.
pub const ANDROID_PUBLIC_KEYS: &[(&str, &str)] = &[
    (
        "android-2026-01",
        "/9ujk5ZcUT+eQraAi+jHMwv/QHIVmUFqu5msS0PizJg=",
    ),
    (
        "android-2027-01",
        "bN1EhtS/J2VsUmsYUnL4rx2CdFT6SoBSHo1Y/pojG8Y=",
    ),
];
