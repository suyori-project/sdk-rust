//! Reusable contract conformance test harness for Suyori plugins.

mod media;

pub use media::MediaFixtures;

use std::collections::HashSet;
use std::net::SocketAddr;

use http::Uri;
use semver::Version;
use suyori_contracts::CONTRACT_VERSION;
use suyori_contracts::buffa::EnumValue;
use suyori_contracts::connectrpc::client::{
    CallOptions, ClientConfig, ClientTransport, ServiceTransport, call_unary,
};
use suyori_contracts::connectrpc::spec::{Spec, StreamType};
use suyori_contracts::connectrpc::{ConnectRpcService, ErrorCode, Protocol, Router};
use suyori_contracts::suyori::common::v1::HealthState;
use suyori_contracts::suyori::plugin::v1::{
    CatalogPluginServiceClient, GetIdentityCapabilitiesRequest, GetImportExportCapabilitiesRequest,
    GetIndexerCapabilitiesRequest, GetLibraryCapabilitiesRequest, GetManifestRequest,
    GetManifestResponseView, GetMappingCapabilitiesRequest, GetMetadataCapabilitiesRequest,
    GetNotificationCapabilitiesRequest, GetPresenceCapabilitiesRequest, GetRateLimitStatusRequest,
    GetRecommendationCapabilitiesRequest, GetReleaseIntelligenceCapabilitiesRequest,
    GetStorageCapabilitiesRequest, GetSubtitleCapabilitiesRequest, HealthCheckRequest,
    IdentityPluginServiceClient, ImportExportPluginServiceClient, IndexerPluginServiceClient,
    LibraryPluginServiceClient, ListCatalogDefinitionsRequest, MappingPluginServiceClient,
    MetadataPluginServiceClient, NotificationsPluginServiceClient, PluginCategory,
    PluginServiceClient, PresencePluginServiceClient, RecommendationPluginServiceClient,
    ReleaseIntelligencePluginServiceClient, StoragePluginServiceClient,
    SubtitlesPluginServiceClient, ValidateConfigRequest,
};

use crate::SdkError;
use crate::client::build_http_client;
use crate::manifest::validate_identifier;

/// Run base `PluginService` and declared-category conformance assertions directly against
/// a `Router` in-memory (exercises full ConnectRPC framing and Protobuf serialization).
pub async fn assert_plugin_conformance(router: Router) -> Result<(), SdkError> {
    assert_plugin_conformance_with_media(router, &MediaFixtures::default()).await
}

/// Exercise a router with explicit media fixtures, including session cleanup.
pub async fn assert_plugin_conformance_with_media(
    router: Router,
    fixtures: &MediaFixtures,
) -> Result<(), SdkError> {
    let transport = ServiceTransport::new(ConnectRpcService::new(router));
    let base_uri: Uri = "http://localhost"
        .parse()
        .map_err(|err| SdkError::Conformance(format!("invalid synthetic URI: {err}")))?;
    let config = ClientConfig::new(base_uri).with_protocol(Protocol::Connect);
    run_conformance_checks(transport, config, fixtures).await
}

/// Run conformance assertions over a live loopback TCP endpoint (`http://<addr>`).
pub async fn assert_plugin_conformance_tcp(addr: SocketAddr) -> Result<(), SdkError> {
    let base_uri: Uri = format!("http://{addr}")
        .parse()
        .map_err(|err| SdkError::Conformance(format!("invalid endpoint URI: {err}")))?;
    assert_plugin_conformance_uri(&base_uri).await
}

/// Run conformance assertions against any HTTP/HTTPS URI, including path-prefixed
/// multiplexed endpoints such as `http://127.0.0.1:50051/plugins/storage_local`.
pub async fn assert_plugin_conformance_uri(base_uri: &Uri) -> Result<(), SdkError> {
    assert_plugin_conformance_uri_with_media(base_uri, &MediaFixtures::default()).await
}

/// Run conformance checks against an HTTP(S) endpoint with known-good test media.
/// Only pass fixtures intended for this endpoint. Transform probes start real sessions.
pub async fn assert_plugin_conformance_uri_with_media(
    base_uri: &Uri,
    fixtures: &MediaFixtures,
) -> Result<(), SdkError> {
    let transport = build_http_client(base_uri)?;
    let config = ClientConfig::new(base_uri.clone()).with_protocol(Protocol::Connect);
    run_conformance_checks(transport, config, fixtures).await
}

