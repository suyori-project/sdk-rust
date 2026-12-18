//! Protobuf vectors produced from the pinned schema by Buf 1.76, independent
//! of Rust code generation. Run these even for builds without the JSON codec.
//! Example: echo '{"profileId":"p"}' | buf convert . --type suyori.api.v1.DeleteProfileRequest
//! --from '-#format=json' --to '-#format=bin' | od -An -tu1

use suyori_contracts::buffa::Message;
use suyori_contracts::suyori::api::v1::*;
use suyori_contracts::suyori::common::v1::MediaDomain;

fn decode<M: Message>(bytes: &[u8]) -> M {
    let message = M::decode_from_slice(bytes).unwrap();
    assert_eq!(message.encode_to_vec(), bytes);
    message
}

#[test]
fn profile_updates_preserve_explicit_unspecified_domain() {
    let update: UpdateProfileRequest = decode(&[10, 1, 112, 18, 1, 78, 24, 1, 40, 0]);
    assert_eq!(update.profile_id, "p");
    assert_eq!(update.name.as_deref(), Some("N"));
    assert!(update.make_default);
    assert_eq!(
        update.default_domain,
        Some(MediaDomain::MEDIA_DOMAIN_UNSPECIFIED.into())
    );
    assert_eq!(
        decode::<DeleteProfileRequest>(&[10, 1, 112]).profile_id,
        "p"
    );
}

#[test]
fn watch_together_clock_and_seek_event() {
    let clock: GetServerTimeResponse = decode(&[10, 2, 8, 2]);
    assert_eq!(clock.server_time.seconds, 2);
    let envelope: WatchTogetherEnvelope =
        decode(&[18, 15, 8, 4, 18, 11, 49, 0, 0, 0, 0, 0, 0, 18, 64, 64, 99]);
    let Some(watch_together_envelope::Payload::Event(event)) = envelope.payload else {
        panic!("expected a server event");
    };
    assert_eq!(
        event.kind,
        WatchTogetherEventKind::WATCH_TOGETHER_EVENT_KIND_SEEK
    );
    assert_eq!(event.room.revision, 99);
    assert_eq!(event.room.position_seconds, 4.5);
}

#[test]
fn archive_options_and_chunks_keep_distinct_tags() {
    use import_user_data_request::Payload;
    let options: ImportUserDataRequest = decode(&[10, 7, 10, 1, 112, 16, 1, 24, 1]);
    let Some(Payload::Options(options)) = options.payload else {
        panic!("expected import options");
    };
    assert_eq!(options.profile_id.as_deref(), Some("p"));
    assert!(options.dry_run);
    assert_eq!(
        options.merge_policy,
        ImportMergePolicy::IMPORT_MERGE_POLICY_KEEP_EXISTING
    );
    let import: ImportUserDataRequest = decode(&[18, 3, 0, 1, 255]);
    let export: ExportUserDataResponse = decode(&[10, 3, 0, 1, 255]);
    assert_eq!(export.archive_chunk, [0, 1, 255]);
    assert_eq!(
        import.payload,
        Some(Payload::ArchiveChunk(export.archive_chunk))
    );
}

#[test]
fn shared_and_per_track_fonts_remain_separate() {
    let playback: ResolvePlaybackResponse = decode(&[
        26, 13, 10, 1, 115, 74, 3, 116, 119, 111, 82, 3, 115, 117, 98, 66, 3, 111, 110, 101, 82, 2,
        105, 100,
    ]);
    assert_eq!(playback.selected_option_id, "id");
    assert_eq!(playback.font_urls, ["one"]);
    assert_eq!(playback.subtitles[0].font_urls, ["two"]);
    assert_eq!(playback.subtitles[0].url.as_deref(), Some("sub"));
}
