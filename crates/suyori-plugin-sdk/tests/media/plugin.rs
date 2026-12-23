//! Test-only service exercising all three generated media RPC interfaces.

use std::sync::{Arc, Mutex};

use suyori_contracts::buffa::MessageField;
use suyori_contracts::connectrpc::{
    ConnectError, Encodable, RequestContext, Response, ServiceRequest, ServiceResult,
};
use suyori_contracts::suyori::common::v1::DeliveryMode::DELIVERY_MODE_LOSSLESS_REMUX;
use suyori_contracts::suyori::plugin::v1::*;
use suyori_plugin_sdk::{HealthReport, ManifestBuilder, PluginLifecycle, PluginServer};

#[derive(Clone)]
pub struct MediaPlugin {
    pub manifest: PluginManifest,
    pub supports_prewarm: bool,
    pub reservation: Option<PrewarmCandidateResponse>,
    pub sheet: Option<TrickplaySheet>,
    pub session: StartTransformSessionResponse,
    pub cleanup_error: bool,
    pub calls: Arc<Mutex<Vec<&'static str>>>,
}

impl Default for MediaPlugin {
    fn default() -> Self {
        use PluginCategory::*;
        let sheet = TrickplaySheet {
            interval_seconds: 5,
            tile_width: 160,
            tile_height: 90,
            columns: 4,
            rows: 4,
            sprite_urls: vec!["https://media.example.test/tiles.webp".into()],
            vtt_url: Some("https://media.example.test/tiles.vtt".into()),
            ..Default::default()
        };
        let output = MediaStreamDescriptor {
            session_id: "transform".into(),
            delivery_mode: DELIVERY_MODE_LOSSLESS_REMUX.into(),
            stream_url: "https://media.example.test/out.mp4".into(),
            container: "mp4".into(),
            ..Default::default()
        };
        Self {
            manifest: ManifestBuilder::new("media_test", "Media test", "0.1.0", "MIT")
                .category(PLUGIN_CATEGORY_SOURCE)
                .category(PLUGIN_CATEGORY_SUBTITLES)
                .category(PLUGIN_CATEGORY_PLAYBACK_ENRICHMENT)
                .category(PLUGIN_CATEGORY_PLAYBACK_TRANSFORM)
                .build()
                .unwrap(),
            supports_prewarm: true,
            reservation: Some(PrewarmCandidateResponse {
                accepted: true,
                session_id: Some("prewarm".into()),
                expires_at: MessageField::some(
                    (std::time::SystemTime::now() + std::time::Duration::from_secs(120)).into(),
                ),
                ..Default::default()
            }),
            sheet: Some(sheet.clone()),
            session: StartTransformSessionResponse {
                transform_session_id: output.session_id.clone(),
                playlist_or_stream_url: output.stream_url.clone(),
                active_mode: output.delivery_mode,
                output_stream: MessageField::some(output),
                embedded_subtitles: vec![SubtitleTrack {
                    track_id: "sub1".into(),
                    format: "ass".into(),
                    url: Some("https://media.example.test/sub.ass".into()),
                    font_urls: vec!["https://media.example.test/font.ttf".into()],
                    ..Default::default()
                }],
                chapters: vec![ChapterMark {
                    title: "Intro".into(),
                    end_seconds: 5.,
                    ..Default::default()
                }],
                trickplay: MessageField::some(sheet),
                ..Default::default()
            },
            cleanup_error: false,
            calls: Default::default(),
        }
    }
}

impl MediaPlugin {
    pub fn server(&self) -> PluginServer {
        let plugin = Arc::new(self.clone());
        PluginServer::with_lifecycle(self.clone())
            .register(|r| SourcePluginServiceExt::register(plugin.clone(), r))
            .register(|r| SubtitlesPluginServiceExt::register(plugin.clone(), r))
            .register(|r| PlaybackEnrichmentPluginServiceExt::register(plugin.clone(), r))
            .register(|r| PlaybackTransformPluginServiceExt::register(plugin, r))
    }

    fn record(&self, call: &'static str) {
        self.calls.lock().unwrap().push(call);
    }
}

impl PluginLifecycle for MediaPlugin {
    fn manifest(&self) -> &PluginManifest {
        &self.manifest
    }

    async fn health_check(&self) -> HealthReport {
        HealthReport::healthy("test endpoint")
    }
}

macro_rules! unused {
    ($name:ident, $req:ty, $resp:ty) => {
        async fn $name<'a>(
            &'a self,
            _: RequestContext,
            _: ServiceRequest<'_, $req>,
        ) -> ServiceResult<impl Encodable<$resp> + Send + use<'a>> {
            Err::<Response<$resp>, _>(ConnectError::unimplemented("unexpected RPC"))
        }
    };
}

