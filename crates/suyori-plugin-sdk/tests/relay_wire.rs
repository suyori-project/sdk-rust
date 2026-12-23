//! End-to-end ConnectRPC wire tests for `suyori.relay.v1.RelayControlService`,
//! including unary grant resolution/renewal and server-streaming revocations.

use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use futures_core::Stream;
use http::Uri;
use suyori_contracts::buffa::{EnumValue, MessageField};
use suyori_contracts::connectrpc::client::ClientConfig;
use suyori_contracts::connectrpc::{
    CodecFormat, ConnectError, Encodable, ErrorCode, Protocol, RequestContext, Response, Router,
    ServiceRequest, ServiceResult, ServiceStream,
};
use suyori_contracts::suyori::relay::v1::{
    RelayControlService, RelayControlServiceClient, RelayControlServiceExt, RelayDestinationPolicy,
    RelayGrant, RelayGrantKind, RelayGrantLimits, RenewRelayGrantRequest, RenewRelayGrantResponse,
    ResolveRelayGrantRequest, ResolveRelayGrantResponse, RevocationEvent, RevocationEventKind,
    WatchRevocationsRequest, WatchRevocationsResponse,
};
use suyori_plugin_sdk::{bind_axum, build_http_client};
use tokio::sync::oneshot;

struct VecStream<T>(std::vec::IntoIter<Result<T, ConnectError>>);

impl<T: Unpin> Stream for VecStream<T> {
    type Item = Result<T, ConnectError>;

    fn poll_next(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        Poll::Ready(self.0.next())
    }
}

struct StubRelayControl {
    events: Vec<RevocationEvent>,
}

impl RelayControlService for StubRelayControl {
    async fn resolve_relay_grant<'a>(
        &'a self,
        _ctx: RequestContext,
        request: ServiceRequest<'_, ResolveRelayGrantRequest>,
    ) -> ServiceResult<impl Encodable<ResolveRelayGrantResponse> + Send + use<'a>> {
        if request.ticket == "missing" {
            return Err(ConnectError::not_found("ticket not found"));
        }
        Ok(Response::new(ResolveRelayGrantResponse {
            grant: MessageField::some(RelayGrant {
                grant_id: "g-1".into(),
                session_id: "s-1".into(),
                kind: EnumValue::from(RelayGrantKind::RELAY_GRANT_KIND_STREAM),
                revision: 1,
                upstream_url: "https://origin.example.test/stream.mkv".into(),
                supports_byte_range: true,
                renewable: true,
                limits: MessageField::some(RelayGrantLimits {
                    max_concurrent_streams: 2,
                    ..Default::default()
                }),
                destination_policy: MessageField::some(RelayDestinationPolicy {
                    require_tls: true,
                    max_redirects: 2,
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        }))
    }

    async fn renew_relay_grant<'a>(
        &'a self,
        _ctx: RequestContext,
        request: ServiceRequest<'_, RenewRelayGrantRequest>,
    ) -> ServiceResult<impl Encodable<RenewRelayGrantResponse> + Send + use<'a>> {
        Ok(Response::new(RenewRelayGrantResponse {
            grant: MessageField::some(RelayGrant {
                grant_id: request.grant_id.to_owned(),
                session_id: "s-1".into(),
                kind: EnumValue::from(RelayGrantKind::RELAY_GRANT_KIND_STREAM),
                revision: request.current_revision + 1,
                upstream_url: "https://origin.example.test/stream-v2.mkv".into(),
                supports_byte_range: true,
                renewable: true,
                ..Default::default()
            }),
            ..Default::default()
        }))
    }

    async fn watch_revocations(
        &self,
        _ctx: RequestContext,
        request: ServiceRequest<'_, WatchRevocationsRequest>,
    ) -> ServiceResult<ServiceStream<impl Encodable<WatchRevocationsResponse> + Send + use<>>> {
        let after = request.after_sequence;
        let items = self
            .events
            .iter()
            .filter(|ev| ev.sequence > after)
            .cloned()
            .map(|event| {
                Ok(WatchRevocationsResponse {
                    event: MessageField::some(event),
                    ..Default::default()
                })
            })
            .collect::<Vec<_>>();
        Response::stream_ok(VecStream(items.into_iter()))
    }
}

