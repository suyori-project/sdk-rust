//! Contract v1.0.0 wire semantics verification tests.

use buffa::Message;
use suyori_contracts::buffa::{EnumValue, MessageField};
use suyori_contracts::suyori::api::v1::{
    GetMediaResponse, LibraryEntry, PlaybackResumeState, SyncConflict, TrackerLinkSummary,
};
use suyori_contracts::suyori::common::v1::{
    ClientCapabilities, DeliveryMode, EpisodeRef, ExternalId, MediaDomain,
};
use suyori_contracts::suyori::plugin::v1::{
    EnrichmentCapabilities, GetEnrichmentCapabilitiesResponse, GetSubtitleCapabilitiesResponse,
    LibraryCapabilities, MetadataCapabilities, RecommendationCapabilities, RemoteLibraryEntry,
    ResolveStreamRequest, SearchSubtitlesRequest, SourceCapabilities, SubtitleCapabilities,
};
use suyori_contracts::suyori::relay::v1::{
    RelayDestinationPolicy, RelayGrant, RelayGrantKind, RelayGrantLimits, RelayRenewalReason,
    RenewRelayGrantRequest, RenewRelayGrantResponse, ResolveRelayGrantRequest,
    ResolveRelayGrantResponse, RevocationEvent, RevocationEventKind, WatchRevocationsRequest,
    WatchRevocationsResponse,
};

#[test]
fn episode_number_zero_is_wire_distinct_from_unset() {
    let ep_zero = EpisodeRef {
        episode_number: Some(0),
        ..Default::default()
    };
    let ep_unset = EpisodeRef {
        episode_number: None,
        ..Default::default()
    };

    let bytes_zero = ep_zero.encode_to_vec();
    let bytes_unset = ep_unset.encode_to_vec();
    assert_ne!(bytes_zero, bytes_unset);
    assert!(!bytes_zero.is_empty());
    assert!(bytes_unset.is_empty());

    let decoded_zero = EpisodeRef::decode_from_slice(&bytes_zero).unwrap();
    let decoded_unset = EpisodeRef::decode_from_slice(&bytes_unset).unwrap();
    assert_eq!(decoded_zero.episode_number, Some(0));
    assert_eq!(decoded_unset.episode_number, None);
}

#[test]
fn v1_additions_round_trip() {
    let remote = RemoteLibraryEntry {
        clear_started_at: true,
        clear_completed_at: true,
        ..Default::default()
    };
    let decoded_remote = RemoteLibraryEntry::decode_from_slice(&remote.encode_to_vec()).unwrap();
    assert!(decoded_remote.clear_started_at);
    assert!(decoded_remote.clear_completed_at);

    let resume = PlaybackResumeState {
        canonical_episode_id: Some("ep-1".into()),
        position_seconds: 123.5,
        duration_seconds: 1440.0,
        ..Default::default()
    };
    let entry = LibraryEntry {
        resume: MessageField::some(resume.clone()),
        ..Default::default()
    };
    let decoded_entry = LibraryEntry::decode_from_slice(&entry.encode_to_vec()).unwrap();
    assert_eq!(
        decoded_entry.resume.as_option().map(|r| r.position_seconds),
        Some(123.5)
    );

    let media = GetMediaResponse {
        episode_progress: vec![resume],
        ..Default::default()
    };
    let decoded_media = GetMediaResponse::decode_from_slice(&media.encode_to_vec()).unwrap();
    assert_eq!(decoded_media.episode_progress.len(), 1);

    let sub_caps = GetSubtitleCapabilitiesResponse {
        capabilities: MessageField::some(SubtitleCapabilities {
            supports_file_hash_search: true,
            ..Default::default()
        }),
        ..Default::default()
    };
    assert!(
        GetSubtitleCapabilitiesResponse::decode_from_slice(&sub_caps.encode_to_vec())
            .unwrap()
            .capabilities
            .as_option()
            .is_some_and(|c| c.supports_file_hash_search)
    );

    let enrich_caps = GetEnrichmentCapabilitiesResponse {
        capabilities: MessageField::some(EnrichmentCapabilities {
            supports_segments: true,
            supports_chapters: false,
            supports_trickplay: true,
            ..Default::default()
        }),
        ..Default::default()
    };
    let decoded_enrich =
        GetEnrichmentCapabilitiesResponse::decode_from_slice(&enrich_caps.encode_to_vec()).unwrap();
    assert!(
        decoded_enrich
            .capabilities
            .as_option()
            .is_some_and(|c| c.supports_segments && !c.supports_chapters && c.supports_trickplay)
    );
}

