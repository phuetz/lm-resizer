# lm-resizer-wasm

Minimal WebAssembly ABI for the
[LM Resizer](https://github.com/phuetz/lm-resizer) compression pipeline.
Requires Rust 1.89; the JavaScript host package and build instructions live in
[`packages/wasm`](https://github.com/phuetz/lm-resizer/tree/main/packages/wasm).

The module does not perform model downloads. Its in-memory recovery store has a
bounded capacity and no TTL; it is separate from native persistent storage.
See the repository's ABI documentation for allocation and retrieval contracts.
Licensed under Apache-2.0.
