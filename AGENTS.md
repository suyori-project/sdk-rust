# Repository Instructions (`sdk-rust`)

## Scope
Official Rust contract bindings (`suyori-contracts`) and plugin runtime / conformance toolkit (`suyori-plugin-sdk`) generated from `suyori-project/contracts`.

## Rules
- Preserve `MIT OR Apache-2.0` licensing across the workspace; `deny.toml` must block copyleft dependencies.
- Keep `suyori-contracts` buildable without requiring `protoc` or `buf` on consumer machines via the committed `descriptor.bin` and `contracts.lock`.
- Never place domain policies (sync conflict resolution, ranking, guardrails) in the SDK; keep helpers strictly transport/lifecycle/conformance focused.
- Never log or expose secret values in error types or `Debug` output.
- Remain strictly protocol-generic; never reference private repositories, unofficial scrapers, or commercial debrid providers.

## Validation & Workflow
- Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace --locked` before pushing.
- Work on topic branches, sign commits (`git commit -S`), and open pull requests against protected `main`.
