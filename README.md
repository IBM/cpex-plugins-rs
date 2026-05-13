# cpex-plugins-rs

Rust CPEX plugins.

## Crates

- `cpex-payload-marker`: SDK-compliant CMF transform plugin. It handles `CmfHook`
  with `MessagePayload` and appends a marker text content part.
- `cpex-text-prefixer`: SDK-compliant CMF transform plugin. It prefixes text
  content parts with `[cpex]`.
- `cpex-tool-namespace`: SDK-compliant CMF transform plugin. It fills missing
  tool-call namespaces with `cpex` while preserving existing namespaces.

## Development

```sh
cargo fmt --all --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo build --locked --workspace
```
