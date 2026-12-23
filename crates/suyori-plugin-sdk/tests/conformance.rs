//! Integration tests exercising `suyori-plugin-sdk` end-to-end over in-memory ConnectRPC,
//! live TCP, path-prefixed Axum multiplexing, TLS client construction, and negative conformance cases.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::routing::get;
use http::Uri;
use suyori_plugin_sdk::conformance::{
    assert_plugin_conformance, assert_plugin_conformance_tcp, assert_plugin_conformance_uri,
};
use suyori_plugin_sdk::suyori_contracts::connectrpc::{
    ConnectError, Encodable, RequestContext, Response, ServiceRequest, ServiceResult,
};
use suyori_plugin_sdk::suyori_contracts::suyori::common::v1::MediaDomain;
use suyori_plugin_sdk::suyori_contracts::suyori::plugin::v1::{
    BatchGetMediaMetadataRequest, BatchGetMediaMetadataResponse, BatchResolveIdsRequest,
    BatchResolveIdsResponse, DeleteRemoteEntriesRequest, DeleteRemoteEntriesResponse,
    ExchangeTrackerOAuthRequest, ExchangeTrackerOAuthResponse, FetchSubtitleRequest,
    FetchSubtitleResponse, GetActivityWatermarkRequest, GetActivityWatermarkResponse,
    GetDatasetRevisionRequest, GetDatasetRevisionResponse, GetEpisodesMetadataRequest,
    GetEpisodesMetadataResponse, GetLibraryCapabilitiesRequest, GetLibraryCapabilitiesResponse,
    GetMappingCapabilitiesRequest, GetMappingCapabilitiesResponse, GetMediaMetadataRequest,
    GetMediaMetadataResponse, GetMetadataCapabilitiesRequest, GetMetadataCapabilitiesResponse,
    GetRecommendationCapabilitiesRequest, GetRecommendationCapabilitiesResponse,
    GetRecommendationsRequest, GetRecommendationsResponse, GetSubtitleCapabilitiesRequest,
    GetSubtitleCapabilitiesResponse, LibraryCapabilities, LibraryPluginService,
    LibraryPluginServiceExt, ListRemoteDeltaRequest, ListRemoteDeltaResponse,
    ListRemoteEntriesRequest, ListRemoteEntriesResponse, MappingPluginService,
    MappingPluginServiceExt, MetadataCapabilities, MetadataPluginService, MetadataPluginServiceExt,
    PluginCategory, PluginManifest, RateLimitBucket, RecommendationCapabilities,
    RecommendationPluginService, RecommendationPluginServiceExt, RefreshTrackerOAuthRequest,
    RefreshTrackerOAuthResponse, ResolveIdsRequest, ResolveIdsResponse, SearchMediaMetadataRequest,
    SearchMediaMetadataResponse, SearchSubtitlesRequest, SearchSubtitlesResponse,
    StartTrackerOAuthRequest, StartTrackerOAuthResponse, SubtitleCapabilities,
    SubtitlesPluginService, SubtitlesPluginServiceExt, UpsertRemoteEntriesRequest,
    UpsertRemoteEntriesResponse,
};
use suyori_plugin_sdk::{
    ConfigValidation, HealthReport, ManifestBuilder, PluginLifecycle, PluginServer, bind_axum,
    build_http_client, read_secret_file,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::oneshot;

#[derive(Clone)]
struct DummyMetadataPlugin {
    manifest: PluginManifest,
    bad_rate_limit: bool,
}

impl DummyMetadataPlugin {
    fn new(id: &str) -> Self {
        let manifest = ManifestBuilder::new(id, "Dummy Metadata", "0.1.0", "MIT")
            .category(PluginCategory::PLUGIN_CATEGORY_METADATA)
            .domain(MediaDomain::MEDIA_DOMAIN_ANIME)
            .egress_host("api.example.invalid")
            .supports_batching(true)
            .build()
            .expect("valid manifest");
        Self {
            manifest,
            bad_rate_limit: false,
        }
    }

    fn with_bad_rate_limit(mut self) -> Self {
        self.bad_rate_limit = true;
        self
    }

    fn build_server(self) -> PluginServer {
        let svc = Arc::new(self.clone());
        PluginServer::with_lifecycle(self).register(move |router| svc.register(router))
    }
}

impl PluginLifecycle for DummyMetadataPlugin {
    fn manifest(&self) -> &PluginManifest {
        &self.manifest
    }

    async fn health_check(&self) -> HealthReport {
        HealthReport::healthy("ready").with_detail("mode", "test")
    }

    async fn validate_config(
        &self,
        _config: Option<
            &suyori_plugin_sdk::suyori_contracts::buffa_types::google::protobuf::Struct,
        >,
    ) -> ConfigValidation {
        ConfigValidation::ok()
    }

    async fn rate_limits(&self) -> Vec<RateLimitBucket> {
        if self.bad_rate_limit {
            vec![RateLimitBucket {
                bucket_name: "api".into(),
                limit: 10,
                remaining: 99,
                ..Default::default()
            }]
        } else {
            vec![RateLimitBucket {
                bucket_name: "api".into(),
                limit: 60,
                remaining: 55,
                ..Default::default()
            }]
        }
    }
}

impl MetadataPluginService for DummyMetadataPlugin {
    async fn get_metadata_capabilities<'a>(
        &'a self,
        _ctx: RequestContext,
        _request: ServiceRequest<'_, GetMetadataCapabilitiesRequest>,
    ) -> ServiceResult<impl Encodable<GetMetadataCapabilitiesResponse> + Send + use<'a>> {
        Ok(Response::new(GetMetadataCapabilitiesResponse {
            capabilities: suyori_plugin_sdk::suyori_contracts::buffa::MessageField::some(
                MetadataCapabilities {
                    native_id_provider: "example_meta".into(),
                    supported_id_providers: vec!["example_meta".into()],
                    ..Default::default()
                },
            ),
            ..Default::default()
        }))
    }

    async fn get_media_metadata<'a>(
        &'a self,
        _ctx: RequestContext,
        _request: ServiceRequest<'_, GetMediaMetadataRequest>,
    ) -> ServiceResult<impl Encodable<GetMediaMetadataResponse> + Send + use<'a>> {
        Err::<Response<GetMediaMetadataResponse>, _>(ConnectError::not_found("not found"))
    }

    async fn batch_get_media_metadata<'a>(
        &'a self,
        _ctx: RequestContext,
        _request: ServiceRequest<'_, BatchGetMediaMetadataRequest>,
    ) -> ServiceResult<impl Encodable<BatchGetMediaMetadataResponse> + Send + use<'a>> {
        Ok(Response::new(BatchGetMediaMetadataResponse::default()))
    }

    async fn get_episodes_metadata<'a>(
        &'a self,
        _ctx: RequestContext,
        _request: ServiceRequest<'_, GetEpisodesMetadataRequest>,
    ) -> ServiceResult<impl Encodable<GetEpisodesMetadataResponse> + Send + use<'a>> {
        Ok(Response::new(GetEpisodesMetadataResponse::default()))
    }

    async fn search_media_metadata<'a>(
        &'a self,
        _ctx: RequestContext,
        _request: ServiceRequest<'_, SearchMediaMetadataRequest>,
    ) -> ServiceResult<impl Encodable<SearchMediaMetadataResponse> + Send + use<'a>> {
        Ok(Response::new(SearchMediaMetadataResponse::default()))
    }
}

