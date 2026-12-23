//! Category probes for media inputs and session lifetimes.

mod metadata;

use std::time::SystemTime;

use suyori_contracts::connectrpc::client::{ClientConfig, ClientTransport};
use suyori_contracts::connectrpc::{ConnectError, ErrorCode, http_body::Body};
use suyori_contracts::suyori::plugin::v1::{
    GetEnrichmentCapabilitiesRequest, GetPlaybackSegmentsRequest, GetSourceCapabilitiesRequest,
    GetTransformCapabilitiesRequest, GetTrickplayRequest, PlaybackEnrichmentPluginServiceClient,
    PlaybackTransformPluginServiceClient, PluginCategory, PrewarmCandidateRequest,
    PrewarmCandidateResponse, ReleaseSourceSessionRequest, SourcePluginServiceClient,
    StartTransformSessionRequest, StopTransformSessionRequest,
};

use crate::SdkError;

/// Known-good inputs for optional media checks. Never include live credentials.
///
/// Without fixtures the harness checks capability declarations, probes optional
/// methods with empty inputs and avoids starting a transform. Supply a fixture
/// to require a successful response from its category on this endpoint.
#[derive(Default)]
pub struct MediaFixtures {
    /// A cached candidate expected to be accepted. Uncached acquisition is forbidden.
    pub prewarm: Option<PrewarmCandidateRequest>,
    /// A stream expected to yield a populated trickplay sheet.
    pub trickplay: Option<GetTrickplayRequest>,
    /// A stream and policy expected to start a transform session.
    pub transform: Option<StartTransformSessionRequest>,
}

impl MediaFixtures {
    pub(super) fn check_categories(&self, declared: &[PluginCategory]) -> Result<(), SdkError> {
        use PluginCategory::*;
        for (supplied, category) in [
            (self.prewarm.is_some(), PLUGIN_CATEGORY_SOURCE),
            (
                self.trickplay.is_some(),
                PLUGIN_CATEGORY_PLAYBACK_ENRICHMENT,
            ),
            (self.transform.is_some(), PLUGIN_CATEGORY_PLAYBACK_TRANSFORM),
        ] {
            if supplied && !declared.contains(&category) {
                return Err(invalid(
                    "fixture supplied for an undeclared plugin category",
                ));
            }
        }
        Ok(())
    }
}

fn invalid(message: &str) -> SdkError {
    SdkError::Conformance(message.into())
}

// Upstream error text can contain URLs, headers and other private input.
fn rpc_error(method: &str, error: ConnectError) -> SdkError {
    invalid(&format!("{method} failed: {:?}", error.code))
}

pub(super) async fn source<T>(
    transport: T,
    config: ClientConfig,
    fixture: Option<&PrewarmCandidateRequest>,
) -> Result<(), SdkError>
where
    T: ClientTransport,
    <T::ResponseBody as Body>::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let client = SourcePluginServiceClient::new(transport, config);
    let caps = client
        .get_source_capabilities(GetSourceCapabilitiesRequest::default())
        .await
        .map_err(|e| rpc_error("GetSourceCapabilities", e))?
        .into_view()
        .to_owned_message()
        .capabilities
        .into_option()
        .ok_or_else(|| invalid("GetSourceCapabilities omitted capabilities"))?;
    if !caps.supports_prewarm {
        return if fixture.is_none() {
            Ok(())
        } else {
            Err(invalid("source does not advertise supports_prewarm"))
        };
    }

    let request = fixture.cloned().unwrap_or_default();
    if request.allow_uncached || (fixture.is_some() && !request.candidate.is_set()) {
        return Err(invalid(
            "PrewarmCandidate requires a cached-only candidate fixture",
        ));
    }
    let response = match client.prewarm_candidate(request).await {
        Ok(response) => response.into_view().to_owned_message(),
        Err(e) if fixture.is_none() && e.code == ErrorCode::InvalidArgument => return Ok(()),
        Err(e) => return Err(rpc_error("PrewarmCandidate", e)),
    };
    let validation = check_reservation(&response, fixture.is_some());
    // Even a malformed response may have reserved a slot.
    if let Some(session_id) = response.session_id.filter(|id| !id.trim().is_empty()) {
        client
            .release_source_session(ReleaseSourceSessionRequest {
                session_id,
                ..Default::default()
            })
            .await
            .map_err(|e| rpc_error("ReleaseSourceSession", e))?;
    }
    validation
}

