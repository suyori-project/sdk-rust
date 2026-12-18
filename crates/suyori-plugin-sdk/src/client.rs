//! ConnectRPC HTTP and TLS client builders for calling Suyori plugins and services.

use std::sync::Arc;

use http::Uri;
use suyori_contracts::connectrpc::client::HttpClient;

use crate::SdkError;

/// Build a default `rustls::ClientConfig` backed by `aws-lc-rs` (with post-quantum hybrid
/// TLS 1.3 key exchange) and Mozilla WebPKI root certificates.
pub fn default_tls_client_config() -> Result<Arc<rustls::ClientConfig>, SdkError> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|err| SdkError::Client(format!("failed to configure TLS versions: {err}")))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(config))
}

/// Build an [`HttpClient`] matching the URI scheme (`http://` plaintext or `https://` WebPKI TLS).
pub fn build_http_client(base_uri: &Uri) -> Result<HttpClient, SdkError> {
    match base_uri.scheme_str() {
        Some("http") | None => Ok(HttpClient::plaintext()),
        Some("https") => Ok(HttpClient::with_tls(default_tls_client_config()?)),
        Some(other) => Err(SdkError::Client(format!(
            "unsupported endpoint URI scheme `{other}` (expected http or https)"
        ))),
    }
}

/// Build a TLS-enabled [`HttpClient`] using an explicit `rustls::ClientConfig`.
pub fn build_http_client_with_tls(tls_config: Arc<rustls::ClientConfig>) -> HttpClient {
    HttpClient::with_tls(tls_config)
}
