//! Wire checks for media conformance, resource cleanup and diagnostics.
#[path = "media/plugin.rs"]
mod plugin;

use plugin::MediaPlugin;
use suyori_contracts::buffa::MessageField;
use suyori_contracts::suyori::plugin::v1::*;
use suyori_plugin_sdk::conformance::{
    MediaFixtures, assert_plugin_conformance, assert_plugin_conformance_uri_with_media,
    assert_plugin_conformance_with_media,
};
use tokio::sync::oneshot;

const URL: &str = "https://media.example.test/in.mkv";

fn fixtures() -> MediaFixtures {
    let mut trickplay = GetTrickplayRequest {
        stream_url: URL.into(),
        ..Default::default()
    };
    trickplay
        .required_headers
        .insert("x-media-test".into(), "one".into());
    let mut source = MediaStreamDescriptor {
        stream_url: URL.into(),
        ..Default::default()
    };
    source
        .required_headers
        .insert("Authorization".into(), "sensitive upstream text".into());
    MediaFixtures {
        prewarm: Some(PrewarmCandidateRequest {
            candidate: MessageField::some(ReleaseCandidate {
                candidate_id: "cached".into(),
                ..Default::default()
            }),
            ..Default::default()
        }),
        trickplay: Some(trickplay),
        transform: Some(StartTransformSessionRequest {
            source_stream: MessageField::some(source),
            ..Default::default()
        }),
    }
}

async fn rejected(plugin: &MediaPlugin, fixtures: &MediaFixtures, reason: &str) {
    let err = assert_plugin_conformance_with_media(plugin.server().into_router(), fixtures)
        .await
        .unwrap_err();
    assert!(err.to_string().contains(reason), "{err}");
    assert!(!format!("{err:?}").contains("sensitive upstream text"));
}