async fn run_conformance_checks<T>(
    transport: T,
    config: ClientConfig,
    fixtures: &MediaFixtures,
) -> Result<(), SdkError>
where
    T: ClientTransport,
    <T::ResponseBody as suyori_contracts::connectrpc::http_body::Body>::Error:
        Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let client = PluginServiceClient::new(transport.clone(), config.clone());

    // 1. GetManifest
    let manifest = client
        .get_manifest(GetManifestRequest::default())
        .await
        .map_err(|err| SdkError::Conformance(format!("GetManifest failed: {:?}", err.code)))?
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

    let mut seen_categories = HashSet::new();
    let mut declared_categories = Vec::with_capacity(manifest.categories.len());
    for raw_cat in &manifest.categories {
        let cat = raw_cat.as_known().ok_or_else(|| {
            SdkError::Conformance(format!(
                "manifest contains unknown category value {raw_cat:?}"
            ))
        })?;
        if cat == PluginCategory::PLUGIN_CATEGORY_UNSPECIFIED {
            return Err(SdkError::Conformance(
                "manifest contains PLUGIN_CATEGORY_UNSPECIFIED".into(),
            ));
        }
        if !seen_categories.insert(cat as i32) {
            return Err(SdkError::Conformance(format!(
                "manifest declares duplicate category {cat:?}"
            )));
        }
        declared_categories.push(cat);
    }

    // 2. HealthCheck
    let health = client
        .health_check(HealthCheckRequest::default())
        .await
        .map_err(|err| SdkError::Conformance(format!("HealthCheck failed: {:?}", err.code)))?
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

    // 3. ValidateConfig invariants
    let validation = client
        .validate_config(ValidateConfigRequest::default())
        .await
        .map_err(|err| SdkError::Conformance(format!("ValidateConfig failed: {:?}", err.code)))?
        .into_view()
        .to_owned_message();
    if validation.valid && !validation.errors.is_empty() {
        return Err(SdkError::Conformance(
            "ValidateConfig returned valid=true alongside non-empty errors".into(),
        ));
    }
    if !validation.valid && validation.errors.is_empty() {
        return Err(SdkError::Conformance(
            "ValidateConfig returned valid=false without any error details".into(),
        ));
    }

    // 4. GetRateLimitStatus invariants
    let limits = client
        .get_rate_limit_status(GetRateLimitStatusRequest::default())
        .await
        .map_err(|err| SdkError::Conformance(format!("GetRateLimitStatus failed: {:?}", err.code)))?
        .into_view()
        .to_owned_message();
    for bucket in &limits.buckets {
        if bucket.bucket_name.trim().is_empty() {
            return Err(SdkError::Conformance(
                "RateLimitBucket has an empty bucket_name".into(),
            ));
        }
        if bucket.limit > 0 && bucket.remaining > bucket.limit {
            return Err(SdkError::Conformance(format!(
                "RateLimitBucket `{}` reports remaining ({}) > limit ({})",
                bucket.bucket_name, bucket.remaining, bucket.limit
            )));
        }
    }

    // 5. Unknown procedure must return ErrorCode::Unimplemented
    const UNKNOWN_SPEC: Spec = Spec::client(
        "/suyori.plugin.v1.PluginService/__ConformanceProbeUnknown",
        StreamType::Unary,
    );
    match call_unary::<_, _, GetManifestResponseView<'static>>(
        &transport,
        &config,
        UNKNOWN_SPEC,
        GetManifestRequest::default(),
        CallOptions::default(),
    )
    .await
    {
        Ok(_) => {
            return Err(SdkError::Conformance(
                "unknown RPC procedure unexpectedly succeeded".into(),
            ));
        }
        Err(err) if err.code == ErrorCode::Unimplemented => {}
        Err(err) => {
            return Err(SdkError::Conformance(format!(
                "unknown RPC procedure returned {:?} instead of Unimplemented",
                err.code
            )));
        }
    }

    // 6. Every declared manifest category must have its service registered and reachable
    fixtures.check_categories(&declared_categories)?;
    for category in declared_categories {
        probe_declared_category(&transport, &config, category, fixtures).await?;
    }

    Ok(())
}