#[derive(Clone)]
struct DummyMappingPlugin {
    manifest: PluginManifest,
}

impl DummyMappingPlugin {
    fn new(id: &str) -> Self {
        let manifest = ManifestBuilder::new(id, "Dummy Mapping", "0.1.0", "MIT")
            .category(PluginCategory::PLUGIN_CATEGORY_MAPPING)
            .domain(MediaDomain::MEDIA_DOMAIN_ANIME)
            .build()
            .expect("valid manifest");
        Self { manifest }
    }

    fn build_server(self) -> PluginServer {
        let svc = Arc::new(self.clone());
        PluginServer::with_lifecycle(self).register(move |router| svc.register(router))
    }
}

impl PluginLifecycle for DummyMappingPlugin {
    fn manifest(&self) -> &PluginManifest {
        &self.manifest
    }

    async fn health_check(&self) -> HealthReport {
        HealthReport::healthy("mapping ready")
    }
}

impl MappingPluginService for DummyMappingPlugin {
    async fn get_mapping_capabilities<'a>(
        &'a self,
        _ctx: RequestContext,
        _request: ServiceRequest<'_, GetMappingCapabilitiesRequest>,
    ) -> ServiceResult<impl Encodable<GetMappingCapabilitiesResponse> + Send + use<'a>> {
        Ok(Response::new(GetMappingCapabilitiesResponse {
            capabilities: suyori_plugin_sdk::suyori_contracts::buffa::MessageField::some(
                Default::default(),
            ),
            ..Default::default()
        }))
    }

    async fn resolve_ids<'a>(
        &'a self,
        _ctx: RequestContext,
        _request: ServiceRequest<'_, ResolveIdsRequest>,
    ) -> ServiceResult<impl Encodable<ResolveIdsResponse> + Send + use<'a>> {
        Ok(Response::new(ResolveIdsResponse::default()))
    }

    async fn batch_resolve_ids<'a>(
        &'a self,
        _ctx: RequestContext,
        _request: ServiceRequest<'_, BatchResolveIdsRequest>,
    ) -> ServiceResult<impl Encodable<BatchResolveIdsResponse> + Send + use<'a>> {
        Ok(Response::new(BatchResolveIdsResponse::default()))
    }

    async fn get_dataset_revision<'a>(
        &'a self,
        _ctx: RequestContext,
        _request: ServiceRequest<'_, GetDatasetRevisionRequest>,
    ) -> ServiceResult<impl Encodable<GetDatasetRevisionResponse> + Send + use<'a>> {
        Ok(Response::new(GetDatasetRevisionResponse {
            revision: "test-rev".into(),
            ..Default::default()
        }))
    }
}

