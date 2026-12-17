//! Integration tests exercising `suyori-plugin-sdk` end-to-end over in-memory ConnectRPC and live TCP.

use std::net::SocketAddr;

use suyori_plugin_sdk::conformance::{assert_plugin_conformance, assert_plugin_conformance_tcp};
use suyori_plugin_sdk::suyori_contracts::suyori::common::v1::MediaDomain;
use suyori_plugin_sdk::suyori_contracts::suyori::plugin::v1::{PluginCategory, PluginManifest};
use suyori_plugin_sdk::{
    ConfigValidation, HealthReport, ManifestBuilder, PluginLifecycle, PluginServer,
    read_secret_file,
};
use tokio::sync::oneshot;

struct DummyPlugin {
    manifest: PluginManifest,
}

impl DummyPlugin {
    fn new() -> Self {
        let manifest = ManifestBuilder::new("metadata_dummy", "Dummy Metadata", "0.1.0", "MIT")
            .category(PluginCategory::PLUGIN_CATEGORY_METADATA)
            .domain(MediaDomain::MEDIA_DOMAIN_ANIME)
            .egress_host("api.example.invalid")
            .supports_batching(true)
            .build()
            .expect("valid manifest");
        Self { manifest }
    }
}

impl PluginLifecycle for DummyPlugin {
    fn manifest(&self) -> &PluginManifest {
        &self.manifest
    }

    async fn health_check(&self) -> HealthReport {
        HealthReport::healthy("ready").with_detail("mode", "test")
    }

    async fn validate_config(
        &self,
        _config: Option<
            &suyori_plugin_sdk::suyori_contracts::buffa_types::google::protobuf::Struct,
        >,
    ) -> ConfigValidation {
        ConfigValidation::ok()
    }
}

#[tokio::test]
async fn in_memory_connectrpc_conformance_passes() {
    let router = PluginServer::with_lifecycle(DummyPlugin::new()).into_router();
    assert_plugin_conformance(router)
        .await
        .expect("in-memory conformance should pass");
}

#[tokio::test]
async fn loopback_tcp_connectrpc_conformance_passes() {
    let addr: SocketAddr = "127.0.0.1:0".parse().expect("valid addr");
    let bound = PluginServer::with_lifecycle(DummyPlugin::new())
        .bind(addr)
        .await
        .expect("bind loopback");
    let bound_addr = bound.local_addr();
    let (tx, rx) = oneshot::channel::<()>();

    let server_task = tokio::spawn(async move {
        bound
            .serve_until(async move {
                let _ = rx.await;
            })
            .await
    });

    assert_plugin_conformance_tcp(bound_addr)
        .await
        .expect("loopback TCP conformance should pass");

    let _ = tx.send(());
    server_task
        .await
        .expect("join server task")
        .expect("clean shutdown");
}

#[test]
fn manifest_builder_rejects_invalid_identifiers_and_semver() {
    assert!(
        ManifestBuilder::new("BadUpper", "Bad", "0.1.0", "MIT")
            .category(PluginCategory::PLUGIN_CATEGORY_METADATA)
            .build()
            .is_err()
    );
    assert!(
        ManifestBuilder::new("good_id", "Bad Version", "not-semver", "MIT")
            .category(PluginCategory::PLUGIN_CATEGORY_METADATA)
            .build()
            .is_err()
    );
    assert!(
        ManifestBuilder::new("good_id", "No Category", "0.1.0", "MIT")
            .build()
            .is_err()
    );
}

#[test]
fn secret_reader_trims_and_redacts_debug() {
    let dir = std::env::temp_dir().join(format!("suyori-sdk-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("mkdir");
    let path = dir.join("token");
    std::fs::write(&path, "super-secret-value\n").expect("write");

    let uri = format!("file://{}", path.display());
    let secret = read_secret_file(&uri).expect("read secret");
    assert_eq!(secret.expose(), "super-secret-value");
    assert_eq!(format!("{secret:?}"), "SecretString([REDACTED])");

    let _ = std::fs::remove_dir_all(&dir);
}
