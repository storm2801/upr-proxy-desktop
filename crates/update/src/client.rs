//! Cliente HTTPS de consulta y descarga del manifiesto firmado.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use reqwest::StatusCode;
use reqwest::redirect::Policy;
use sha2::{Digest, Sha256};

use crate::UpdateError;
use crate::keys::PUBLIC_KEYS;
use crate::manifest::{
    AvailableUpdate, MAX_ASSET_BYTES, MAX_MANIFEST_BYTES, MAX_SIGNATURE_BYTES, PRODUCT,
    RELEASES_DOWNLOAD_URL, RELEASES_LATEST_URL, Selection, validate_asset_name,
    verify_manifest_with_keys,
};
use crate::version::Version;

/// Resultado de consultar la última release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheck {
    UpToDate { latest: String },
    Available(AvailableUpdate),
}

/// Cliente de actualizaciones. Todas las peticiones van por HTTPS y solo
/// siguen redirecciones a hosts de GitHub.
#[derive(Debug, Clone)]
pub struct UpdateClient {
    http: reqwest::Client,
    manifest_base: String,
    download_base: String,
    keys: Vec<(String, String)>,
    manifest_timeout: Duration,
}

impl UpdateClient {
    /// Crea el cliente. Si se pasa la dirección del proxy local de la app, las
    /// peticiones salen por él (útil en la red de la UPR); nunca se envían
    /// credenciales desde aquí.
    pub fn new(proxy: Option<std::net::SocketAddr>) -> Result<Self, UpdateError> {
        let http = build_http(proxy, false)?;
        Ok(Self {
            http,
            manifest_base: RELEASES_LATEST_URL.to_string(),
            download_base: RELEASES_DOWNLOAD_URL.to_string(),
            keys: PUBLIC_KEYS
                .iter()
                .map(|(id, key)| ((*id).to_string(), (*key).to_string()))
                .collect(),
            manifest_timeout: Duration::from_secs(20),
        })
    }

    /// Construye un cliente contra un servidor local de pruebas (solo en
    /// compilaciones de depuración).
    #[cfg(debug_assertions)]
    pub fn for_testing(base: &str) -> Result<Self, UpdateError> {
        let http = build_http(None, true)?;
        Ok(Self {
            http,
            manifest_base: format!("{base}/latest/download"),
            download_base: format!("{base}/download"),
            keys: PUBLIC_KEYS
                .iter()
                .map(|(id, key)| ((*id).to_string(), (*key).to_string()))
                .collect(),
            manifest_timeout: Duration::from_secs(5),
        })
    }

    /// Comprueba si hay una versión más nueva que `current`.
    ///
    /// Si `selection` es `None` (instalación portable o no gestionada) solo
    /// interesa el aviso; el artefacto se devuelve como `None`.
    pub async fn check(
        &self,
        current: &Version,
        selection: Option<Selection>,
    ) -> Result<UpdateCheck, UpdateError> {
        let manifest_url = format!("{}/manifest.json", self.manifest_base);
        let signature_url = format!("{}/manifest.json.sig", self.manifest_base);

        let manifest_bytes = self
            .fetch_limited(&manifest_url, MAX_MANIFEST_BYTES)
            .await?;
        let signature_bytes = self
            .fetch_limited(&signature_url, MAX_SIGNATURE_BYTES)
            .await?;
        let manifest = verify_manifest_with_keys(&manifest_bytes, &signature_bytes, &self.keys)?;
        if manifest.product != PRODUCT {
            return Err(UpdateError::InvalidManifest("producto inesperado"));
        }

        let remote: Version = manifest
            .version
            .parse()
            .map_err(|_| UpdateError::InvalidManifest("versión inválida"))?;
        if remote <= *current {
            return Ok(UpdateCheck::UpToDate {
                latest: manifest.version,
            });
        }

        let asset = selection.and_then(|choice| manifest.asset(choice).cloned());
        Ok(UpdateCheck::Available(AvailableUpdate {
            release_url: manifest.release_url(),
            version: manifest.version,
            tag: manifest.tag,
            mandatory: manifest.mandatory,
            notes: manifest.notes,
            published_at: manifest.published_at,
            asset,
        }))
    }

