//! Contract v1.0.0 wire semantics verification tests.

use buffa::Message;
use suyori_contracts::buffa::MessageField;
use suyori_contracts::suyori::api::v1::{GetMediaResponse, LibraryEntry, PlaybackResumeState};
use suyori_contracts::suyori::common::v1::EpisodeRef;
use suyori_contracts::suyori::plugin::v1::{
    EnrichmentCapabilities, GetEnrichmentCapabilitiesResponse, GetSubtitleCapabilitiesResponse,
    RemoteLibraryEntry, SubtitleCapabilities,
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