#[tokio::test]
async fn cached_hint_headers_metadata_and_cleanup_cross_tcp() {
    let plugin = MediaPlugin::default();
    let bound = plugin
        .server()
        .bind("127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    let uri = format!("http://{}", bound.local_addr()).parse().unwrap();
    let (tx, rx) = oneshot::channel();
    let task = tokio::spawn(bound.serve_until(async move {
        let _ = rx.await;
    }));
    let result = assert_plugin_conformance_uri_with_media(&uri, &fixtures()).await;
    tx.send(()).unwrap();
    task.await.unwrap().unwrap();
    result.unwrap();
    assert_eq!(
        *plugin.calls.lock().unwrap(),
        ["prewarm", "release", "trickplay", "start", "stop"]
    );
}

#[tokio::test]
async fn no_implicit_transform_or_unadvertised_prewarm() {
    let plugin = MediaPlugin {
        supports_prewarm: false,
        reservation: None,
        ..Default::default()
    };
    assert_plugin_conformance(plugin.server().into_router())
        .await
        .unwrap();
    rejected(&plugin, &fixtures(), "supports_prewarm").await;
    assert!(plugin.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn advertised_prewarm_must_exist_and_never_acquire_uncached_media() {
    let plugin = MediaPlugin {
        reservation: None,
        ..Default::default()
    };
    rejected(&plugin, &MediaFixtures::default(), "PrewarmCandidate").await;
    let mut fixture = fixtures();
    fixture.prewarm.as_mut().unwrap().allow_uncached = true;
    rejected(&plugin, &fixture, "cached-only").await;
    assert_eq!(*plugin.calls.lock().unwrap(), ["prewarm"]);
}

#[tokio::test]
async fn stateless_accepted_or_rejected_hints_do_not_require_cleanup() {
    for accepted in [false, true] {
        let plugin = MediaPlugin {
            reservation: Some(PrewarmCandidateResponse {
                accepted,
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_plugin_conformance(plugin.server().into_router())
            .await
            .unwrap();
        assert_eq!(*plugin.calls.lock().unwrap(), ["prewarm"]);
        if !accepted {
            rejected(&plugin, &fixtures(), "rejected").await;
        }
    }
}

#[tokio::test]
async fn invalid_reservations_release_every_identifiable_slot() {
    for case in [
        "missing expiry",
        "missing id",
        "expired",
        "rejected",
        "blank id",
        "invalid nanos",
    ] {
        let mut plugin = MediaPlugin::default();
        let r = plugin.reservation.as_mut().unwrap();
        match case {
            "missing expiry" => r.expires_at = MessageField::none(),
            "missing id" => r.session_id = None,
            "expired" => r.expires_at = MessageField::some(Default::default()),
            "rejected" => r.accepted = false,
            "blank id" => r.session_id = Some("  ".into()),
            "invalid nanos" => r.expires_at.as_option_mut().unwrap().nanos = -1,
            _ => unreachable!(),
        }
        rejected(&plugin, &MediaFixtures::default(), "PrewarmCandidate").await;
        assert_eq!(
            plugin.calls.lock().unwrap().contains(&"release"),
            !matches!(case, "missing id" | "blank id")
        );
    }
}

#[tokio::test]
async fn malformed_trickplay_fixtures_are_rejected_before_dispatch() {
    for case in ["file", "relative", "userinfo", "header", "duplicates"] {
        let plugin = MediaPlugin::default();
        let mut fixture = fixtures();
        let input = fixture.trickplay.as_mut().unwrap();
        match case {
            "file" => input.stream_url = "file:///tmp/media".into(),
            "relative" => input.stream_url = "/stream".into(),
            "userinfo" => input.stream_url = "https://example:pass@media.example.test/a".into(),
            "header" => {
                input.required_headers.insert("bad".into(), "a\r\nb".into());
            }
            "duplicates" => {
                input
                    .required_headers
                    .insert("X-Media-Test".into(), "two".into());
            }
            _ => unreachable!(),
        }
        rejected(&plugin, &fixture, "GetTrickplay").await;
        assert!(!plugin.calls.lock().unwrap().contains(&"trickplay"));
    }
}

#[tokio::test]
async fn explicit_trickplay_requires_valid_sheet() {
    let mut plugin = MediaPlugin::default();
    plugin.sheet.as_mut().unwrap().rows = 0;
    rejected(&plugin, &fixtures(), "trickplay").await;
    plugin.sheet = None;
    rejected(&plugin, &fixtures(), "omitted").await;
}

#[tokio::test]
async fn inconsistent_output_stream_or_invalid_metadata_still_stops_session() {
    for (case, reason) in [
        ("id", "output_stream"),
        ("mode", "output_stream"),
        ("url", "output_stream"),
        ("headers", "output_stream"),
        ("credential", "credential"),
        ("duplicate", "subtitle"),
        ("font", "subtitle"),
        ("range", "chapter"),
        ("nan", "chapter"),
        ("sheet", "trickplay"),
    ] {
        let mut plugin = MediaPlugin::default();
        let session = &mut plugin.session;
        let output = session.output_stream.as_option_mut().unwrap();
        match case {
            "id" => output.session_id.clear(),
            "mode" => output.delivery_mode = Default::default(),
            "url" => output.stream_url.clear(),
            "headers" => {
                output.required_headers.insert("x".into(), "y".into());
            }
            "credential" => {
                session
                    .headers
                    .insert("authorization".into(), "sensitive upstream text".into());
                output.required_headers.clone_from(&session.headers);
            }
            "duplicate" => session
                .embedded_subtitles
                .push(session.embedded_subtitles[0].clone()),
            "font" => session.embedded_subtitles[0].font_urls[0].clear(),
            "range" => session.chapters[0].start_seconds = 6.,
            "nan" => session.chapters[0].end_seconds = f64::NAN,
            "sheet" => session
                .trickplay
                .as_option_mut()
                .unwrap()
                .sprite_urls
                .clear(),
            _ => unreachable!(),
        }
        rejected(&plugin, &fixtures(), reason).await;
        assert!(plugin.calls.lock().unwrap().ends_with(&["start", "stop"]));
    }
}

#[tokio::test]
async fn cleanup_errors_propagate_without_provider_text() {
    let mut plugin = MediaPlugin {
        cleanup_error: true,
        ..Default::default()
    };
    rejected(&plugin, &fixtures(), "ReleaseSourceSession").await;
    plugin.reservation = Some(PrewarmCandidateResponse {
        accepted: true,
        ..Default::default()
    });
    rejected(&plugin, &fixtures(), "StopTransformSession").await;
}

#[tokio::test]
async fn fixture_for_missing_category_cannot_pass_silently() {
    let mut plugin = MediaPlugin::default();
    plugin.manifest.categories.pop();
    rejected(&plugin, &fixtures(), "undeclared").await;
    assert!(plugin.calls.lock().unwrap().is_empty());
}