#[tokio::test]
async fn in_memory_connectrpc_conformance_passes() {
    let router = DummyMetadataPlugin::new("metadata_dummy")
        .build_server()
        .into_router();
    assert_plugin_conformance(router)
        .await
        .expect("in-memory conformance should pass");
}

#[tokio::test]
async fn missing_category_service_fails_conformance() {
    // Declares PLUGIN_CATEGORY_METADATA in manifest, but only registers PluginService.
    let router =
        PluginServer::with_lifecycle(DummyMetadataPlugin::new("metadata_missing")).into_router();
    let err = assert_plugin_conformance(router)
        .await
        .expect_err("missing declared category service must fail conformance");
    assert!(
        err.to_string().contains("GetMetadataCapabilities"),
        "unexpected error message: {err}"
    );
}

#[tokio::test]
async fn invalid_rate_limit_bucket_fails_conformance() {
    let router = DummyMetadataPlugin::new("metadata_bad_rl")
        .with_bad_rate_limit()
        .build_server()
        .into_router();
    let err = assert_plugin_conformance(router)
        .await
        .expect_err("remaining > limit must fail conformance");
    assert!(
        err.to_string().contains("remaining (99) > limit (10)"),
        "unexpected error message: {err}"
    );
}

#[tokio::test]
async fn loopback_tcp_connectrpc_conformance_passes() {
    let addr: SocketAddr = "127.0.0.1:0".parse().expect("valid addr");
    let bound = DummyMetadataPlugin::new("metadata_tcp")
        .build_server()
        .bind(addr)
        .await
        .expect("bind loopback");
    let bound_addr = bound.local_addr();
    let (tx, rx) = oneshot::channel::<()>();

    let server_task = tokio::spawn(async move {
        bound
            .serve_until(async move {
                let _ = rx.await;
            })
            .await
    });

    assert_plugin_conformance_tcp(bound_addr)
        .await
        .expect("loopback TCP conformance should pass");

    let _ = tx.send(());
    server_task
        .await
        .expect("join server task")
        .expect("clean shutdown");
}