    async fn fetch_limited(&self, url: &str, limit: usize) -> Result<Vec<u8>, UpdateError> {
        let request = async {
            let response = self
                .http
                .get(url)
                .header(reqwest::header::ACCEPT, "*/*")
                .send()
                .await
                .map_err(network_error)?;
            let status = response.status();
            if status != StatusCode::OK {
                return Err(UpdateError::Http(status.as_u16()));
            }
            if let Some(length) = response.content_length()
                && length > limit as u64
            {
                return Err(UpdateError::TooLarge);
            }

            let mut out = Vec::new();
            let mut response = response;
            while let Some(chunk) = response.chunk().await.map_err(network_error)? {
                if out.len().saturating_add(chunk.len()) > limit {
                    return Err(UpdateError::TooLarge);
                }
                out.extend_from_slice(&chunk);
            }
            Ok(out)
        };

        match tokio::time::timeout(self.manifest_timeout, request).await {
            Ok(result) => result,
            Err(_) => Err(UpdateError::Network("tiempo de espera agotado".to_string())),
        }
    }

    /// Descarga el artefacto firmado y comprueba su SHA-256 y tamaño exacto.
    ///
    /// Reanuda con `Range` si existe una descarga parcial y reintenta hasta
    /// tres veces. Un archivo que no coincide con el hash se borra.
    pub async fn download(
        &self,
        update: &AvailableUpdate,
        dest_dir: &Path,
        cancel: &AtomicBool,
        progress: &(dyn Fn(u64, u64) + Send + Sync),
    ) -> Result<PathBuf, UpdateError> {
        let Some(asset) = &update.asset else {
            return Err(UpdateError::Unsupported);
        };
        validate_asset_name(&asset.name)?;
        if asset.size == 0 || asset.size > MAX_ASSET_BYTES {
            return Err(UpdateError::InvalidManifest(
                "tamaño de artefacto fuera de rango",
            ));
        }
        let tag_ok = !update.tag.is_empty()
            && update.tag.len() <= 64
            && update
                .tag
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
        if !tag_ok {
            return Err(UpdateError::InvalidManifest("etiqueta inválida"));
        }

        let url = format!("{}/{}/{}", self.download_base, update.tag, asset.name);
        tokio::fs::create_dir_all(dest_dir)
            .await
            .map_err(UpdateError::from)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let _ = std::fs::set_permissions(dest_dir, std::fs::Permissions::from_mode(0o700));
        }

        let final_path = dest_dir.join(&asset.name);
        let part_path = dest_dir.join(format!("{}.part", asset.name));
        let mut last_error: Option<UpdateError> = None;

