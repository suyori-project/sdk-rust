//! Validated builder for `suyori.plugin.v1.PluginManifest`.

use semver::Version;
use suyori_contracts::CONTRACT_VERSION;
use suyori_contracts::buffa::EnumValue;
use suyori_contracts::suyori::common::v1::MediaDomain;
use suyori_contracts::suyori::plugin::v1::{PluginCategory, PluginManifest};

use crate::SdkError;

/// Validated builder ensuring a plugin's manifest satisfies Suyori contract invariants.
#[derive(Debug, Clone)]
pub struct ManifestBuilder {
    id: String,
    name: String,
    version: String,
    license_spdx: String,
    categories: Vec<PluginCategory>,
    supported_domains: Vec<MediaDomain>,
    egress_hosts_hint: Vec<String>,
    supports_batching: bool,
}

impl ManifestBuilder {
    /// Start building a plugin manifest with required identity fields.
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        version: impl Into<String>,
        license_spdx: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            version: version.into(),
            license_spdx: license_spdx.into(),
            categories: Vec::new(),
            supported_domains: Vec::new(),
            egress_hosts_hint: Vec::new(),
            supports_batching: false,
        }
    }

    /// Declare an implemented plugin category.
    pub fn category(mut self, category: PluginCategory) -> Self {
        if !self.categories.contains(&category) {
            self.categories.push(category);
        }
        self
    }

    /// Declare a supported canonical media domain.
    pub fn domain(mut self, domain: MediaDomain) -> Self {
        if !self.supported_domains.contains(&domain) {
            self.supported_domains.push(domain);
        }
        self
    }

    /// Declare an outbound host hint so operators can author narrow network policies.
    pub fn egress_host(mut self, host: impl Into<String>) -> Self {
        self.egress_hosts_hint.push(host.into());
        self
    }

    /// Declare whether this plugin supports batched RPC operations.
    pub fn supports_batching(mut self, enabled: bool) -> Self {
        self.supports_batching = enabled;
        self
    }

    /// Validate all fields and construct the Protobuf `PluginManifest`.
    pub fn build(self) -> Result<PluginManifest, SdkError> {
        validate_identifier(&self.id)?;
        if self.name.trim().is_empty() {
            return Err(SdkError::InvalidManifest("name must not be empty".into()));
        }
        Version::parse(&self.version).map_err(|err| {
            SdkError::InvalidManifest(format!(
                "version `{}` is not valid SemVer: {err}",
                self.version
            ))
        })?;
        if self.license_spdx.trim().is_empty() {
            return Err(SdkError::InvalidManifest(
                "license_spdx must not be empty".into(),
            ));
        }
        if self.categories.is_empty() {
            return Err(SdkError::InvalidManifest(
                "at least one plugin category is required".into(),
            ));
        }
        if self
            .categories
            .contains(&PluginCategory::PLUGIN_CATEGORY_UNSPECIFIED)
        {
            return Err(SdkError::InvalidManifest(
                "PLUGIN_CATEGORY_UNSPECIFIED is not allowed".into(),
            ));
        }
        if self
            .supported_domains
            .contains(&MediaDomain::MEDIA_DOMAIN_UNSPECIFIED)
        {
            return Err(SdkError::InvalidManifest(
                "MEDIA_DOMAIN_UNSPECIFIED is not allowed".into(),
            ));
        }

        Ok(PluginManifest {
            id: self.id,
            name: self.name,
            version: self.version,
            contract_version: CONTRACT_VERSION.to_owned(),
            license_spdx: self.license_spdx,
            categories: self.categories.into_iter().map(EnumValue::from).collect(),
            supported_domains: self
                .supported_domains
                .into_iter()
                .map(EnumValue::from)
                .collect(),
            egress_hosts_hint: self.egress_hosts_hint,
            supports_batching: self.supports_batching,
            ..Default::default()
        })
    }
}

/// Validates Suyori identifier rules matching `schemas/v1/config.schema.json`.
pub fn validate_identifier(id: &str) -> Result<(), SdkError> {
    let bytes = id.as_bytes();
    if !(2..=63).contains(&bytes.len()) {
        return Err(SdkError::InvalidManifest(format!(
            "id `{id}` must be between 2 and 63 characters"
        )));
    }
    if !bytes[0].is_ascii_lowercase() {
        return Err(SdkError::InvalidManifest(format!(
            "id `{id}` must start with a lowercase ASCII letter"
        )));
    }
    if !bytes
        .iter()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_' || *b == b'-')
    {
        return Err(SdkError::InvalidManifest(format!(
            "id `{id}` may only contain lowercase ASCII letters, digits, '_' or '-'"
        )));
    }
    Ok(())
}