#[tokio::test]
async fn axum_multiplexed_path_prefix_conformance_and_http_routes_pass() {
    let alpha = DummyMetadataPlugin::new("metadata_alpha")
        .build_server()
        .with_http_routes(axum::Router::new().route("/custom", get(|| async { "custom-ok" })));
    let beta = DummyMappingPlugin::new("mapping_beta")
        .build_server()
        .into_axum_router();

    let multiplexed = axum::Router::new()
        .route("/healthz", get(|| async { "runner-ok" }))
        .nest("/plugins/metadata_alpha", alpha)
        .nest("/plugins/mapping_beta", beta);

    let addr: SocketAddr = "127.0.0.1:0".parse().expect("valid addr");
    let bound = bind_axum(addr, multiplexed).await.expect("bind axum");
    let bound_addr = bound.local_addr();
    let (tx, rx) = oneshot::channel::<()>();

    let server_task = tokio::spawn(async move {
        bound
            .serve_until(async move {
                let _ = rx.await;
            })
            .await
    });

    let alpha_uri: Uri = format!("http://{bound_addr}/plugins/metadata_alpha")
        .parse()
        .expect("valid alpha URI");
    let beta_uri: Uri = format!("http://{bound_addr}/plugins/mapping_beta")
        .parse()
        .expect("valid beta URI");

    assert_plugin_conformance_uri(&alpha_uri)
        .await
        .expect("multiplexed metadata_alpha conformance should pass");
    assert_plugin_conformance_uri(&beta_uri)
        .await
        .expect("multiplexed mapping_beta conformance should pass");

    // Verify plugin-level /healthz and custom HTTP route over raw HTTP/1.1
    let health_resp = raw_http_get(bound_addr, "/plugins/metadata_alpha/healthz").await;
    assert!(
        health_resp.starts_with("HTTP/1.1 200") && health_resp.contains("\"state\":\"healthy\""),
        "unexpected healthz response: {health_resp}"
    );
    let custom_resp = raw_http_get(bound_addr, "/plugins/metadata_alpha/custom").await;
    assert!(
        custom_resp.starts_with("HTTP/1.1 200") && custom_resp.ends_with("custom-ok"),
        "unexpected custom route response: {custom_resp}"
    );

    let _ = tx.send(());
    server_task
        .await
        .expect("join axum task")
        .expect("clean shutdown");
}

async fn raw_http_get(addr: SocketAddr, path: &str) -> String {
    let mut tcp = tokio::net::TcpStream::connect(addr)
        .await
        .expect("connect loopback");
    let req = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
    tcp.write_all(req.as_bytes()).await.expect("write request");
    let mut buf = Vec::new();
    tcp.read_to_end(&mut buf).await.expect("read response");
    String::from_utf8(buf).expect("valid utf-8 response")
}

#[test]
fn build_http_client_supports_http_and_https_and_rejects_unknown_scheme() {
    let http_uri: Uri = "http://127.0.0.1:50051/plugins/alpha".parse().unwrap();
    let https_uri: Uri = "https://plugins.example.invalid/plugins/alpha"
        .parse()
        .unwrap();
    let ftp_uri: Uri = "ftp://example.invalid/file".parse().unwrap();

    assert!(build_http_client(&http_uri).is_ok());
    assert!(build_http_client(&https_uri).is_ok());
    assert!(build_http_client(&ftp_uri).is_err());
}

#[test]
fn manifest_builder_rejects_invalid_identifiers_and_semver() {
    assert!(
        ManifestBuilder::new("BadUpper", "Bad", "0.1.0", "MIT")
            .category(PluginCategory::PLUGIN_CATEGORY_METADATA)
            .build()
            .is_err()
    );
    assert!(
        ManifestBuilder::new("good_id", "Bad Version", "not-semver", "MIT")
            .category(PluginCategory::PLUGIN_CATEGORY_METADATA)
            .build()
            .is_err()
    );
    assert!(
        ManifestBuilder::new("good_id", "No Category", "0.1.0", "MIT")
            .build()
            .is_err()
    );
}

