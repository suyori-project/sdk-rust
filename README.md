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

## Testing media plugins

The standard conformance checks send an empty prewarm request only to sources that advertise `supports_prewarm`. They also probe `GetTrickplay` on enrichment plugins. A plugin can reject an empty input with `InvalidArgument`. The standard checks never start a transform.

For a full check, pass a `conformance::MediaFixtures` to `assert_plugin_conformance_with_media` for a router or `assert_plugin_conformance_uri_with_media` for an HTTP(S) endpoint. Supply fixtures only for categories the plugin declares.

- Use a known cached candidate for `prewarm`. The harness forbids uncached acquisition, requires acceptance, and releases any returned reservation.
- Provide a stream URL and test headers for `trickplay`. The response must contain a usable sprite sheet.
- Provide a supported source and policy for `transform`. The harness starts a session, checks the output descriptor and any extracted tracks, fonts, chapters and trickplay, then stops the session even if validation fails.

Use test credentials and a controlled endpoint. The harness validates wire metadata. Verify media delivery and decoding separately.

## Development & Validation

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked
cargo test --workspace --all-features --locked
cargo test -p suyori-contracts --no-default-features --locked
cargo test -p suyori-contracts --no-default-features --features tls --locked
cargo test -p suyori-contracts --no-default-features --features axum --locked
```

To refresh the pinned contract descriptor from a local checkout of `suyori-project/contracts`:

```bash
./scripts/sync-contracts.sh ../contracts
```

## Documentation & Contributing

- Plugin authoring guide: [`suyori-project/docs`](https://github.com/suyori-project/docs/blob/main/developers/plugins.md).
- Contribution guidelines: [CONTRIBUTING.md](https://github.com/suyori-project/.github/blob/main/CONTRIBUTING.md).
