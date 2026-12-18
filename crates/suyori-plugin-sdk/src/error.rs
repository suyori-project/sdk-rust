//! Typed error definitions for `suyori-plugin-sdk`.

use thiserror::Error;

/// Errors returned by plugin manifest validation, secret loading, server binding, or conformance checks.
#[derive(Debug, Error)]
pub enum SdkError {
    /// Manifest field failed contract validation.
    #[error("invalid plugin manifest: {0}")]
    InvalidManifest(String),

    /// Failed to read or parse a mounted secret file.
    #[error("failed to read secret from {path}: {reason}")]
    SecretRead {
        /// Path or URI that could not be read (never contains secret contents).
        path: String,
        /// Safe diagnostic description.
        reason: String,
    },

    /// Failed to parse or bind a listener address.
    #[error("server bind/serve error: {0}")]
    Server(String),

    /// Failed to configure or construct an HTTP/TLS RPC client.
    #[error("client transport error: {0}")]
    Client(String),

    /// Plugin failed contract conformance verification.
    #[error("plugin conformance failure: {0}")]
    Conformance(String),
}