#[test]
fn secret_reader_trims_and_redacts_debug() {
    let dir = std::env::temp_dir().join(format!("suyori-sdk-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("mkdir");
    let path = dir.join("token");
    std::fs::write(&path, "super-secret-value\n").expect("write");

    let uri = format!("file://{}", path.display());
    let secret = read_secret_file(&uri).expect("read secret");
    assert_eq!(secret.expose(), "super-secret-value");
    assert_eq!(format!("{secret:?}"), "SecretString([REDACTED])");

    let _ = std::fs::remove_dir_all(&dir);
}

#[derive(Clone)]
struct CapabilityPlugin {
    manifest: PluginManifest,
    library_caps: Option<LibraryCapabilities>,
    metadata_caps: Option<MetadataCapabilities>,
    recommendation_caps: Option<RecommendationCapabilities>,
    subtitle_caps: Option<SubtitleCapabilities>,
}

impl CapabilityPlugin {
    fn for_category(id: &str, category: PluginCategory) -> Self {
        let manifest = ManifestBuilder::new(id, "Capability Probe", "0.1.0", "MIT")
            .category(category)
            .domain(MediaDomain::MEDIA_DOMAIN_ANIME)
            .build()
            .expect("valid manifest");
        Self {
            manifest,
            library_caps: None,
            metadata_caps: None,
            recommendation_caps: None,
            subtitle_caps: None,
        }
    }
}

impl PluginLifecycle for CapabilityPlugin {
    fn manifest(&self) -> &PluginManifest {
        &self.manifest
    }

    async fn health_check(&self) -> HealthReport {
        HealthReport::healthy("ready")
    }
}

impl LibraryPluginService for CapabilityPlugin {
    async fn get_library_capabilities<'a>(
        &'a self,
        _ctx: RequestContext,
        _req: ServiceRequest<'_, GetLibraryCapabilitiesRequest>,
    ) -> ServiceResult<impl Encodable<GetLibraryCapabilitiesResponse> + Send + use<'a>> {
        Ok(Response::new(GetLibraryCapabilitiesResponse {
            capabilities: self.library_caps.clone().into(),
            ..Default::default()
        }))
    }
    async fn list_remote_entries<'a>(
        &'a self,
        _ctx: RequestContext,
        _req: ServiceRequest<'_, ListRemoteEntriesRequest>,
    ) -> ServiceResult<impl Encodable<ListRemoteEntriesResponse> + Send + use<'a>> {
        Ok(Response::new(ListRemoteEntriesResponse::default()))
    }
    async fn list_remote_delta<'a>(
        &'a self,
        _ctx: RequestContext,
        _req: ServiceRequest<'_, ListRemoteDeltaRequest>,
    ) -> ServiceResult<impl Encodable<ListRemoteDeltaResponse> + Send + use<'a>> {
        Ok(Response::new(ListRemoteDeltaResponse::default()))
    }
    async fn upsert_remote_entries<'a>(
        &'a self,
        _ctx: RequestContext,
        _req: ServiceRequest<'_, UpsertRemoteEntriesRequest>,
    ) -> ServiceResult<impl Encodable<UpsertRemoteEntriesResponse> + Send + use<'a>> {
        Ok(Response::new(UpsertRemoteEntriesResponse::default()))
    }
    async fn delete_remote_entries<'a>(
        &'a self,
        _ctx: RequestContext,
        _req: ServiceRequest<'_, DeleteRemoteEntriesRequest>,
    ) -> ServiceResult<impl Encodable<DeleteRemoteEntriesResponse> + Send + use<'a>> {
        Ok(Response::new(DeleteRemoteEntriesResponse::default()))
    }
    async fn start_tracker_o_auth<'a>(
        &'a self,
        _ctx: RequestContext,
        _req: ServiceRequest<'_, StartTrackerOAuthRequest>,
    ) -> ServiceResult<impl Encodable<StartTrackerOAuthResponse> + Send + use<'a>> {
        Err::<Response<StartTrackerOAuthResponse>, _>(ConnectError::unimplemented("unused"))
    }
    async fn exchange_tracker_o_auth<'a>(
        &'a self,
        _ctx: RequestContext,
        _req: ServiceRequest<'_, ExchangeTrackerOAuthRequest>,
    ) -> ServiceResult<impl Encodable<ExchangeTrackerOAuthResponse> + Send + use<'a>> {
        Err::<Response<ExchangeTrackerOAuthResponse>, _>(ConnectError::unimplemented("unused"))
    }
    async fn refresh_tracker_o_auth<'a>(
        &'a self,
        _ctx: RequestContext,
        _req: ServiceRequest<'_, RefreshTrackerOAuthRequest>,
    ) -> ServiceResult<impl Encodable<RefreshTrackerOAuthResponse> + Send + use<'a>> {
        Err::<Response<RefreshTrackerOAuthResponse>, _>(ConnectError::unimplemented("unused"))
    }
    async fn get_activity_watermark<'a>(
        &'a self,
        _ctx: RequestContext,
        _req: ServiceRequest<'_, GetActivityWatermarkRequest>,
    ) -> ServiceResult<impl Encodable<GetActivityWatermarkResponse> + Send + use<'a>> {
        Ok(Response::new(GetActivityWatermarkResponse::default()))
    }
}