#[test]
fn v1_1_additive_fields_preserve_v1_0_wire_compatibility() {
    // Pre-v1.1.0 ClientCapabilities payload (supports_direct_redirect=true, max_bit_depth=10)
    // produced by Buf 1.76 against contracts fd0e4a07.
    let v1_0_client_bytes: &[u8] = &[104, 1, 120, 10];
    let decoded_v1_0 = ClientCapabilities::decode_from_slice(v1_0_client_bytes).unwrap();
    #[allow(deprecated)]
    {
        assert!(decoded_v1_0.supports_direct_redirect);
    }
    assert_eq!(decoded_v1_0.max_bit_depth, 10);
    assert!(!decoded_v1_0.supports_webgpu);
    assert!(decoded_v1_0.supplemental_video_codecs.is_empty());
    assert!(decoded_v1_0.supplemental_audio_codecs.is_empty());
    assert!(decoded_v1_0.supported_subtitle_renderers.is_empty());
    assert!(!decoded_v1_0.supports_tone_mapping);
    assert_eq!(decoded_v1_0.encode_to_vec(), v1_0_client_bytes);

    // v1.1.0 WebGPU ClientCapabilities vector from Buf 1.76.
    let v1_1_client_bytes: &[u8] = &[
        128, 1, 1, 138, 1, 4, 104, 101, 118, 99, 138, 1, 3, 97, 118, 49, 146, 1, 4, 102, 108, 97,
        99, 154, 1, 6, 106, 97, 115, 115, 117, 98, 160, 1, 1,
    ];
    let decoded_v1_1 = ClientCapabilities::decode_from_slice(v1_1_client_bytes).unwrap();
    assert!(decoded_v1_1.supports_webgpu);
    assert_eq!(decoded_v1_1.supplemental_video_codecs, ["hevc", "av1"]);
    assert_eq!(decoded_v1_1.supplemental_audio_codecs, ["flac"]);
    assert_eq!(decoded_v1_1.supported_subtitle_renderers, ["jassub"]);
    assert!(decoded_v1_1.supports_tone_mapping);
    assert_eq!(decoded_v1_1.encode_to_vec(), v1_1_client_bytes);

    // Deprecated v1.0 redirect delivery enum/flags remain wire-compatible.
    #[allow(deprecated)]
    {
        assert_eq!(
            EnumValue::from(DeliveryMode::DELIVERY_MODE_DIRECT_REDIRECT).to_i32(),
            1
        );
        let src_caps = SourceCapabilities {
            supports_direct_redirect: true,
            ..Default::default()
        };
        assert!(
            SourceCapabilities::decode_from_slice(&src_caps.encode_to_vec())
                .unwrap()
                .supports_direct_redirect
        );
        let resolve = ResolveStreamRequest {
            prefer_direct_redirect: true,
            ..Default::default()
        };
        assert!(
            ResolveStreamRequest::decode_from_slice(&resolve.encode_to_vec())
                .unwrap()
                .prefer_direct_redirect
        );
    }

    // ExternalId.globally_unique_episode_id vector from Buf 1.76.
    let ext_bytes: &[u8] = &[
        10, 10, 101, 120, 97, 109, 112, 108, 101, 95, 105, 100, 16, 1, 26, 2, 52, 50, 48, 1,
    ];
    let ext = ExternalId::decode_from_slice(ext_bytes).unwrap();
    assert_eq!(ext.provider, "example_id");
    assert_eq!(ext.domain, MediaDomain::MEDIA_DOMAIN_ANIME);
    assert_eq!(ext.value, "42");
    assert!(ext.globally_unique_episode_id);
    assert_eq!(ext.encode_to_vec(), ext_bytes);

    // LibraryCapabilities vector from Buf 1.76.
    let lib_bytes: &[u8] = &[
        130, 1, 10, 101, 120, 97, 109, 112, 108, 101, 95, 105, 100, 138, 1, 10, 101, 120, 97, 109,
        112, 108, 101, 95, 105, 100, 138, 1, 6, 97, 108, 116, 95, 105, 100,
    ];
    let lib = LibraryCapabilities::decode_from_slice(lib_bytes).unwrap();
    assert_eq!(lib.native_id_provider, "example_id");
    assert_eq!(lib.supported_id_providers, ["example_id", "alt_id"]);
    assert_eq!(lib.encode_to_vec(), lib_bytes);

    // MetadataCapabilities, RecommendationCapabilities, SubtitleCapabilities, SearchSubtitlesRequest.
    let meta = MetadataCapabilities {
        native_id_provider: "example_meta".into(),
        ..Default::default()
    };
    assert_eq!(
        MetadataCapabilities::decode_from_slice(&meta.encode_to_vec())
            .unwrap()
            .native_id_provider,
        "example_meta"
    );
    let rec = RecommendationCapabilities {
        supports_seed_media: true,
        supported_seed_id_providers: vec!["example_id".into()],
        ..Default::default()
    };
    assert_eq!(
        RecommendationCapabilities::decode_from_slice(&rec.encode_to_vec())
            .unwrap()
            .supported_seed_id_providers,
        ["example_id"]
    );
    let sub = SubtitleCapabilities {
        supports_file_hash_search: true,
        supported_hash_algorithms: vec!["example_hash".into()],
        ..Default::default()
    };
    assert_eq!(
        SubtitleCapabilities::decode_from_slice(&sub.encode_to_vec())
            .unwrap()
            .supported_hash_algorithms,
        ["example_hash"]
    );
    let mut search = SearchSubtitlesRequest {
        file_hash: "legacy-digest".into(),
        ..Default::default()
    };
    search
        .file_hashes
        .insert("example_hash".into(), "deadbeef".into());
    let decoded_search =
        SearchSubtitlesRequest::decode_from_slice(&search.encode_to_vec()).unwrap();
    assert_eq!(decoded_search.file_hash, "legacy-digest");
    assert_eq!(
        decoded_search
            .file_hashes
            .get("example_hash")
            .map(String::as_str),
        Some("deadbeef")
    );

    // plugin_display_name vectors from Buf 1.76.
    let conflict_bytes: &[u8] = &[
        10, 2, 99, 49, 74, 15, 69, 120, 97, 109, 112, 108, 101, 32, 84, 114, 97, 99, 107, 101, 114,
    ];
    let conflict = SyncConflict::decode_from_slice(conflict_bytes).unwrap();
    assert_eq!(conflict.conflict_id, "c1");
    assert_eq!(conflict.plugin_display_name, "Example Tracker");
    assert_eq!(conflict.encode_to_vec(), conflict_bytes);

    let link_bytes: &[u8] = &[
        10, 15, 116, 114, 97, 99, 107, 101, 114, 95, 101, 120, 97, 109, 112, 108, 101, 58, 15, 69,
        120, 97, 109, 112, 108, 101, 32, 84, 114, 97, 99, 107, 101, 114,
    ];
    let link = TrackerLinkSummary::decode_from_slice(link_bytes).unwrap();
    assert_eq!(link.plugin_id, "tracker_example");
    assert_eq!(link.plugin_display_name, "Example Tracker");
    assert_eq!(link.encode_to_vec(), link_bytes);
}

