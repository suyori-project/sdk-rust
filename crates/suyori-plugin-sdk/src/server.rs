//! Server builder wrapping `connectrpc::Router` and `connectrpc::Server` with graceful shutdown.

use std::future::Future;
use std::net::SocketAddr;
use std::sync::Arc;

use suyori_contracts::connectrpc::{Router, Server};
use suyori_contracts::suyori::plugin::v1::PluginServiceExt;

use crate::{LifecycleService, PluginLifecycle, SdkError};

/// Builder for assembling a Suyori ConnectRPC plugin server.
pub struct PluginServer {
    router: Router,
}

impl PluginServer {
    /// Create a new plugin server pre-registered with the mandatory `PluginService`.
    pub fn with_lifecycle<H: PluginLifecycle>(handler: H) -> Self {
        let router = Arc::new(LifecycleService::new(handler)).register(Router::new());
        Self { router }
    }

    /// Register one or more category services onto the underlying ConnectRPC router.
    pub fn register(mut self, f: impl FnOnce(Router) -> Router) -> Self {
        self.router = f(self.router);
        self
    }

    /// Consume the builder and return the assembled `connectrpc::Router`.
    ///
    /// Useful for in-memory conformance testing or mounting into a shared `plugin-runner`.
    pub fn into_router(self) -> Router {
        self.router
    }

    /// Bind the server to a TCP socket address.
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
