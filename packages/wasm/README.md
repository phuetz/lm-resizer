# @phuetz/lm-resizer

**Compress JSON tool output locally in a browser or Node.js (≥ 18).**

This WebAssembly build of the Rust core reduces repeated structure in large JSON
arrays. A query can give priority to selected fields.

The [native CLI](https://github.com/phuetz/lm-resizer#readme) also runs commands,
archives their output and provides an HTTP proxy, MCP server and hooks. Recognized
test runners retain their raw output on success and failure. See the
[release archive](https://github.com/phuetz/lm-resizer/releases) for available builds.

## Install

```bash
npm install @phuetz/lm-resizer
```

The package ships the compiled `lm_resizer_wasm.wasm` (about 2.6 MB); nothing to build.

## Usage (Node.js)

```js
import { initLmResizerWasmFromPackage } from "@phuetz/lm-resizer";

const lm = await initLmResizerWasmFromPackage();

const report = lm.compressJson(bigJsonString);          // generic pipeline
const focused = lm.compressJson(bigJsonString, "error"); // keep what relates to "error"

console.log(report.bytes_saved, report.steps_applied);
console.log(report.output); // the compressed text to hand to the model
```

If you want to load the module yourself (browser, custom bundling), pass the bytes or a compiled
`WebAssembly.Module`:

```js
import { initLmResizerWasm } from "@phuetz/lm-resizer";

const bytes = await fetch("/lm_resizer_wasm.wasm").then((r) => r.arrayBuffer());
const lm = await initLmResizerWasm(bytes);
```

## API

- `initLmResizerWasmFromPackage(): Promise<LmResizerWasm>` — Node.js only, loads the bundled wasm.
- `initLmResizerWasm(input: WebAssembly.Module | BufferSource): Promise<LmResizerWasm>`
- `lm.compressJson(content: string, query?: string): CompressionReport`
- `lm.retrieve(hash: string): RetrieveResult` — The memory is that of the instance, without expiration, up to 1000 entries. It is lost with the instance.

`CompressionReport` fields: `content_type`, `original_bytes`, `compressed_bytes`, `bytes_saved`,
`steps_applied` (e.g. `["json_offload"]`), `cache_keys`, `output`.

## What it does, and does not do

- Input must be JSON text. Large arrays of similar objects, deep nesting and repeated keys compress
  well (the package's own smoke test: 3 161 → 1 222 bytes). A small or already dense document may come
  back unchanged, with `bytes_saved: 0` and an empty `steps_applied`; that is the honest answer, not an
  error.
- Plain-text and log compression (npm/cargo/pytest output, stack traces, directory listings) is in the
  Rust CLI, not in this wasm build.
- Pure function, no I/O, no network. The wasm module allocates from its own linear memory.

## Building from source

```bash
git clone https://github.com/phuetz/lm-resizer && cd lm-resizer
rustup target add wasm32-unknown-unknown
./scripts/build-wasm.sh        # writes packages/wasm/lm_resizer_wasm.wasm
node packages/wasm/smoke.mjs   # real-execution smoke test
```

## License

Apache-2.0. Source: https://github.com/phuetz/lm-resizer