impl MetadataPluginService for CapabilityPlugin {
    async fn get_metadata_capabilities<'a>(
        &'a self,
        _ctx: RequestContext,
        _req: ServiceRequest<'_, GetMetadataCapabilitiesRequest>,
    ) -> ServiceResult<impl Encodable<GetMetadataCapabilitiesResponse> + Send + use<'a>> {
        Ok(Response::new(GetMetadataCapabilitiesResponse {
            capabilities: self.metadata_caps.clone().into(),
            ..Default::default()
        }))
    }
    async fn get_media_metadata<'a>(
        &'a self,
        _ctx: RequestContext,
        _req: ServiceRequest<'_, GetMediaMetadataRequest>,
    ) -> ServiceResult<impl Encodable<GetMediaMetadataResponse> + Send + use<'a>> {
        Err::<Response<GetMediaMetadataResponse>, _>(ConnectError::not_found("unused"))
    }
    async fn batch_get_media_metadata<'a>(
        &'a self,
        _ctx: RequestContext,
        _req: ServiceRequest<'_, BatchGetMediaMetadataRequest>,
    ) -> ServiceResult<impl Encodable<BatchGetMediaMetadataResponse> + Send + use<'a>> {
        Ok(Response::new(BatchGetMediaMetadataResponse::default()))
    }
    async fn get_episodes_metadata<'a>(
        &'a self,
        _ctx: RequestContext,
        _req: ServiceRequest<'_, GetEpisodesMetadataRequest>,
    ) -> ServiceResult<impl Encodable<GetEpisodesMetadataResponse> + Send + use<'a>> {
        Ok(Response::new(GetEpisodesMetadataResponse::default()))
    }
    async fn search_media_metadata<'a>(
        &'a self,
        _ctx: RequestContext,
        _req: ServiceRequest<'_, SearchMediaMetadataRequest>,
    ) -> ServiceResult<impl Encodable<SearchMediaMetadataResponse> + Send + use<'a>> {
        Ok(Response::new(SearchMediaMetadataResponse::default()))
    }
}

impl RecommendationPluginService for CapabilityPlugin {
    async fn get_recommendation_capabilities<'a>(
        &'a self,
        _ctx: RequestContext,
        _req: ServiceRequest<'_, GetRecommendationCapabilitiesRequest>,
    ) -> ServiceResult<impl Encodable<GetRecommendationCapabilitiesResponse> + Send + use<'a>> {
        Ok(Response::new(GetRecommendationCapabilitiesResponse {
            capabilities: self.recommendation_caps.clone().into(),
            ..Default::default()
        }))
    }
    async fn get_recommendations<'a>(
        &'a self,
        _ctx: RequestContext,
        _req: ServiceRequest<'_, GetRecommendationsRequest>,
    ) -> ServiceResult<impl Encodable<GetRecommendationsResponse> + Send + use<'a>> {
        Ok(Response::new(GetRecommendationsResponse::default()))
    }
}

impl SubtitlesPluginService for CapabilityPlugin {
    async fn get_subtitle_capabilities<'a>(
        &'a self,
        _ctx: RequestContext,
        _req: ServiceRequest<'_, GetSubtitleCapabilitiesRequest>,
    ) -> ServiceResult<impl Encodable<GetSubtitleCapabilitiesResponse> + Send + use<'a>> {
        Ok(Response::new(GetSubtitleCapabilitiesResponse {
            capabilities: self.subtitle_caps.clone().into(),
            ..Default::default()
        }))
    }
    async fn search_subtitles<'a>(
        &'a self,
        _ctx: RequestContext,
        _req: ServiceRequest<'_, SearchSubtitlesRequest>,
    ) -> ServiceResult<impl Encodable<SearchSubtitlesResponse> + Send + use<'a>> {
        Ok(Response::new(SearchSubtitlesResponse::default()))
    }
    async fn fetch_subtitle<'a>(
        &'a self,
        _ctx: RequestContext,
        _req: ServiceRequest<'_, FetchSubtitleRequest>,
    ) -> ServiceResult<impl Encodable<FetchSubtitleResponse> + Send + use<'a>> {
        Err::<Response<FetchSubtitleResponse>, _>(ConnectError::not_found("unused"))
    }
}

