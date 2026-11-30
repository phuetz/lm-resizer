# lm-resizer-core

Rust compression transforms, token accounting and recoverable context storage
used by [LM Resizer](https://github.com/phuetz/lm-resizer). Requires Rust 1.89.

Default builds use local deterministic transforms. `hf-tokenizer`, `magika` and
`redis` are optional features; review their dependencies and download behavior
before enabling them. Native builds use bundled SQLite; WASM uses memory storage.

See the repository's [README](https://github.com/phuetz/lm-resizer#readme) for the
CLI and the limitations of shortened views. Licensed under Apache-2.0.
