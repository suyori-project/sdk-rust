//! File inventory and library projection samples from Buf 1.76, independent
//! of the Rust bindings. An empty inventory is encoded with --type
//! suyori.api.v1.GetMediaResponse and {"fileInventory":{}}.

use suyori_contracts::buffa::Message;
use suyori_contracts::suyori::api::v1::{
    GetMediaRequest, GetMediaResponse, ListLibraryEntriesRequest, ListLibraryEntriesResponse,
};

fn decode<M: Message>(bytes: &[u8]) -> M {
    let value = M::decode_from_slice(bytes).unwrap();
    assert_eq!(value.encode_to_vec(), bytes);
    value
}

#[test]
fn canonical_details_use_the_same_order_as_the_library_page() {
    let request: ListLibraryEntriesRequest = decode(&[10, 1, 112, 40, 1]);
    assert!(request.include_media);
    assert_eq!(request.profile_id, "p");
    let page: ListLibraryEntriesResponse = decode(&[
        10, 8, 10, 1, 112, 18, 3, 10, 1, 97, 10, 8, 10, 1, 112, 18, 3, 10, 1, 98, 26, 5, 10, 3, 10,
        1, 97, 26, 5, 10, 3, 10, 1, 98,
    ]);
    assert_eq!(page.entries.len(), 2);
    assert_eq!(page.media.len(), 2);
    for (entry, media) in page.entries.iter().zip(&page.media) {
        assert_eq!(entry.profile_id, request.profile_id);
        assert_eq!(entry.media.canonical_id, media.r#ref.canonical_id);
    }
}

#[test]
fn unsupported_empty_and_populated_inventory_are_distinct() {
    assert!(!decode::<ListLibraryEntriesRequest>(&[10, 1, 112]).include_media);
    assert!(
        decode::<GetMediaRequest>(&[10, 1, 112, 18, 1, 109])
            .file_client
            .as_option()
            .is_none()
    );
    assert!(
        decode::<GetMediaResponse>(&[10, 0])
            .file_inventory
            .as_option()
            .is_none()
    );
    let empty: GetMediaResponse = decode(&[34, 0]);
    assert!(
        empty
            .file_inventory
            .as_option()
            .is_some_and(|i| i.files.is_empty())
    );
    let request: GetMediaRequest = decode(&[10, 1, 112, 18, 1, 109, 26, 3, 10, 1, 100]);
    assert_eq!(request.file_client.client_id, "d");
    let reply: GetMediaResponse = decode(&[
        34, 27, 10, 25, 10, 1, 111, 18, 1, 101, 26, 3, 109, 112, 52, 32, 129, 128, 128, 128, 16,
        42, 6, 8, 128, 242, 214, 202, 6,
    ]);
    let file = &reply.file_inventory.files[0];
    assert_eq!(file.option_id, "o");
    assert_eq!(file.canonical_episode_id.as_deref(), Some("e"));
    assert_eq!(file.container, "mp4");
    assert_eq!(file.size_bytes, (1 << 32) + 1);
    assert_eq!(file.modified_at.seconds, 1_767_225_600);
}
