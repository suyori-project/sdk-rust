//! Independent Buf 1.76 wire samples. The short IDs below exercise field
//! boundaries, not application-level UUID validation. For example, convert
//! {"supportsPlaybackProgress":true,"boundProfileId":"p"} with
//! buf convert --type suyori.plugin.v1.PresenceCapabilities
//! --from '-#format=json' --to '-#format=bin'.

use suyori_contracts::buffa::Message;
use suyori_contracts::suyori::api::v1::{ListProfilesResponse, PlaybackPreferences};
use suyori_contracts::suyori::plugin::v1::PresenceCapabilities;

fn decode<M: Message>(bytes: &[u8]) -> M {
    let value = M::decode_from_slice(bytes).unwrap();
    assert_eq!(value.encode_to_vec(), bytes);
    value
}

#[test]
fn eligible_destinations_are_per_profile_and_do_not_imply_consent() {
    let list: ListProfilesResponse = decode(&[
        10, 14, 10, 1, 112, 42, 3, 50, 1, 97, 66, 1, 97, 66, 1, 98, 10, 6, 10, 1, 113, 66, 1, 99,
    ]);
    assert_eq!(list.profiles.len(), 2);
    let first = &list.profiles[0];
    assert_eq!(first.profile_id, "p");
    assert_eq!(first.available_presence_plugin_ids, ["a", "b"]);
    assert_eq!(
        first.playback_preferences.presence_plugin_id.as_deref(),
        Some("a")
    );
    let second = &list.profiles[1];
    assert_eq!(second.profile_id, "q");
    assert_eq!(second.available_presence_plugin_ids, ["c"]);
    assert_eq!(second.playback_preferences.presence_plugin_id, None);
}

#[test]
fn previous_preferences_and_explicit_revocation_have_no_destination() {
    let old: PlaybackPreferences = decode(&[40, 1]);
    assert!(old.prefer_original_audio);
    assert_eq!(old.presence_plugin_id, None);
    let clear: PlaybackPreferences = decode(&[40, 1, 50, 0]);
    assert!(clear.prefer_original_audio);
    assert_eq!(clear.presence_plugin_id.as_deref(), Some(""));
}

#[test]
fn progress_support_is_independent_of_the_profile_binding() {
    let old: PresenceCapabilities = decode(&[8, 1]);
    assert!(old.supports_playback_progress);
    assert_eq!(old.bound_profile_id, None);
    let bound: PresenceCapabilities = decode(&[8, 1, 26, 1, 112]);
    assert!(bound.supports_playback_progress);
    assert_eq!(bound.bound_profile_id.as_deref(), Some("p"));
    let unbound: PresenceCapabilities = decode(&[26, 0]);
    assert_eq!(unbound.bound_profile_id.as_deref(), Some(""));
}
