//! Safe file-based secret loading (`file:///run/secrets/...`) with redacted Debug output.

use std::fmt;
use std::path::Path;

use crate::SdkError;

/// Wrapper for secret strings that never prints raw secret contents via `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretString(String);

impl SecretString {
    /// Construct a `SecretString` from an already-loaded value.
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Borrow the underlying secret string strictly at the point of use.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretString([REDACTED])")
    }
}

/// Read a secret from either a `file:///...` URI or a local filesystem path.
///
/// Trims trailing newlines and rejects empty files without leaking secret content in errors.
pub fn read_secret_file(uri_or_path: &str) -> Result<SecretString, SdkError> {
    let raw_path = uri_or_path.strip_prefix("file://").unwrap_or(uri_or_path);
    let path = Path::new(raw_path);
    let contents = std::fs::read_to_string(path).map_err(|err| SdkError::SecretRead {
        path: uri_or_path.to_owned(),
        reason: err.to_string(),
    })?;
    let trimmed = contents.trim();
    if trimmed.is_empty() {
        return Err(SdkError::SecretRead {
            path: uri_or_path.to_owned(),
            reason: "secret file is empty".into(),
        });
    }
    Ok(SecretString::new(trimmed.to_owned()))
}
