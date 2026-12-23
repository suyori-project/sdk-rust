//! Conformance checks for explicit plugin capability declarations.

use std::collections::HashSet;

use suyori_contracts::connectrpc::client::{ClientConfig, ClientTransport};
use suyori_contracts::connectrpc::{ConnectError, http_body::Body};
use suyori_contracts::suyori::plugin::v1::{
    GetLibraryCapabilitiesRequest, GetMetadataCapabilitiesRequest,
    GetRecommendationCapabilitiesRequest, GetSubtitleCapabilitiesRequest,
    LibraryPluginServiceClient, MetadataPluginServiceClient, RecommendationPluginServiceClient,
    SubtitlesPluginServiceClient,
};

use crate::SdkError;

fn validate_namespace(rpc_name: &str, field_name: &str, value: &str) -> Result<(), SdkError> {
    if value.is_empty() {
        return Err(SdkError::Conformance(format!(
            "{rpc_name} must declare non-empty {field_name}"
        )));
    }
    if value != value.trim() {
        return Err(SdkError::Conformance(format!(
            "{rpc_name} field {field_name} contains surrounding whitespace: `{value}`"
        )));
    }
    let bytes = value.as_bytes();
    if !(bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        || !bytes.iter().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.')
        })
    {
        return Err(SdkError::Conformance(format!(
            "{rpc_name} field {field_name} must be a normalized lowercase identifier, got `{value}`"
        )));
    }
    Ok(())
}

fn validate_namespace_list(
    rpc_name: &str,
    field_name: &str,
    values: &[String],
    required: bool,
) -> Result<(), SdkError> {
    if required && values.is_empty() {
        return Err(SdkError::Conformance(format!(
            "{rpc_name} must declare non-empty {field_name}"
        )));
    }
    let mut seen = HashSet::with_capacity(values.len());
    for value in values {
        validate_namespace(rpc_name, field_name, value)?;
        if !seen.insert(value.as_str()) {
            return Err(SdkError::Conformance(format!(
                "{rpc_name} declares duplicate entry `{value}` in {field_name}"
            )));
        }
    }
    Ok(())
}

fn rpc_error(rpc_name: &str, err: ConnectError) -> SdkError {
    SdkError::Conformance(format!(
        "capability probe `{rpc_name}` failed: {:?}",
        err.code
    ))
}

pub(super) async fn library<T>(transport: T, config: ClientConfig) -> Result<(), SdkError>
where
    T: ClientTransport,
    <T::ResponseBody as Body>::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let caps = LibraryPluginServiceClient::new(transport, config)
        .get_library_capabilities(GetLibraryCapabilitiesRequest::default())
        .await
        .map_err(|err| rpc_error("GetLibraryCapabilities", err))?
        .into_view()
        .to_owned_message()
        .capabilities
        .into_option()
        .ok_or_else(|| {
            SdkError::Conformance("GetLibraryCapabilities omitted capabilities".into())
        })?;
    validate_namespace(
        "GetLibraryCapabilities",
        "native_id_provider",
        &caps.native_id_provider,
    )?;
    validate_namespace_list(
        "GetLibraryCapabilities",
        "supported_id_providers",
        &caps.supported_id_providers,
        true,
    )
}

pub(super) async fn metadata<T>(transport: T, config: ClientConfig) -> Result<(), SdkError>
where
    T: ClientTransport,
    <T::ResponseBody as Body>::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let caps = MetadataPluginServiceClient::new(transport, config)
        .get_metadata_capabilities(GetMetadataCapabilitiesRequest::default())
        .await
        .map_err(|err| rpc_error("GetMetadataCapabilities", err))?
        .into_view()
        .to_owned_message()
        .capabilities
        .into_option()
        .ok_or_else(|| {
            SdkError::Conformance("GetMetadataCapabilities omitted capabilities".into())
        })?;
    validate_namespace(
        "GetMetadataCapabilities",
        "native_id_provider",
        &caps.native_id_provider,
    )?;
    validate_namespace_list(
        "GetMetadataCapabilities",
        "supported_id_providers",
        &caps.supported_id_providers,
        false,
    )
}

pub(super) async fn recommendation<T>(transport: T, config: ClientConfig) -> Result<(), SdkError>
where
    T: ClientTransport,
    <T::ResponseBody as Body>::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let caps = RecommendationPluginServiceClient::new(transport, config)
        .get_recommendation_capabilities(GetRecommendationCapabilitiesRequest::default())
        .await
        .map_err(|err| rpc_error("GetRecommendationCapabilities", err))?
        .into_view()
        .to_owned_message()
        .capabilities
        .into_option()
        .ok_or_else(|| {
            SdkError::Conformance("GetRecommendationCapabilities omitted capabilities".into())
        })?;
    validate_namespace_list(
        "GetRecommendationCapabilities",
        "supported_seed_id_providers",
        &caps.supported_seed_id_providers,
        caps.supports_seed_media,
    )
}

pub(super) async fn subtitles<T>(transport: T, config: ClientConfig) -> Result<(), SdkError>
where
    T: ClientTransport,
    <T::ResponseBody as Body>::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let caps = SubtitlesPluginServiceClient::new(transport, config)
        .get_subtitle_capabilities(GetSubtitleCapabilitiesRequest::default())
        .await
        .map_err(|err| rpc_error("GetSubtitleCapabilities", err))?
        .into_view()
        .to_owned_message()
        .capabilities
        .into_option()
        .ok_or_else(|| {
            SdkError::Conformance("GetSubtitleCapabilities omitted capabilities".into())
        })?;
    validate_namespace_list(
        "GetSubtitleCapabilities",
        "supported_hash_algorithms",
        &caps.supported_hash_algorithms,
        caps.supports_file_hash_search,
    )
}
