# cpex-plugins-rs

Rust CPEX plugins.

## Crates

- `cpex-payload-marker`: SDK-compliant CMF transform plugin. It handles `CmfHook`
  with `MessagePayload` and appends a marker text content part.

## Development

```sh
cargo fmt --all --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo build --locked --workspace
```