        for attempt in 1..=3u32 {
            if cancel.load(Ordering::SeqCst) {
                let _ = std::fs::remove_file(&part_path);
                return Err(UpdateError::Cancelled);
            }

            let mut have = std::fs::metadata(&part_path)
                .map(|meta| meta.len())
                .unwrap_or(0);
            if have > asset.size {
                let _ = std::fs::remove_file(&part_path);
                have = 0;
            }
            if have == asset.size {
                if file_sha256(&part_path).as_deref() == Some(asset.sha256.as_str()) {
                    replace_file(&part_path, &final_path)?;
                    return Ok(final_path);
                }
                let _ = std::fs::remove_file(&part_path);
                have = 0;
            }

            let mut request = self.http.get(&url);
            if have > 0 {
                request = request.header(reqwest::header::RANGE, format!("bytes={have}-"));
            }
            let response = match request.send().await {
                Ok(response) => response,
                Err(error) => {
                    last_error = Some(network_error(error));
                    sleep_backoff(attempt).await;
                    continue;
                }
            };

            let status = response.status();
            let offset = if status == StatusCode::PARTIAL_CONTENT && have > 0 {
                have
            } else if status == StatusCode::OK {
                0
            } else if status == StatusCode::RANGE_NOT_SATISFIABLE {
                let _ = std::fs::remove_file(&part_path);
                last_error = Some(UpdateError::Http(status.as_u16()));
                continue;
            } else {
                last_error = Some(UpdateError::Http(status.as_u16()));
                if status.is_client_error()
                    && status != StatusCode::REQUEST_TIMEOUT
                    && status != StatusCode::TOO_MANY_REQUESTS
                {
                    break;
                }
                sleep_backoff(attempt).await;
                continue;
            };

            if offset == 0
                && let Some(length) = response.content_length()
                && length != asset.size
            {
                last_error = Some(UpdateError::Network(
                    "el tamaño anunciado no coincide con el manifiesto".to_string(),
                ));
                continue;
            }

            let mut hasher = Sha256::new();
            if offset > 0
                && let Err(error) = hash_prefix_into(&part_path, &mut hasher, offset)
            {
                last_error = Some(error);
                let _ = std::fs::remove_file(&part_path);
                continue;
            }

            let mut file = if offset == 0 {
                std::fs::File::create(&part_path)
            } else {
                std::fs::OpenOptions::new().append(true).open(&part_path)
            }
            .map_err(UpdateError::from)?;

            let mut downloaded = offset;
            progress(downloaded, asset.size);
            let mut response = response;
            let mut stream_error: Option<UpdateError> = None;
            let mut too_large = false;

            loop {
                if cancel.load(Ordering::SeqCst) {
                    drop(file);
                    let _ = std::fs::remove_file(&part_path);
                    return Err(UpdateError::Cancelled);
                }
                match response.chunk().await {
                    Ok(Some(chunk)) => {
                        if downloaded.saturating_add(chunk.len() as u64) > asset.size {
                            too_large = true;
                            break;
                        }
                        if let Err(error) = std::io::Write::write_all(&mut file, &chunk) {
                            stream_error = Some(UpdateError::from(error));
                            break;
                        }
                        hasher.update(&chunk);
                        downloaded += chunk.len() as u64;
                        progress(downloaded, asset.size);
                    }
                    Ok(None) => break,
                    Err(error) => {
                        stream_error = Some(network_error(error));
                        break;
                    }
                }
            }

            if too_large {
                drop(file);
                let _ = std::fs::remove_file(&part_path);
                last_error = Some(UpdateError::TooLarge);
                break;
            }
            let flush = file.sync_all().map_err(UpdateError::from);
            drop(file);
            if let Err(error) = flush {
                last_error = Some(error);
                continue;
            }
            if let Some(error) = stream_error {
                // El archivo parcial se conserva para reanudar.
                last_error = Some(error);
                sleep_backoff(attempt).await;
                continue;
            }
            if downloaded != asset.size {
                last_error = Some(UpdateError::Network(
                    "la descarga quedó incompleta".to_string(),
                ));
                sleep_backoff(attempt).await;
                continue;
            }

            let digest = crate::manifest::hex(&hasher.finalize());
            if digest != asset.sha256 {
                let _ = std::fs::remove_file(&part_path);
                last_error = Some(UpdateError::ChecksumMismatch);
                continue;
            }

            replace_file(&part_path, &final_path)?;
            return Ok(final_path);
        }

        Err(last_error.unwrap_or_else(|| UpdateError::Network("descarga fallida".to_string())))
    }
}

fn replace_file(from: &Path, to: &Path) -> Result<(), UpdateError> {
    match std::fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(error) if to.exists() => {
            std::fs::remove_file(to)?;
            std::fs::rename(from, to)?;
            let _ = error;
            Ok(())
        }
        Err(error) => Err(UpdateError::from(error)),
    }
}

fn hash_prefix_into(path: &Path, hasher: &mut Sha256, length: u64) -> Result<(), UpdateError> {
    use std::io::Read as _;
    let mut file = std::fs::File::open(path)?;
    let mut remaining = length;
    let mut buffer = [0u8; 16 * 1024];
    while remaining > 0 {
        let to_read = remaining.min(buffer.len() as u64) as usize;
        let read = file.read(&mut buffer[..to_read])?;
        if read == 0 {
            return Err(UpdateError::Io(
                "la descarga parcial está incompleta".to_string(),
            ));
        }
        hasher.update(&buffer[..read]);
        remaining -= read as u64;
    }
    Ok(())
}

