//! Credenciales en el llavero del sistema.
//!
//! Nunca se escriben en texto plano en el disco: van al llavero del SO
//! (Keychain en macOS, Credential Manager en Windows, Secret Service en Linux).

use serde::{Deserialize, Serialize};

use crate::config::Credentials;

const SERVICE: &str = "upr-proxy-desktop";
const ACCOUNT: &str = "portal";

/// Errores al usar el llavero.
#[derive(Debug, thiserror::Error)]
pub enum CredError {
    #[error("no se pudo acceder al llavero del sistema: {0}")]
    Keyring(#[from] keyring::Error),

    #[error("las credenciales guardadas están corruptas: {0}")]
    Corrupt(#[from] serde_json::Error),
}

#[derive(Serialize, Deserialize)]
struct StoredCredentials {
    username: String,
    password: String,
}

/// Guarda las credenciales en el llavero, reemplazando las anteriores.
pub fn save(credentials: &Credentials) -> Result<(), CredError> {
    let entry = keyring::Entry::new(SERVICE, ACCOUNT)?;
    let stored = StoredCredentials {
        username: credentials.username.clone(),
        password: credentials.password.clone(),
    };
    entry.set_password(&serde_json::to_string(&stored)?)?;
    Ok(())
}

/// Carga las credenciales guardadas. `None` si todavía no hay ninguna.
pub fn load() -> Result<Option<Credentials>, CredError> {
    // Las capturas automáticas de depuración no deben tocar el llavero real.
    #[cfg(debug_assertions)]
    if std::env::var_os("UPR_PROXY_SCREENSHOT").is_some() {
        return Ok(None);
    }

    let entry = keyring::Entry::new(SERVICE, ACCOUNT)?;
    match entry.get_password() {
        Ok(raw) => {
            let stored: StoredCredentials = serde_json::from_str(&raw)?;
            Ok(Some(Credentials::new(stored.username, stored.password)))
        }
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Borra las credenciales guardadas. No falla si no había ninguna.
pub fn clear() -> Result<(), CredError> {
    let entry = keyring::Entry::new(SERVICE, ACCOUNT)?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(error.into()),
    }
}
