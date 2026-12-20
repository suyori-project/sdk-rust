//! Generated clients against an independent Connect unary peer over loopback.
//!
//! Each JSON message in the fixture has a binary counterpart from Buf 1.76:
//! buf convert . --type <package>.<method>{Request,Response}
//!   --from '-#format=json' --to '-#format=bin' | xxd -p
//! Run in the contracts checkout pinned by contracts.lock. No Rust encoders
//! are used to produce the reference responses or expected request bytes.

use axum::{Router, body::Bytes, routing::post};
use connectrpc::{CodecFormat, Protocol, client::ClientConfig};
use http::{HeaderMap, Uri, header::CONTENT_TYPE};
use serde_json::Value;
use suyori_contracts::suyori::{api::v1 as api, plugin::v1 as plugin};
use suyori_plugin_sdk::build_http_client;
use tokio::{net::TcpListener, sync::oneshot};

fn binary(hex: &str) -> Vec<u8> {
    assert!(hex.is_ascii());
    assert_eq!(hex.len() % 2, 0);
    (0..hex.len())
        .step_by(2)
        .map(|n| u8::from_str_radix(&hex[n..n + 2], 16).unwrap())
        .collect()
}

async fn peer(
    axum::extract::State(expected): axum::extract::State<&'static str>,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> ([(http::HeaderName, &'static str); 1], Vec<u8>) {
    let cases: Value = serde_json::from_str(include_str!("fixtures/playback.json")).unwrap();
    assert_eq!(headers["connect-protocol-version"], "1");
    assert_eq!(headers[CONTENT_TYPE], expected);
    let case = &cases[uri.path()];
    assert!(case.is_object(), "unexpected route {uri}");
    match headers[CONTENT_TYPE].to_str().unwrap() {
        "application/proto" => {
            assert_eq!(
                body.as_ref(),
                binary(case["requestHex"].as_str().unwrap()),
                "{uri}"
            );
            (
                [(CONTENT_TYPE, "application/proto")],
                binary(case["responseHex"].as_str().unwrap()),
            )
        }
        "application/json" => {
            assert_eq!(
                serde_json::from_slice::<Value>(&body).unwrap(),
                case["request"],
                "{uri}"
            );
            (
                [(CONTENT_TYPE, "application/json")],
                serde_json::to_vec(&case["response"]).unwrap(),
            )
        }
        other => panic!("unexpected content type {other}"),
    }
}

async fn exercise(codec: CodecFormat) {
    let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base: Uri = format!("http://{}", socket.local_addr().unwrap())
        .parse()
        .unwrap();
    let (shutdown, stopped) = oneshot::channel::<()>();
    let expected = match codec {
        CodecFormat::Proto => "application/proto",
        CodecFormat::Json => "application/json",
        _ => unreachable!(),
    };
    let server = tokio::spawn(async move {
        axum::serve(
            socket,
            Router::new().fallback(post(peer)).with_state(expected),
        )
        .with_graceful_shutdown(async {
            let _ = stopped.await;
        })
        .await
        .unwrap();
    });
    let config = ClientConfig::new(base.clone())
        .with_protocol(Protocol::Connect)
        .with_codec_format(codec);
    let http = build_http_client(&base).unwrap();
    let cases: Value = serde_json::from_str(include_str!("fixtures/playback.json")).unwrap();
    let cases = cases.as_object().unwrap();
    assert_eq!(cases.len(), 14);
    for (path, case) in cases {
        let method = path.rsplit('/').next().unwrap();
        macro_rules! check {
            ($pkg:ident, $client:ident, $rpc:ident) => {{
                let client = $pkg::$client::new(http.clone(), config.clone());
                let request = serde_json::from_value(case["request"].clone()).unwrap();
                let response = client
                    .$rpc(request)
                    .await
                    .unwrap()
                    .into_view()
                    .to_owned_message();
                assert_eq!(
                    serde_json::to_value(response).unwrap(),
                    case["response"],
                    "{path}"
                );
            }};
        }
        match method {
            "UpdateProfile" => check!(api, ProfileServiceClient, update_profile),
            "UpdatePlaybackPreferences" => {
                check!(api, ProfileServiceClient, update_playback_preferences)
            }
            "ListPlaybackOptions" => check!(api, PlaybackServiceClient, list_playback_options),
            "ResolvePlayback" => check!(api, PlaybackServiceClient, resolve_playback),
            "ReportPlaybackFailure" => check!(api, PlaybackServiceClient, report_playback_failure),
            "GetAiringSchedule" => check!(api, MediaServiceClient, get_airing_schedule),
            "SearchByIds" => check!(plugin, IndexerPluginServiceClient, search_by_ids),
            "GetSourceCapabilities" => {
                check!(plugin, SourcePluginServiceClient, get_source_capabilities)
            }
            "CheckAvailability" => check!(plugin, SourcePluginServiceClient, check_availability),
            "ResolveStream" => check!(plugin, SourcePluginServiceClient, resolve_stream),
            "SearchSubtitles" => check!(plugin, SubtitlesPluginServiceClient, search_subtitles),
            "GetTransformCapabilities" => check!(
                plugin,
                PlaybackTransformPluginServiceClient,
                get_transform_capabilities
            ),
            "ProbeMedia" => check!(plugin, PlaybackTransformPluginServiceClient, probe_media),
            "GenerateTrickplay" => check!(
                plugin,
                PlaybackTransformPluginServiceClient,
                generate_trickplay
            ),
            other => panic!("missing client invocation for {other}"),
        }
    }
    drop(http);
    shutdown.send(()).unwrap();
    server.await.unwrap();
}

#[tokio::test]
async fn connect_binary_matches_buf() {
    exercise(CodecFormat::Proto).await;
}

#[tokio::test]
async fn connect_json_preserves_field_presence_and_large_sizes() {
    exercise(CodecFormat::Json).await;
}
