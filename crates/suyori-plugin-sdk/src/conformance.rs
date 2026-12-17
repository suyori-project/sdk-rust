//! Reusable contract conformance test harness for Suyori plugins.

use std::net::SocketAddr;

use http::Uri;
use semver::Version;
use suyori_contracts::CONTRACT_VERSION;
use suyori_contracts::buffa::EnumValue;
use suyori_contracts::connectrpc::client::{ClientConfig, HttpClient, ServiceTransport};
use suyori_contracts::connectrpc::{ConnectRpcService, Protocol, Router};
use suyori_contracts::suyori::common::v1::HealthState;
use suyori_contracts::suyori::plugin::v1::{
    GetManifestRequest, GetRateLimitStatusRequest, HealthCheckRequest, PluginCategory,
    PluginServiceClient, ValidateConfigRequest,
};

use crate::SdkError;
use crate::manifest::validate_identifier;

/// Run base `PluginService` conformance assertions directly against a `Router` in-memory
/// (exercises full ConnectRPC framing, headers, and Protobuf serialization with zero sockets).
pub async fn assert_plugin_conformance(router: Router) -> Result<(), SdkError> {
    let transport = ServiceTransport::new(ConnectRpcService::new(router));
    let base_uri: Uri = "http://localhost"
        .parse()
        .map_err(|err| SdkError::Conformance(format!("invalid synthetic URI: {err}")))?;
    let config = ClientConfig::new(base_uri).with_protocol(Protocol::Connect);
    let client = PluginServiceClient::new(transport, config);
    run_base_checks(&client).await
}

/// Run base `PluginService` conformance assertions over a live loopback TCP endpoint.
pub async fn assert_plugin_conformance_tcp(addr: SocketAddr) -> Result<(), SdkError> {
    let base_uri: Uri = format!("http://{addr}")
        .parse()
        .map_err(|err| SdkError::Conformance(format!("invalid endpoint URI: {err}")))?;
    let config = ClientConfig::new(base_uri).with_protocol(Protocol::Connect);
    let client = PluginServiceClient::new(HttpClient::plaintext(), config);
    run_base_checks(&client).await
}

async fn run_base_checks<T>(client: &PluginServiceClient<T>) -> Result<(), SdkError>
where
    T: suyori_contracts::connectrpc::client::ClientTransport,
    <T::ResponseBody as suyori_contracts::connectrpc::http_body::Body>::Error:
        Into<Box<dyn std::error::Error + Send + Sync>>,
{
    // 1. GetManifest
    let manifest_resp = client
        .get_manifest(GetManifestRequest::default())
        .await
        .map_err(|err| SdkError::Conformance(format!("GetManifest failed: {err}")))?;
    let manifest = manifest_resp
        .into_view()
        .to_owned_message()
        .manifest
        .into_option()
        .ok_or_else(|| SdkError::Conformance("GetManifest returned empty manifest".into()))?;

    validate_identifier(&manifest.id)
        .map_err(|err| SdkError::Conformance(format!("invalid manifest id: {err}")))?;
    if manifest.name.trim().is_empty() {
        return Err(SdkError::Conformance(
            "manifest name must not be empty".into(),
        ));
    }
    Version::parse(&manifest.version).map_err(|err| {
        SdkError::Conformance(format!(
            "manifest version `{}` is not valid SemVer: {err}",
            manifest.version
        ))
    })?;
    if manifest.contract_version != CONTRACT_VERSION {
        return Err(SdkError::Conformance(format!(
            "manifest contract_version `{}` != expected `{CONTRACT_VERSION}`",
            manifest.contract_version
        )));
    }
    if manifest.license_spdx.trim().is_empty() {
        return Err(SdkError::Conformance(
            "manifest license_spdx must not be empty".into(),
        ));
    }
    if manifest.categories.is_empty() {
        return Err(SdkError::Conformance(
            "manifest must declare at least one category".into(),
        ));
    }
    for cat in &manifest.categories {
        if *cat == EnumValue::from(PluginCategory::PLUGIN_CATEGORY_UNSPECIFIED) {
            return Err(SdkError::Conformance(
                "manifest contains PLUGIN_CATEGORY_UNSPECIFIED".into(),
            ));
        }
    }

    // 2. HealthCheck
    let health = client
        .health_check(HealthCheckRequest::default())
        .await
        .map_err(|err| SdkError::Conformance(format!("HealthCheck failed: {err}")))?
        .into_view()
        .to_owned_message();
    if health.state == EnumValue::from(HealthState::HEALTH_STATE_UNSPECIFIED) {
        return Err(SdkError::Conformance(
            "HealthCheck returned HEALTH_STATE_UNSPECIFIED".into(),
        ));
    }
    if !health.checked_at.is_set() {
        return Err(SdkError::Conformance(
            "HealthCheck must populate checked_at timestamp".into(),
        ));
    }

    // 3. ValidateConfig
    let _validation = client
        .validate_config(ValidateConfigRequest::default())
        .await
        .map_err(|err| SdkError::Conformance(format!("ValidateConfig failed: {err}")))?;

    // 4. GetRateLimitStatus
    let _limits = client
        .get_rate_limit_status(GetRateLimitStatusRequest::default())
        .await
        .map_err(|err| SdkError::Conformance(format!("GetRateLimitStatus failed: {err}")))?;

    Ok(())
}