#[test]
fn relay_v1_messages_match_buf_vectors_and_round_trip() {
    let grant_bytes: &[u8] = &[
        10, 2, 103, 49, 18, 2, 115, 49, 24, 1, 32, 2, 42, 37, 104, 116, 116, 112, 115, 58, 47, 47,
        111, 114, 105, 103, 105, 110, 46, 101, 120, 97, 109, 112, 108, 101, 46, 116, 101, 115, 116,
        47, 109, 101, 100, 105, 97, 46, 109, 107, 118, 50, 11, 10, 6, 120, 45, 116, 101, 115, 116,
        18, 1, 118, 58, 16, 118, 105, 100, 101, 111, 47, 120, 45, 109, 97, 116, 114, 111, 115, 107,
        97, 64, 128, 8, 72, 1, 82, 6, 8, 128, 193, 177, 217, 6, 88, 1, 98, 8, 8, 4, 16, 128, 16,
        24, 128, 4, 106, 9, 16, 3, 24, 1, 32, 1, 40, 136, 39,
    ];
    let grant = RelayGrant::decode_from_slice(grant_bytes).unwrap();
    assert_eq!(grant.grant_id, "g1");
    assert_eq!(grant.session_id, "s1");
    assert_eq!(grant.kind, RelayGrantKind::RELAY_GRANT_KIND_STREAM);
    assert_eq!(grant.revision, 2);
    assert_eq!(grant.upstream_url, "https://origin.example.test/media.mkv");
    assert_eq!(
        grant.upstream_headers.get("x-test").map(String::as_str),
        Some("v")
    );
    assert_eq!(grant.content_type.as_deref(), Some("video/x-matroska"));
    assert_eq!(grant.content_length, Some(1024));
    assert!(grant.supports_byte_range);
    assert!(grant.renewable);
    assert_eq!(grant.limits.max_concurrent_streams, 4);
    assert_eq!(grant.limits.max_response_bytes, Some(2048));
    assert_eq!(grant.limits.max_bytes_per_second, Some(512));
    assert!(!grant.destination_policy.allow_private_networks);
    assert_eq!(grant.destination_policy.max_redirects, 3);
    assert!(grant.destination_policy.allow_cross_host_redirects);
    assert!(grant.destination_policy.require_tls);
    assert_eq!(grant.destination_policy.upstream_timeout_ms, 5000);
    assert_eq!(grant.encode_to_vec(), grant_bytes);

    let event_bytes: &[u8] = &[
        10, 33, 8, 7, 16, 1, 26, 2, 115, 49, 42, 15, 115, 101, 115, 115, 105, 111, 110, 95, 115,
        116, 111, 112, 112, 101, 100, 50, 6, 8, 128, 193, 177, 217, 6,
    ];
    let watch = WatchRevocationsResponse::decode_from_slice(event_bytes).unwrap();
    assert_eq!(watch.event.sequence, 7);
    assert_eq!(
        watch.event.kind,
        RevocationEventKind::REVOCATION_EVENT_KIND_SESSION_REVOKED
    );
    assert_eq!(watch.event.session_id, "s1");
    assert_eq!(watch.event.reason, "session_stopped");
    assert_eq!(watch.encode_to_vec(), event_bytes);

    let resolve_req = ResolveRelayGrantRequest {
        ticket: "opaque-ticket".into(),
        expected_kind: RelayGrantKind::RELAY_GRANT_KIND_ASSET.into(),
        relay_instance_id: "relay-1".into(),
        ..Default::default()
    };
    assert_eq!(
        ResolveRelayGrantRequest::decode_from_slice(&resolve_req.encode_to_vec()).unwrap(),
        resolve_req
    );
    let resolve_resp = ResolveRelayGrantResponse {
        grant: MessageField::some(grant.clone()),
        ..Default::default()
    };
    assert_eq!(
        ResolveRelayGrantResponse::decode_from_slice(&resolve_resp.encode_to_vec()).unwrap(),
        resolve_resp
    );
    let renew_req = RenewRelayGrantRequest {
        ticket: "opaque-ticket".into(),
        grant_id: "g1".into(),
        current_revision: 2,
        reason: RelayRenewalReason::RELAY_RENEWAL_REASON_UPSTREAM_REJECTED.into(),
        upstream_status_code: Some(403),
        relay_instance_id: "relay-1".into(),
        ..Default::default()
    };
    assert_eq!(
        RenewRelayGrantRequest::decode_from_slice(&renew_req.encode_to_vec()).unwrap(),
        renew_req
    );
    let renew_resp = RenewRelayGrantResponse {
        grant: MessageField::some(RelayGrant {
            revision: 3,
            limits: MessageField::some(RelayGrantLimits::default()),
            destination_policy: MessageField::some(RelayDestinationPolicy::default()),
            ..grant
        }),
        ..Default::default()
    };
    assert_eq!(
        RenewRelayGrantResponse::decode_from_slice(&renew_resp.encode_to_vec()).unwrap(),
        renew_resp
    );
    let watch_req = WatchRevocationsRequest {
        relay_instance_id: "relay-1".into(),
        after_sequence: 6,
        ..Default::default()
    };
    assert_eq!(
        WatchRevocationsRequest::decode_from_slice(&watch_req.encode_to_vec()).unwrap(),
        watch_req
    );
    let grant_revoked = RevocationEvent {
        sequence: 8,
        kind: RevocationEventKind::REVOCATION_EVENT_KIND_GRANT_REVOKED.into(),
        grant_id: "g1".into(),
        ..Default::default()
    };
    assert_eq!(
        RevocationEvent::decode_from_slice(&grant_revoked.encode_to_vec()).unwrap(),
        grant_revoked
    );
}