async fn exercise_relay_control(codec: CodecFormat) {
    let svc = Arc::new(StubRelayControl {
        events: vec![
            RevocationEvent {
                sequence: 1,
                kind: RevocationEventKind::REVOCATION_EVENT_KIND_SESSION_REVOKED.into(),
                session_id: "s-old".into(),
                reason: "session_stopped".into(),
                ..Default::default()
            },
            RevocationEvent {
                sequence: 2,
                kind: RevocationEventKind::REVOCATION_EVENT_KIND_GRANT_REVOKED.into(),
                grant_id: "g-1".into(),
                reason: "failover".into(),
                ..Default::default()
            },
            RevocationEvent {
                sequence: 3,
                kind: RevocationEventKind::REVOCATION_EVENT_KIND_HEARTBEAT.into(),
                ..Default::default()
            },
        ],
    });
    let router = svc.register(Router::new()).into_axum_service();
    let bound = bind_axum(
        "127.0.0.1:0".parse().unwrap(),
        axum::Router::new().fallback_service(router),
    )
    .await
    .unwrap();
    let base: Uri = format!("http://{}", bound.local_addr()).parse().unwrap();
    let (tx, rx) = oneshot::channel::<()>();
    let server = tokio::spawn(async move {
        bound
            .serve_until(async move {
                let _ = rx.await;
            })
            .await
    });

    let http = build_http_client(&base).unwrap();
    let config = ClientConfig::new(base)
        .with_protocol(Protocol::Connect)
        .with_codec_format(codec);
    let client = RelayControlServiceClient::new(http, config);

    let resolved = client
        .resolve_relay_grant(ResolveRelayGrantRequest {
            ticket: "ok".into(),
            expected_kind: RelayGrantKind::RELAY_GRANT_KIND_STREAM.into(),
            relay_instance_id: "relay-test".into(),
            ..Default::default()
        })
        .await
        .unwrap()
        .into_view()
        .to_owned_message();
    assert_eq!(resolved.grant.grant_id, "g-1");
    assert_eq!(resolved.grant.revision, 1);

    let err = client
        .resolve_relay_grant(ResolveRelayGrantRequest {
            ticket: "missing".into(),
            ..Default::default()
        })
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::NotFound);

    let renewed = client
        .renew_relay_grant(RenewRelayGrantRequest {
            ticket: "ok".into(),
            grant_id: "g-1".into(),
            current_revision: 1,
            ..Default::default()
        })
        .await
        .unwrap()
        .into_view()
        .to_owned_message();
    assert_eq!(renewed.grant.revision, 2);

    let mut stream = client
        .watch_revocations(WatchRevocationsRequest {
            relay_instance_id: "relay-test".into(),
            after_sequence: 1,
            ..Default::default()
        })
        .await
        .unwrap();

    let mut received = Vec::new();
    while let Some(msg) = stream.message::<WatchRevocationsResponse>().await.unwrap() {
        received.push(msg.to_owned_message().event.into_option().unwrap());
    }
    assert_eq!(received.len(), 2);
    assert_eq!(received[0].sequence, 2);
    assert_eq!(
        received[0].kind,
        RevocationEventKind::REVOCATION_EVENT_KIND_GRANT_REVOKED
    );
    assert_eq!(received[0].grant_id, "g-1");
    assert_eq!(received[1].sequence, 3);
    assert_eq!(
        received[1].kind,
        RevocationEventKind::REVOCATION_EVENT_KIND_HEARTBEAT
    );

    let _ = tx.send(());
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn relay_control_service_proto_unary_and_server_stream() {
    exercise_relay_control(CodecFormat::Proto).await;
}

#[tokio::test]
async fn relay_control_service_json_unary_and_server_stream() {
    exercise_relay_control(CodecFormat::Json).await;
}
