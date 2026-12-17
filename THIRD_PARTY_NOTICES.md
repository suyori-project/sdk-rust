# Third-Party Notices

`suyori-project/sdk-rust` is dual-licensed under `MIT OR Apache-2.0`.

Key upstream dependencies (all permissively licensed; enforced via `deny.toml` and `cargo-deny` in CI):
- `connectrpc`, `connectrpc-build` (Apache-2.0) — ConnectRPC Rust runtime and codegen
- `buffa`, `buffa-types` (Apache-2.0) — Pure-Rust Protocol Buffers runtime
- `tokio`, `hyper`, `tower`, `http` (MIT) — Async HTTP/2 and Tower stack
- `serde`, `serde_json`, `semver`, `thiserror`, `tracing` (MIT OR Apache-2.0)