async fn probe_declared_category<T>(
    transport: &T,
    config: &ClientConfig,
    category: PluginCategory,
    fixtures: &MediaFixtures,
) -> Result<(), SdkError>
where
    T: ClientTransport,
    <T::ResponseBody as suyori_contracts::connectrpc::http_body::Body>::Error:
        Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let t = transport.clone();
    let c = config.clone();
    match category {
        PluginCategory::PLUGIN_CATEGORY_IDENTITY => IdentityPluginServiceClient::new(t, c)
            .get_identity_capabilities(GetIdentityCapabilitiesRequest::default())
            .await
            .map(|_| ())
            .map_err(|err| category_probe_err(category, "GetIdentityCapabilities", err)),
        PluginCategory::PLUGIN_CATEGORY_LIBRARY => LibraryPluginServiceClient::new(t, c)
            .get_library_capabilities(GetLibraryCapabilitiesRequest::default())
            .await
            .map(|_| ())
            .map_err(|err| category_probe_err(category, "GetLibraryCapabilities", err)),
        PluginCategory::PLUGIN_CATEGORY_METADATA => MetadataPluginServiceClient::new(t, c)
            .get_metadata_capabilities(GetMetadataCapabilitiesRequest::default())
            .await
            .map(|_| ())
            .map_err(|err| category_probe_err(category, "GetMetadataCapabilities", err)),
        PluginCategory::PLUGIN_CATEGORY_MAPPING => MappingPluginServiceClient::new(t, c)
            .get_mapping_capabilities(GetMappingCapabilitiesRequest::default())
            .await
            .map(|_| ())
            .map_err(|err| category_probe_err(category, "GetMappingCapabilities", err)),
        PluginCategory::PLUGIN_CATEGORY_CATALOG => CatalogPluginServiceClient::new(t, c)
            .list_catalog_definitions(ListCatalogDefinitionsRequest::default())
            .await
            .map(|_| ())
            .map_err(|err| category_probe_err(category, "ListCatalogDefinitions", err)),
        PluginCategory::PLUGIN_CATEGORY_RECOMMENDATION => {
            RecommendationPluginServiceClient::new(t, c)
                .get_recommendation_capabilities(GetRecommendationCapabilitiesRequest::default())
                .await
                .map(|_| ())
                .map_err(|err| category_probe_err(category, "GetRecommendationCapabilities", err))
        }
        PluginCategory::PLUGIN_CATEGORY_INDEXER => IndexerPluginServiceClient::new(t, c)
            .get_indexer_capabilities(GetIndexerCapabilitiesRequest::default())
            .await
            .map(|_| ())
            .map_err(|err| category_probe_err(category, "GetIndexerCapabilities", err)),
        PluginCategory::PLUGIN_CATEGORY_RELEASE_INTELLIGENCE => {
            ReleaseIntelligencePluginServiceClient::new(t, c)
                .get_release_intelligence_capabilities(
                    GetReleaseIntelligenceCapabilitiesRequest::default(),
                )
                .await
                .map(|_| ())
                .map_err(|err| {
                    category_probe_err(category, "GetReleaseIntelligenceCapabilities", err)
                })
        }
        PluginCategory::PLUGIN_CATEGORY_SOURCE => {
            media::source(t, c, fixtures.prewarm.as_ref()).await
        }
        PluginCategory::PLUGIN_CATEGORY_STORAGE => StoragePluginServiceClient::new(t, c)
            .get_storage_capabilities(GetStorageCapabilitiesRequest::default())
            .await
            .map(|_| ())
            .map_err(|err| category_probe_err(category, "GetStorageCapabilities", err)),
        PluginCategory::PLUGIN_CATEGORY_SUBTITLES => {
            let resp = SubtitlesPluginServiceClient::new(t, c)
                .get_subtitle_capabilities(GetSubtitleCapabilitiesRequest::default())
                .await
                .map_err(|err| category_probe_err(category, "GetSubtitleCapabilities", err))?
                .into_view()
                .to_owned_message();
            if !resp.capabilities.is_set() {
                return Err(SdkError::Conformance(
                    "GetSubtitleCapabilities omitted capabilities".into(),
                ));
            }
            Ok(())
        }
        PluginCategory::PLUGIN_CATEGORY_PLAYBACK_ENRICHMENT => {
            media::enrichment(t, c, fixtures.trickplay.as_ref()).await
        }
        PluginCategory::PLUGIN_CATEGORY_PLAYBACK_TRANSFORM => {
            media::transform(t, c, fixtures.transform.as_ref()).await
        }
        PluginCategory::PLUGIN_CATEGORY_NOTIFICATIONS => {
            NotificationsPluginServiceClient::new(t, c)
                .get_notification_capabilities(GetNotificationCapabilitiesRequest::default())
                .await
                .map(|_| ())
                .map_err(|err| category_probe_err(category, "GetNotificationCapabilities", err))
        }
        PluginCategory::PLUGIN_CATEGORY_PRESENCE => PresencePluginServiceClient::new(t, c)
            .get_presence_capabilities(GetPresenceCapabilitiesRequest::default())
            .await
            .map(|_| ())
            .map_err(|err| category_probe_err(category, "GetPresenceCapabilities", err)),
        PluginCategory::PLUGIN_CATEGORY_IMPORT_EXPORT => ImportExportPluginServiceClient::new(t, c)
            .get_import_export_capabilities(GetImportExportCapabilitiesRequest::default())
            .await
            .map(|_| ())
            .map_err(|err| category_probe_err(category, "GetImportExportCapabilities", err)),
        PluginCategory::PLUGIN_CATEGORY_UNSPECIFIED => Err(SdkError::Conformance(
            "cannot probe PLUGIN_CATEGORY_UNSPECIFIED".into(),
        )),
    }
}

fn category_probe_err(
    category: PluginCategory,
    rpc_name: &str,
    err: suyori_contracts::connectrpc::ConnectError,
) -> SdkError {
    SdkError::Conformance(format!(
        "manifest declares {category:?} but capability probe `{rpc_name}` failed: {:?}",
        err.code
    ))
}
