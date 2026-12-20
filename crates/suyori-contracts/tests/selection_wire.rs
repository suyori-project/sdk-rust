//! Binary presence semantics for consumers with all optional features disabled.
use suyori_contracts::buffa::{EnumValue, Message};
use suyori_contracts::suyori::api::v1::{
    PlaybackPreferences, ResolvePlaybackRequest, ResolvePlaybackResponse, StreamSelectionMode,
};
use suyori_contracts::suyori::common::v1::{CacheProgress, CacheState};

fn decode<M: Message>(bytes: &[u8]) -> M {
    let message = M::decode_from_slice(bytes).unwrap();
    assert_eq!(message.encode_to_vec(), bytes);
    message
}

#[test]
fn legacy_and_unknown_preferences_round_trip_without_resetting_selection() {
    let legacy = decode::<PlaybackPreferences>(&[24, 1]);
    assert!(legacy.auto_skip_intro);
    assert_eq!(legacy.stream_selection_mode, None);
    for (value, mode) in [
        (0, StreamSelectionMode::Unspecified.into()),
        (1, StreamSelectionMode::AutoBest.into()),
        (2, StreamSelectionMode::AlwaysChoose.into()),
        (77, EnumValue::Unknown(77)),
    ] {
        let prefs = decode::<PlaybackPreferences>(&[56, value]);
        assert_eq!(prefs.stream_selection_mode, Some(mode));
    }
}

#[test]
fn absent_progress_is_distinct_from_zero_percent() {
    let unknown = decode::<CacheProgress>(&[8, 2, 24, 4]);
    assert_eq!(unknown.state, EnumValue::from(CacheState::Caching));
    assert_eq!(unknown.progress_percent, None);
    let pending = decode::<ResolvePlaybackResponse>(&[
        82, 1, b'a', 90, 6, 8, 2, 16, 0, 24, 4, 98, 1, b'x', 106, 2, 8, 42,
    ]);
    assert!(pending.primary_stream.as_option().is_none());
    assert_eq!(pending.selected_option_id, "a");
    assert_eq!(pending.cache_progress.progress_percent, Some(0));
    assert_eq!(pending.cache_progress.retry_after_seconds, 4);
    assert_eq!(pending.acquisition_session_id.as_deref(), Some("x"));
    assert_eq!(pending.acquisition_expires_at.seconds, 42);
}

#[test]
fn old_resolves_carry_no_opt_in_or_exclusions() {
    let request = decode::<ResolvePlaybackRequest>(&[10, 1, b'p', 18, 1, b'm']);
    assert!(!request.acquire_uncached);
    assert!(!request.bypass_discovery_cache);
    assert!(request.exclude_option_ids.is_empty());
    assert!(request.acquisition_session_id.is_none());
    let playback = decode::<ResolvePlaybackResponse>(&[10, 3, 10, 1, b's']);
    assert_eq!(playback.primary_stream.session_id, "s");
    assert!(playback.cache_progress.as_option().is_none());
    assert!(playback.acquisition_session_id.is_none());
}