#[tokio::test]
async fn capability_declarations_are_enforced_for_library_metadata_recommendation_and_subtitles() {
    // Library: missing native_id_provider and supported_id_providers fail; valid passes.
    let mut lib =
        CapabilityPlugin::for_category("lib_caps", PluginCategory::PLUGIN_CATEGORY_LIBRARY);
    let err = assert_plugin_conformance(
        PluginServer::with_lifecycle(lib.clone())
            .register(|r| LibraryPluginServiceExt::register(Arc::new(lib.clone()), r))
            .into_router(),
    )
    .await
    .unwrap_err();
    assert!(err.to_string().contains("omitted capabilities"), "{err}");

    lib.library_caps = Some(LibraryCapabilities {
        native_id_provider: "example_id".into(),
        ..Default::default()
    });
    let err = assert_plugin_conformance(
        PluginServer::with_lifecycle(lib.clone())
            .register(|r| LibraryPluginServiceExt::register(Arc::new(lib.clone()), r))
            .into_router(),
    )
    .await
    .unwrap_err();
    assert!(err.to_string().contains("supported_id_providers"), "{err}");

    lib.library_caps = Some(LibraryCapabilities {
        native_id_provider: "example_id".into(),
        supported_id_providers: vec!["example_id".into(), "example_id".into()],
        ..Default::default()
    });
    let err = assert_plugin_conformance(
        PluginServer::with_lifecycle(lib.clone())
            .register(|r| LibraryPluginServiceExt::register(Arc::new(lib.clone()), r))
            .into_router(),
    )
    .await
    .unwrap_err();
    assert!(err.to_string().contains("duplicate entry"), "{err}");

    lib.library_caps = Some(LibraryCapabilities {
        native_id_provider: "example_id".into(),
        supported_id_providers: vec!["example_id".into(), "alt_id".into()],
        ..Default::default()
    });
    assert_plugin_conformance(
        PluginServer::with_lifecycle(lib.clone())
            .register(|r| LibraryPluginServiceExt::register(Arc::new(lib), r))
            .into_router(),
    )
    .await
    .expect("valid library capabilities should pass");

    // Metadata: requires normalized native_id_provider.
    let mut meta =
        CapabilityPlugin::for_category("meta_caps", PluginCategory::PLUGIN_CATEGORY_METADATA);
    meta.metadata_caps = Some(MetadataCapabilities {
        native_id_provider: "BadCase".into(),
        ..Default::default()
    });
    let err = assert_plugin_conformance(
        PluginServer::with_lifecycle(meta.clone())
            .register(|r| MetadataPluginServiceExt::register(Arc::new(meta), r))
            .into_router(),
    )
    .await
    .unwrap_err();
    assert!(err.to_string().contains("normalized lowercase"), "{err}");

    // Recommendation: requires supported_seed_id_providers when supports_seed_media is true.
    let mut rec =
        CapabilityPlugin::for_category("rec_caps", PluginCategory::PLUGIN_CATEGORY_RECOMMENDATION);
    rec.recommendation_caps = Some(RecommendationCapabilities {
        supports_seed_media: true,
        ..Default::default()
    });
    let err = assert_plugin_conformance(
        PluginServer::with_lifecycle(rec.clone())
            .register(|r| RecommendationPluginServiceExt::register(Arc::new(rec.clone()), r))
            .into_router(),
    )
    .await
    .unwrap_err();
    assert!(
        err.to_string().contains("supported_seed_id_providers"),
        "{err}"
    );

    rec.recommendation_caps = Some(RecommendationCapabilities {
        supports_seed_media: false,
        ..Default::default()
    });
    assert_plugin_conformance(
        PluginServer::with_lifecycle(rec.clone())
            .register(|r| RecommendationPluginServiceExt::register(Arc::new(rec), r))
            .into_router(),
    )
    .await
    .expect("recommendation without seed media may omit seed ID providers");

    // Subtitles: requires supported_hash_algorithms when supports_file_hash_search is true.
    let mut sub =
        CapabilityPlugin::for_category("sub_caps", PluginCategory::PLUGIN_CATEGORY_SUBTITLES);
    sub.subtitle_caps = Some(SubtitleCapabilities {
        supports_file_hash_search: true,
        ..Default::default()
    });
    let err = assert_plugin_conformance(
        PluginServer::with_lifecycle(sub.clone())
            .register(|r| SubtitlesPluginServiceExt::register(Arc::new(sub.clone()), r))
            .into_router(),
    )
    .await
    .unwrap_err();
    assert!(
        err.to_string().contains("supported_hash_algorithms"),
        "{err}"
    );

    sub.subtitle_caps = Some(SubtitleCapabilities {
        supports_file_hash_search: false,
        ..Default::default()
    });
    assert_plugin_conformance(
        PluginServer::with_lifecycle(sub.clone())
            .register(|r| SubtitlesPluginServiceExt::register(Arc::new(sub), r))
            .into_router(),
    )
    .await
    .expect("subtitles without hash search may omit hash algorithms");
}