fn file_sha256(path: &Path) -> Option<String> {
    use std::io::Read as _;
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 32 * 1024];
    loop {
        let read = file.read(&mut buffer).ok()?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Some(crate::manifest::hex(&hasher.finalize()))
}

async fn sleep_backoff(attempt: u32) {
    tokio::time::sleep(Duration::from_millis(350 * u64::from(attempt))).await;
}

fn network_error(error: reqwest::Error) -> UpdateError {
    if error.is_timeout() {
        UpdateError::Network("tiempo de espera agotado".to_string())
    } else {
        UpdateError::Network(error.to_string())
    }
}

fn build_http(
    proxy: Option<std::net::SocketAddr>,
    allow_local_http: bool,
) -> Result<reqwest::Client, UpdateError> {
    let mut builder = reqwest::Client::builder()
        .user_agent(format!("UPRProxy-Desktop/{}", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(20))
        .no_proxy()
        .redirect(Policy::custom(move |attempt| {
            if attempt.previous().len() >= 10 {
                return attempt.error("demasiadas redirecciones");
            }
            if url_allowed(attempt.url(), allow_local_http) {
                attempt.follow()
            } else {
                attempt.error("redirección a un host no permitido")
            }
        }));

    if !allow_local_http {
        builder = builder.https_only(true);
    }
    if let Some(address) = proxy {
        let proxy = reqwest::Proxy::all(format!("http://{address}"))
            .map_err(|error| UpdateError::Network(error.to_string()))?;
        builder = builder.proxy(proxy);
    }
    builder
        .build()
        .map_err(|error| UpdateError::Network(error.to_string()))
}

fn url_allowed(url: &reqwest::Url, allow_local_http: bool) -> bool {
    if url.username() != "" || url.password().is_some() {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    match url.scheme() {
        "https" => host == "github.com" || host.ends_with(".githubusercontent.com"),
        "http" if allow_local_http => host == "127.0.0.1" || host == "localhost",
        _ => false,
    }
}

/// Construye la firma en formato JSON para pruebas con una clave de prueba.
#[cfg(test)]
fn test_signature_json(key_id: &str, manifest_bytes: &[u8]) -> Vec<u8> {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use ed25519_dalek::Signer as _;
    let signature = crate::manifest::test_support::signing_key().sign(manifest_bytes);
    serde_json::to_vec(&serde_json::json!({
        "schema": crate::manifest::SCHEMA,
        "key_id": key_id,
        "signature": STANDARD.encode(signature.to_bytes()),
    }))
    .unwrap()
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::net::SocketAddr;
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;

    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use ed25519_dalek::Signer as _;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::TcpListener;

    use super::*;
    use crate::manifest::test_support::{
        TEST_KEY_ID, keys, manifest as test_manifest, signing_key,
    };
    use crate::manifest::{Arch, Asset, AssetKind, Os, SCHEMA, verify_manifest_with_keys};

    struct MockResponse {
        status: u16,
        declared_length: Option<usize>,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    }

    impl MockResponse {
        fn ok(body: Vec<u8>) -> Self {
            Self {
                status: 200,
                declared_length: None,
                headers: Vec::new(),
                body,
            }
        }
    }

    type RecordedRequests = Arc<std::sync::Mutex<Vec<(String, Option<String>)>>>;

    struct MockServer {
        base: String,
        requests: RecordedRequests,
        handle: tokio::task::JoinHandle<()>,
    }

    async fn start_mock<F>(expected: usize, responder: F) -> MockServer
    where
        F: FnMut(usize, &str, Option<&str>) -> MockResponse + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr: SocketAddr = listener.local_addr().unwrap();
        let mut responder = responder;
        let requests = Arc::new(std::sync::Mutex::new(Vec::new()));
        let recorded = requests.clone();
        let handle = tokio::spawn(async move {
            let counter = AtomicUsize::new(0);
            for _ in 0..expected {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let mut raw = Vec::new();
                let mut buffer = [0u8; 4096];
                loop {
                    let read = stream.read(&mut buffer).await.unwrap_or(0);
                    if read == 0 {
                        break;
                    }
                    raw.extend_from_slice(&buffer[..read]);
                    if raw.windows(4).any(|window| window == b"\r\n\r\n") {
                        break;
                    }
                }
                let text = String::from_utf8_lossy(&raw).to_string();
                let path = text
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("/")
                    .to_string();
                let range = text.lines().find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("range")
                        .then(|| value.trim().to_string())
                });
                recorded.lock().unwrap().push((path.clone(), range.clone()));
                let index = counter.fetch_add(1, Ordering::SeqCst);
                let response = responder(index, &path, range.as_deref());
                let declared = response.declared_length.unwrap_or(response.body.len());
                let reason = match response.status {
                    200 => "OK",
                    206 => "Partial Content",
                    404 => "Not Found",
                    503 => "Service Unavailable",
                    _ => "Status",
                };
                let mut head = format!(
                    "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\n",
                    response.status, reason, declared
                );
                for (name, value) in &response.headers {
                    head.push_str(&format!("{name}: {value}\r\n"));
                }
                head.push_str("\r\n");
                let _ = stream.write_all(head.as_bytes()).await;
                let _ = stream.write_all(&response.body).await;
                let _ = stream.shutdown().await;
            }
        });
        MockServer {
            base: format!("http://{addr}"),
            requests,
            handle,
        }
    }

    impl MockServer {
        async fn finish(self) -> Vec<(String, Option<String>)> {
            let _ = self.handle.await;
            self.requests.lock().unwrap().clone()
        }
    }

    fn test_client(base: &str, test_keys: Vec<(String, String)>) -> UpdateClient {
        UpdateClient {
            http: build_http(None, true).unwrap(),
            manifest_base: format!("{base}/latest/download"),
            download_base: format!("{base}/download"),
            keys: test_keys,
            manifest_timeout: Duration::from_secs(5),
        }
    }

    fn signed_test_fixture() -> (Vec<u8>, Vec<u8>, crate::manifest::Manifest) {
        let manifest = test_manifest();
        let bytes = serde_json::to_vec(&manifest).unwrap();
        let signature = signing_key().sign(&bytes);
        let sig_json = serde_json::to_vec(&serde_json::json!({
            "schema": SCHEMA,
            "key_id": TEST_KEY_ID,
            "signature": STANDARD.encode(signature.to_bytes()),
        }))
        .unwrap();
        (bytes, sig_json, manifest)
    }

    fn test_update(payload: &[u8]) -> AvailableUpdate {
        AvailableUpdate {
            version: "1.1.0".to_string(),
            tag: "desktop-v1.1.0".to_string(),
            mandatory: false,
            notes: "prueba".to_string(),
            published_at: "2026-12-24T00:00:00Z".to_string(),
            release_url: "https://example.invalid".to_string(),
            asset: Some(Asset {
                os: Os::Linux,
                arch: Arch::X86_64,
                kind: AssetKind::TarGz,
                name: "upr-proxy-desktop-linux-x86_64.tar.gz".to_string(),
                size: payload.len() as u64,
                sha256: crate::manifest::sha256_hex(payload),
                version_code: None,
                signature_prefix: None,
            }),
        }
    }

    #[tokio::test]
    async fn check_returns_available_update_from_signed_manifest() {
        let manifest = test_manifest();
        let manifest_bytes = serde_json::to_vec(&manifest).unwrap();
        let signature = signing_key().sign(&manifest_bytes);
        let sig_bytes = serde_json::to_vec(&serde_json::json!({
            "schema": SCHEMA,
            "key_id": TEST_KEY_ID,
            "signature": STANDARD.encode(signature.to_bytes()),
        }))
        .unwrap();
        let manifest_clone = manifest_bytes.clone();
        let sig_clone = sig_bytes.clone();
        let server = start_mock(2, move |_, path, _| {
            if path.ends_with("manifest.json") {
                MockResponse::ok(manifest_clone.clone())
            } else {
                MockResponse::ok(sig_clone.clone())
            }
        })
        .await;
        let client = test_client(&server.base, keys());
        let selection = Selection {
            os: Os::Linux,
            arch: Arch::X86_64,
            kind: AssetKind::Deb,
        };
        let check = client
            .check(&"1.0.7".parse().unwrap(), Some(selection))
            .await
            .unwrap();
        let UpdateCheck::Available(update) = check else {
            panic!("se esperaba actualización disponible");
        };
        assert_eq!(update.version, "1.1.0");
        assert_eq!(
            update.asset.unwrap().name,
            "upr-proxy-desktop_1.1.0_amd64.deb"
        );
        assert_eq!(
            update.release_url,
            "https://github.com/storm2801/upr-proxy-desktop/releases/tag/desktop-v1.1.0"
        );
        let requests = server.finish().await;
        assert_eq!(requests[0].0, "/latest/download/manifest.json");
        assert_eq!(requests[1].0, "/latest/download/manifest.json.sig");
    }

    #[tokio::test]
    async fn check_reports_up_to_date_when_manifest_is_not_newer() {
        let (bytes, sig, _) = signed_test_fixture();
        let server = start_mock(2, move |_, path, _| {
            if path.ends_with("manifest.json") {
                MockResponse::ok(bytes.clone())
            } else {
                MockResponse::ok(sig.clone())
            }
        })
        .await;
        let client = test_client(&server.base, keys());
        let check = client.check(&"1.1.0".parse().unwrap(), None).await.unwrap();
        assert_eq!(
            check,
            UpdateCheck::UpToDate {
                latest: "1.1.0".to_string()
            }
        );
        server.finish().await;
    }

    #[tokio::test]
    async fn check_rejects_tampered_manifest_from_http() {
        let (mut bytes, sig, _) = signed_test_fixture();
        let needle = b"1.1.0".to_vec();
        let position = bytes
            .windows(needle.len())
            .position(|window| window == needle)
            .unwrap();
        bytes[position + 2] = b'2';
        let server = start_mock(2, move |_, path, _| {
            if path.ends_with("manifest.json") {
                MockResponse::ok(bytes.clone())
            } else {
                MockResponse::ok(sig.clone())
            }
        })
        .await;
        let client = test_client(&server.base, keys());
        let error = client
            .check(&"1.0.7".parse().unwrap(), None)
            .await
            .unwrap_err();
        assert_eq!(error, UpdateError::InvalidSignature);
        server.finish().await;
    }

    #[tokio::test]
    async fn check_rejects_signature_from_unknown_key() {
        let bytes = serde_json::to_vec(&test_manifest()).unwrap();
        let sig = test_signature_json("otra-clave", &bytes);
        let server = start_mock(2, move |_, path, _| {
            if path.ends_with("manifest.json") {
                MockResponse::ok(bytes.clone())
            } else {
                MockResponse::ok(sig.clone())
            }
        })
        .await;
        let client = test_client(&server.base, keys());
        let error = client
            .check(&"1.0.7".parse().unwrap(), None)
            .await
            .unwrap_err();
        assert_eq!(error, UpdateError::UnknownKey("otra-clave".to_string()));
        server.finish().await;
    }

    #[tokio::test]
    async fn check_surfaces_http_error() {
        let server = start_mock(1, |_, _, _| MockResponse {
            status: 503,
            declared_length: None,
            headers: Vec::new(),
            body: b"no disponible".to_vec(),
        })
        .await;
        let client = test_client(&server.base, keys());
        let error = client
            .check(&"1.0.7".parse().unwrap(), None)
            .await
            .unwrap_err();
        assert_eq!(error, UpdateError::Http(503));
        server.finish().await;
    }

    #[tokio::test]
    async fn download_resumes_after_truncated_response() {
        let payload: Vec<u8> = (0..200_000u32).map(|value| (value % 251) as u8).collect();
        let update = test_update(&payload);
        let half = payload.len() / 2;
        let first = payload[..half].to_vec();
        let rest = payload[half..].to_vec();
        let total = payload.len();
        let mut queue = VecDeque::from([(first, total), (rest, total - half)]);
        let server = start_mock(2, move |_, _, range| {
            let (body, length) = queue.pop_front().unwrap();
            if range.is_some() {
                MockResponse {
                    status: 206,
                    declared_length: Some(length),
                    headers: vec![(
                        "Content-Range".to_string(),
                        format!("bytes {}-{}/{}", half, total - 1, total),
                    )],
                    body,
                }
            } else {
                MockResponse {
                    status: 200,
                    declared_length: Some(length),
                    headers: Vec::new(),
                    body,
                }
            }
        })
        .await;
        let client = test_client(&server.base, keys());
        let dir = std::env::temp_dir().join(format!("upr-update-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cancel = AtomicBool::new(false);
        let seen = std::sync::Mutex::new(Vec::new());
        let path = client
            .download(&update, &dir, &cancel, &|downloaded, total| {
                seen.lock().unwrap().push((downloaded, total));
            })
            .await
            .unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), payload);
        assert!(
            !dir.join("upr-proxy-desktop-linux-x86_64.tar.gz.part")
                .exists()
        );
        let requests = server.finish().await;
        assert!(requests[0].1.is_none());
        assert_eq!(
            requests[1].1.as_deref(),
            Some(format!("bytes={half}-").as_str())
        );
        let seen = seen.lock().unwrap();
        assert!(
            seen.iter()
                .any(|(downloaded, _)| *downloaded == payload.len() as u64)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn download_rejects_wrong_checksum_and_retries() {
        let payload: Vec<u8> = (0..50_000u32).map(|value| (value % 239) as u8).collect();
        let body = payload.clone();
        let server = start_mock(3, move |_, _, _| MockResponse::ok(body.clone())).await;
        let client = test_client(&server.base, keys());
        let mut update = test_update(&payload);
        update.asset.as_mut().unwrap().sha256 = "0".repeat(64);
        let dir = std::env::temp_dir().join(format!("upr-update-bad-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cancel = AtomicBool::new(false);
        let error = client
            .download(&update, &dir, &cancel, &|_, _| {})
            .await
            .unwrap_err();
        assert_eq!(error, UpdateError::ChecksumMismatch);
        assert!(
            !dir.join("upr-proxy-desktop-linux-x86_64.tar.gz.part")
                .exists()
        );
        assert!(!dir.join("upr-proxy-desktop-linux-x86_64.tar.gz").exists());
        server.finish().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn download_honours_cancellation_without_requesting() {
        let update = test_update(b"datos");
        let client = test_client("http://127.0.0.1:9", keys());
        let dir = std::env::temp_dir().join(format!("upr-update-cancel-{}", std::process::id()));
        let cancel = AtomicBool::new(true);
        let error = client
            .download(&update, &dir, &cancel, &|_, _| {})
            .await
            .unwrap_err();
        assert_eq!(error, UpdateError::Cancelled);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn redirects_only_allow_github_hosts() {
        let url = |raw: &str| reqwest::Url::parse(raw).unwrap();
        assert!(url_allowed(
            &url("https://github.com/a/b/releases/download/x/y"),
            false
        ));
        assert!(url_allowed(
            &url("https://objects.githubusercontent.com/abc"),
            false
        ));
        assert!(url_allowed(
            &url("https://release-assets.githubusercontent.com/abc"),
            false
        ));
        assert!(!url_allowed(&url("https://github.com.evil.test/a"), false));
        assert!(!url_allowed(&url("http://github.com/a"), false));
        assert!(!url_allowed(&url("https://example.com/a"), false));
        assert!(!url_allowed(&url("https://user:pass@github.com/a"), false));
        assert!(url_allowed(&url("http://127.0.0.1:1234/x"), true));
        assert!(!url_allowed(&url("http://127.0.0.1:1234/x"), false));
    }

    #[test]
    fn manifest_fixture_verifies_with_test_key() {
        let (bytes, sig, _) = signed_test_fixture();
        let verified = verify_manifest_with_keys(&bytes, &sig, &keys()).unwrap();
        assert_eq!(verified.version, "1.1.0");
    }
}
