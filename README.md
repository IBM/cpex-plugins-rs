# cpex-plugins-rs

Rust CPEX plugins.

## Crates

- `cpex-payload-marker`: CPEX 0.2 CMF transform plugin. It handles `CmfHook`
  with `MessagePayload` and appends a marker text content part.
- `cpex-text-prefixer`: CPEX 0.2 CMF transform plugin. It prefixes text
  content parts with `[cpex]`.
- `cpex-tool-namespace`: CPEX 0.2 CMF transform plugin. It fills missing
  tool-call namespaces with `cpex` while preserving existing namespaces.
- `cpex-rate-limiter`: CPEX pre-tool rate limiter with shared in-memory or
  Redis counters for per-tenant, per-user, and per-tool quotas.

## Development

```sh
cargo fmt --all --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo build --locked --workspace
```