impl SourcePluginService for MediaPlugin {
    async fn get_source_capabilities<'a>(
        &'a self,
        _: RequestContext,
        _: ServiceRequest<'_, GetSourceCapabilitiesRequest>,
    ) -> ServiceResult<impl Encodable<GetSourceCapabilitiesResponse> + Send + use<'a>> {
        Ok(Response::new(GetSourceCapabilitiesResponse {
            capabilities: MessageField::some(SourceCapabilities {
                supports_prewarm: self.supports_prewarm,
                ..Default::default()
            }),
            ..Default::default()
        }))
    }

    async fn prewarm_candidate<'a>(
        &'a self,
        _: RequestContext,
        req: ServiceRequest<'_, PrewarmCandidateRequest>,
    ) -> ServiceResult<impl Encodable<PrewarmCandidateResponse> + Send + use<'a>> {
        self.record("prewarm");
        let req = req.to_owned_message();
        assert!(!req.allow_uncached);
        if let Some(candidate) = req.candidate.as_option() {
            assert_eq!(candidate.candidate_id, "cached");
        }
        self.reservation
            .clone()
            .map(Response::new)
            .ok_or_else(|| ConnectError::unimplemented("sensitive upstream text"))
    }

    async fn release_source_session<'a>(
        &'a self,
        _: RequestContext,
        req: ServiceRequest<'_, ReleaseSourceSessionRequest>,
    ) -> ServiceResult<impl Encodable<ReleaseSourceSessionResponse> + Send + use<'a>> {
        assert_eq!(req.session_id, "prewarm");
        self.record("release");
        if self.cleanup_error {
            return Err(ConnectError::internal("sensitive upstream text"));
        }
        Ok(Response::new(ReleaseSourceSessionResponse::default()))
    }

    unused!(
        check_availability,
        CheckAvailabilityRequest,
        CheckAvailabilityResponse
    );
    unused!(resolve_stream, ResolveStreamRequest, ResolveStreamResponse);
}

impl SubtitlesPluginService for MediaPlugin {
    async fn get_subtitle_capabilities<'a>(
        &'a self,
        _: RequestContext,
        _: ServiceRequest<'_, GetSubtitleCapabilitiesRequest>,
    ) -> ServiceResult<impl Encodable<GetSubtitleCapabilitiesResponse> + Send + use<'a>> {
        Ok(Response::new(GetSubtitleCapabilitiesResponse {
            capabilities: MessageField::some(SubtitleCapabilities {
                supported_formats: vec!["ass".into(), "srt".into()],
                supports_file_hash_search: true,
                supports_release_title_search: true,
                supported_hash_algorithms: vec!["example_hash".into()],
                ..Default::default()
            }),
            ..Default::default()
        }))
    }

    unused!(
        search_subtitles,
        SearchSubtitlesRequest,
        SearchSubtitlesResponse
    );
    unused!(fetch_subtitle, FetchSubtitleRequest, FetchSubtitleResponse);
}

impl PlaybackEnrichmentPluginService for MediaPlugin {
    async fn get_enrichment_capabilities<'a>(
        &'a self,
        _: RequestContext,
        _: ServiceRequest<'_, GetEnrichmentCapabilitiesRequest>,
    ) -> ServiceResult<impl Encodable<GetEnrichmentCapabilitiesResponse> + Send + use<'a>> {
        Ok(Response::new(GetEnrichmentCapabilitiesResponse {
            capabilities: MessageField::some(EnrichmentCapabilities {
                supports_segments: true,
                supports_trickplay: self.sheet.is_some(),
                ..Default::default()
            }),
            ..Default::default()
        }))
    }

    async fn get_playback_segments<'a>(
        &'a self,
        _: RequestContext,
        _: ServiceRequest<'_, GetPlaybackSegmentsRequest>,
    ) -> ServiceResult<impl Encodable<GetPlaybackSegmentsResponse> + Send + use<'a>> {
        Ok(Response::new(GetPlaybackSegmentsResponse::default()))
    }

    async fn get_trickplay<'a>(
        &'a self,
        _: RequestContext,
        req: ServiceRequest<'_, GetTrickplayRequest>,
    ) -> ServiceResult<impl Encodable<GetTrickplayResponse> + Send + use<'a>> {
        let input = req.to_owned_message();
        if input.stream_url.is_empty() {
            return Err(ConnectError::invalid_argument("missing stream"));
        }
        assert_eq!(input.stream_url, super::URL);
        assert_eq!(input.required_headers["x-media-test"], "one");
        self.record("trickplay");
        Ok(Response::new(GetTrickplayResponse {
            sheet: self
                .sheet
                .clone()
                .map(MessageField::some)
                .unwrap_or_default(),
            ..Default::default()
        }))
    }

    unused!(get_chapters, GetChaptersRequest, GetChaptersResponse);
}

impl PlaybackTransformPluginService for MediaPlugin {
    async fn get_transform_capabilities<'a>(
        &'a self,
        _: RequestContext,
        _: ServiceRequest<'_, GetTransformCapabilitiesRequest>,
    ) -> ServiceResult<impl Encodable<GetTransformCapabilitiesResponse> + Send + use<'a>> {
        Ok(Response::new(GetTransformCapabilitiesResponse {
            capabilities: MessageField::some(TransformCapabilities {
                supported_modes: vec![DELIVERY_MODE_LOSSLESS_REMUX.into()],
                ..Default::default()
            }),
            ..Default::default()
        }))
    }

    async fn start_transform_session<'a>(
        &'a self,
        _: RequestContext,
        req: ServiceRequest<'_, StartTransformSessionRequest>,
    ) -> ServiceResult<impl Encodable<StartTransformSessionResponse> + Send + use<'a>> {
        self.record("start");
        assert_eq!(req.to_owned_message().source_stream.stream_url, super::URL);
        Ok(Response::new(self.session.clone()))
    }

    async fn stop_transform_session<'a>(
        &'a self,
        _: RequestContext,
        req: ServiceRequest<'_, StopTransformSessionRequest>,
    ) -> ServiceResult<impl Encodable<StopTransformSessionResponse> + Send + use<'a>> {
        self.record("stop");
        assert_eq!(req.transform_session_id, "transform");
        if self.cleanup_error {
            return Err(ConnectError::internal("sensitive upstream text"));
        }
        Ok(Response::new(StopTransformSessionResponse::default()))
    }

    unused!(probe_media, ProbeMediaRequest, ProbeMediaResponse);
    unused!(
        generate_trickplay,
        GenerateTrickplayRequest,
        GenerateTrickplayResponse
    );
    unused!(plan_transform, PlanTransformRequest, PlanTransformResponse);
}