fn check_reservation(
    response: &PrewarmCandidateResponse,
    expect_accepted: bool,
) -> Result<(), SdkError> {
    if expect_accepted && !response.accepted {
        return Err(invalid(
            "PrewarmCandidate rejected a known cached candidate",
        ));
    }
    match (
        response.session_id.as_deref(),
        response.expires_at.as_option(),
    ) {
        (None, None) => Ok(()),
        (Some(id), Some(expires))
            if response.accepted
                && !id.trim().is_empty()
                && expires.seconds <= 253_402_300_799
                && SystemTime::try_from(expires.clone()).is_ok_and(|t| t > SystemTime::now()) =>
        {
            Ok(())
        }
        _ => Err(invalid(
            "PrewarmCandidate must reserve a session_id and future expires_at together only when accepted",
        )),
    }
}

pub(super) async fn enrichment<T>(
    transport: T,
    config: ClientConfig,
    fixture: Option<&GetTrickplayRequest>,
) -> Result<(), SdkError>
where
    T: ClientTransport,
    <T::ResponseBody as Body>::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let client = PlaybackEnrichmentPluginServiceClient::new(transport, config);
    let _caps = client
        .get_enrichment_capabilities(GetEnrichmentCapabilitiesRequest::default())
        .await
        .map_err(|e| rpc_error("GetEnrichmentCapabilities", e))?
        .into_view()
        .to_owned_message()
        .capabilities
        .into_option()
        .ok_or_else(|| invalid("GetEnrichmentCapabilities omitted capabilities"))?;
    if let Err(e) = client
        .get_playback_segments(GetPlaybackSegmentsRequest::default())
        .await
        && e.code != ErrorCode::InvalidArgument
    {
        return Err(rpc_error("GetPlaybackSegments", e));
    }
    if let Some(input) = fixture {
        metadata::check_stream(&input.stream_url, &input.required_headers, "GetTrickplay")?;
    }
    let result = client
        .get_trickplay(fixture.cloned().unwrap_or_default())
        .await;
    let response = match result {
        Ok(response) => response.into_view().to_owned_message(),
        Err(e) if fixture.is_none() && e.code == ErrorCode::InvalidArgument => return Ok(()),
        Err(e) => return Err(rpc_error("GetTrickplay", e)),
    };
    match response.sheet.as_option() {
        Some(sheet) => metadata::check_sheet(sheet),
        None if fixture.is_none() => Ok(()),
        None => Err(invalid("GetTrickplay omitted the expected sheet")),
    }
}

pub(super) async fn transform<T>(
    transport: T,
    config: ClientConfig,
    fixture: Option<&StartTransformSessionRequest>,
) -> Result<(), SdkError>
where
    T: ClientTransport,
    <T::ResponseBody as Body>::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let client = PlaybackTransformPluginServiceClient::new(transport, config);
    let caps = client
        .get_transform_capabilities(GetTransformCapabilitiesRequest::default())
        .await
        .map_err(|e| rpc_error("GetTransformCapabilities", e))?
        .into_view()
        .to_owned_message()
        .capabilities
        .into_option()
        .ok_or_else(|| invalid("GetTransformCapabilities omitted capabilities"))?;
    let Some(input) = fixture else {
        return Ok(());
    };
    let stream = input
        .source_stream
        .as_option()
        .ok_or_else(|| invalid("transform fixture requires a source stream"))?;
    metadata::check_stream(
        &stream.stream_url,
        &stream.required_headers,
        "StartTransformSession",
    )?;
    let session = client
        .start_transform_session(input.clone())
        .await
        .map_err(|e| rpc_error("StartTransformSession", e))?
        .into_view()
        .to_owned_message();

    let validation = metadata::check_session(&session, &caps, stream);
    if !session.transform_session_id.trim().is_empty() {
        client
            .stop_transform_session(StopTransformSessionRequest {
                transform_session_id: session.transform_session_id,
                ..Default::default()
            })
            .await
            .map_err(|e| rpc_error("StopTransformSession", e))?;
    }
    validation
}
