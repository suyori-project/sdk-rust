//! Buf 1.76 vectors independent of Rust code generation. For example, pass
//! {"authorizationUrl":"a","flowContext":"AQID"} through buf convert with
//! --type suyori.plugin.v1.StartTrackerOAuthResponse --from '-#format=json'
//! --to '-#format=bin'. Keep these tests runnable without JSON features.

use suyori_contracts::buffa::{EnumValue, Message};
use suyori_contracts::suyori::api::v1::{GetMediaResponse, ListProfilesResponse};
use suyori_contracts::suyori::common::v1::{MediaDomain, RelationType};
use suyori_contracts::suyori::plugin::v1::{
    ExchangeTrackerOAuthRequest, RefreshTrackerOAuthRequest, SearchByIdsRequest,
    StartTrackerOAuthResponse,
};

fn decode<M: Message>(bytes: &[u8]) -> M {
    let message = M::decode_from_slice(bytes).unwrap();
    assert_eq!(message.encode_to_vec(), bytes);
    message
}

#[test]
fn opaque_tracker_state_survives_the_private_handshake() {
    let started: StartTrackerOAuthResponse = decode(&[10, 1, 97, 18, 3, 1, 2, 3]);
    assert_eq!(started.authorization_url, "a");
    assert_eq!(started.flow_context.as_slice(), &[1, 2, 3]);
    let exchange: ExchangeTrackerOAuthRequest = decode(&[10, 1, 99, 18, 1, 117, 26, 3, 1, 2, 3]);
    assert_eq!(exchange.code, "c");
    assert_eq!(exchange.flow_context, started.flow_context);
    let refresh: RefreshTrackerOAuthRequest = decode(&[10, 1, 114, 18, 1, 117]);
    assert_eq!(refresh.redirect_uri, "u");
    assert_eq!(exchange.redirect_uri, refresh.redirect_uri);
}

#[test]
fn canonical_id_and_domain_survive_title_fallback() {
    let search: SearchByIdsRequest = decode(&[10, 5, 10, 1, 120, 16, 1, 42, 1, 81]);
    assert_eq!(search.media.canonical_id, "x");
    assert_eq!(
        search.media.domain,
        EnumValue::from(MediaDomain::MEDIA_DOMAIN_ANIME)
    );
    assert_eq!(search.search_title, "Q");
}

#[test]
fn profile_providers_and_linked_media_keep_their_domains() {
    let list: ListProfilesResponse = decode(&[18, 10, 10, 1, 116, 18, 1, 84, 26, 2, 1, 3]);
    assert!(list.profiles.is_empty());
    let provider = &list.available_trackers[0];
    assert_eq!(provider.plugin_id, "t");
    assert_eq!(provider.display_name, "T");
    assert_eq!(
        provider.domains,
        vec![
            EnumValue::from(MediaDomain::MEDIA_DOMAIN_ANIME),
            EnumValue::from(MediaDomain::MEDIA_DOMAIN_MOVIE)
        ]
    );
    let media: GetMediaResponse = decode(&[
        26, 18, 8, 2, 18, 5, 10, 1, 120, 16, 1, 26, 7, 10, 2, 101, 110, 18, 1, 66,
    ]);
    let linked = &media.relations[0];
    assert_eq!(
        linked.relation_type,
        EnumValue::from(RelationType::RELATION_TYPE_SEQUEL)
    );
    assert_eq!(linked.target.canonical_id, "x");
    assert_eq!(
        linked.target.domain,
        EnumValue::from(MediaDomain::MEDIA_DOMAIN_ANIME)
    );
    assert_eq!(linked.titles[0].language, "en");
    assert_eq!(linked.titles[0].value, "B");
}

#[test]
fn older_messages_still_round_trip_without_new_fields() {
    assert!(
        decode::<StartTrackerOAuthResponse>(&[10, 1, 97])
            .flow_context
            .is_empty()
    );
    assert!(
        decode::<ExchangeTrackerOAuthRequest>(&[10, 1, 99, 18, 1, 117])
            .flow_context
            .is_empty()
    );
    assert!(
        decode::<RefreshTrackerOAuthRequest>(&[10, 1, 114])
            .redirect_uri
            .is_empty()
    );
    assert!(
        decode::<SearchByIdsRequest>(&[10, 5, 10, 1, 120, 16, 1])
            .search_title
            .is_empty()
    );
    assert!(
        decode::<ListProfilesResponse>(&[10, 3, 10, 1, 112])
            .available_trackers
            .is_empty()
    );
    assert!(decode::<GetMediaResponse>(&[10, 0]).relations.is_empty());
}
