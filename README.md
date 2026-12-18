# Suyori Rust SDK

Official Rust bindings and plugin authoring toolkit for [Suyori](https://github.com/suyori-project), dual-licensed under `MIT OR Apache-2.0`.

## Crates

- `suyori-contracts` — Generated Protobuf and ConnectRPC v1 messages, service traits, and clients built from a precompiled `FileDescriptorSet` of [`suyori-project/contracts`](https://github.com/suyori-project/contracts) (no `protoc` or `buf` installation required).
- `suyori-plugin-sdk` — Runtime helpers (`ManifestBuilder`, `PluginLifecycle`, `PluginServer` with Axum + `/healthz` and custom HTTP route mounting, HTTP/TLS client helpers, redacted `read_secret_file`) and an in-memory / TCP / path-prefixed contract conformance test harness (`assert_plugin_conformance`, `assert_plugin_conformance_uri`).

## Quickstart

```rust
use suyori_plugin_sdk::suyori_contracts::suyori::common::v1::MediaDomain;
use suyori_plugin_sdk::suyori_contracts::suyori::plugin::v1::{PluginCategory, PluginManifest};
use suyori_plugin_sdk::{HealthReport, ManifestBuilder, PluginLifecycle, PluginServer};

struct MyPlugin {
    manifest: PluginManifest,
}

impl PluginLifecycle for MyPlugin {
    fn manifest(&self) -> &PluginManifest {
        &self.manifest
    }

    async fn health_check(&self) -> HealthReport {
        HealthReport::healthy("ok")
    }
}
```

## Development & Validation

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked
```

To refresh the pinned contract descriptor from a local checkout of `suyori-project/contracts`:

```bash
./scripts/sync-contracts.sh ../contracts
```

## Documentation & Contributing

- Plugin authoring guide: [`suyori-project/docs`](https://github.com/suyori-project/docs/blob/main/developers/plugins.md).
- Contribution guidelines: [CONTRIBUTING.md](https://github.com/suyori-project/.github/blob/main/CONTRIBUTING.md).
