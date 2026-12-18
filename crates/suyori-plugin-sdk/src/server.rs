//! Server builders wrapping `connectrpc::Router`, `connectrpc::Server`, and `connectrpc::axum`
//! with graceful shutdown and HTTP `/healthz` probes.

use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;

use axum::Json;
use axum::http::StatusCode;
use axum::routing::get;
use suyori_contracts::connectrpc::{ConnectRpcService, Router, Server};
use suyori_contracts::suyori::common::v1::HealthState;
use suyori_contracts::suyori::plugin::v1::PluginServiceExt;
use tokio::net::TcpListener;

use crate::{HealthReport, LifecycleService, PluginLifecycle, SdkError};

trait HealthProbe: Send + Sync {
    fn probe(&self) -> Pin<Box<dyn Future<Output = HealthReport> + Send + '_>>;
}

impl<H: PluginLifecycle> HealthProbe for LifecycleService<H> {
    fn probe(&self) -> Pin<Box<dyn Future<Output = HealthReport> + Send + '_>> {
        Box::pin(async move { self.inner().health_check().await })
    }
}

/// Builder for assembling a Suyori ConnectRPC plugin server.
pub struct PluginServer {
    router: Router,
    health_probe: Arc<dyn HealthProbe>,
}

impl PluginServer {
    /// Create a new plugin server pre-registered with the mandatory `PluginService`.
    pub fn with_lifecycle<H: PluginLifecycle>(handler: H) -> Self {
        let lifecycle = Arc::new(LifecycleService::new(handler));
        let health_probe: Arc<dyn HealthProbe> = lifecycle.clone();
        let router = lifecycle.register(Router::new());
        Self {
            router,
            health_probe,
        }
    }

    /// Register one or more category services onto the underlying ConnectRPC router.
    pub fn register(mut self, f: impl FnOnce(Router) -> Router) -> Self {
        self.router = f(self.router);
        self
    }

    /// Consume the builder and return the assembled `connectrpc::Router`.
    ///
    /// Useful for in-memory conformance testing.
    pub fn into_router(self) -> Router {
        self.router
    }

    /// Consume the builder and return the underlying Axum-compatible ConnectRPC service.
    pub fn into_connect_service(self) -> ConnectRpcService {
        self.router.into_axum_service()
    }

    /// Consume the builder and return an `axum::Router` serving both `GET /healthz`
    /// and all registered ConnectRPC / gRPC / gRPC-Web procedures.
    ///
    /// Mounts cleanly under path prefixes via `axum::Router::nest("/plugins/<id>", router)`.
    pub fn into_axum_router(self) -> axum::Router {
        self.with_http_routes(axum::Router::new())
    }

    /// Merge custom HTTP routes (such as byte-range media serving) with `GET /healthz`
    /// and all registered ConnectRPC procedures.
    pub fn with_http_routes(self, extra: axum::Router) -> axum::Router {
        let probe = self.health_probe;
        extra
            .route(
                "/healthz",
                get(move || {
                    let probe = Arc::clone(&probe);
                    async move { healthz_response(probe.probe().await) }
                }),
            )
            .fallback_service(self.router.into_axum_service())
    }

    /// Bind the standalone ConnectRPC server to a TCP socket address.
    pub async fn bind(self, addr: SocketAddr) -> Result<BoundPluginServer, SdkError> {
        let bound = Server::bind(addr)
            .await
            .map_err(|err| SdkError::Server(format!("failed to bind {addr}: {err}")))?;
        let local_addr = bound
            .local_addr()
            .map_err(|err| SdkError::Server(format!("failed to read local_addr: {err}")))?;
        Ok(BoundPluginServer {
            local_addr,
            router: self.router,
            bound,
        })
    }
}

fn healthz_response(report: HealthReport) -> (StatusCode, Json<serde_json::Value>) {
    let (status, label) = match report.state {
        HealthState::HEALTH_STATE_HEALTHY => (StatusCode::OK, "healthy"),
        HealthState::HEALTH_STATE_DEGRADED => (StatusCode::OK, "degraded"),
        HealthState::HEALTH_STATE_UNHEALTHY | HealthState::HEALTH_STATE_UNSPECIFIED => {
            (StatusCode::SERVICE_UNAVAILABLE, "unhealthy")
        }
    };
    (
        status,
        Json(serde_json::json!({
            "state": label,
            "message": report.message,
            "details": report.details,
        })),
    )
}

/// Bind an `axum::Router` (standalone plugin or multiplexed `plugin-runner`) on a TCP socket.
pub async fn bind_axum(
    addr: SocketAddr,
    router: axum::Router,
) -> Result<BoundAxumServer, SdkError> {
    let listener = TcpListener::bind(addr)
        .await
        .map_err(|err| SdkError::Server(format!("failed to bind {addr}: {err}")))?;
    let local_addr = listener
        .local_addr()
        .map_err(|err| SdkError::Server(format!("failed to read local_addr: {err}")))?;
    Ok(BoundAxumServer {
        local_addr,
        listener,
        router,
    })
}

/// A bound ConnectRPC plugin server ready to accept connections.
pub struct BoundPluginServer {
    local_addr: SocketAddr,
    router: Router,
    bound: suyori_contracts::connectrpc::server::BoundServer,
}

impl BoundPluginServer {
    /// Return the actual bound local socket address (useful with port `0` in tests).
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Serve Connect, gRPC, and gRPC-Web traffic until the shutdown future resolves.
    pub async fn serve_until<F>(self, shutdown: F) -> Result<(), SdkError>
    where
        F: Future<Output = ()> + Send + 'static,
    {
        tracing::info!(addr = %self.local_addr, "suyori plugin listening");
        self.bound
            .serve_with_graceful_shutdown(self.router, shutdown)
            .await
            .map_err(|err| SdkError::Server(err.to_string()))
    }

    /// Serve until Ctrl-C / SIGTERM is received.
    pub async fn serve_until_signal(self) -> Result<(), SdkError> {
        self.serve_until(shutdown_signal()).await
    }
}

/// A bound Axum + ConnectRPC server driven by `connectrpc::axum::serve`.
pub struct BoundAxumServer {
    local_addr: SocketAddr,
    listener: TcpListener,
    router: axum::Router,
}

impl BoundAxumServer {
    /// Return the actual bound local socket address (useful with port `0` in tests).
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Serve HTTP and ConnectRPC / gRPC / gRPC-Web traffic until `shutdown` resolves.
    pub async fn serve_until<F>(self, shutdown: F) -> Result<(), SdkError>
    where
        F: Future<Output = ()> + Send + 'static,
    {
        tracing::info!(addr = %self.local_addr, "suyori axum plugin server listening");
        suyori_contracts::connectrpc::axum::serve(self.listener, self.router)
            .with_graceful_shutdown(shutdown)
            .await
            .map_err(|err| SdkError::Server(err.to_string()))
    }

    /// Serve until Ctrl-C / SIGTERM is received.
    pub async fn serve_until_signal(self) -> Result<(), SdkError> {
        self.serve_until(shutdown_signal()).await
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}
