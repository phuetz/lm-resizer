const encoder = new TextEncoder();
const decoder = new TextDecoder();

export async function initLmResizerWasm(input) {
  const instance = input instanceof WebAssembly.Module
    ? await WebAssembly.instantiate(input, {})
    : (await WebAssembly.instantiate(input, {})).instance;

  const exports = instance.exports;
  for (const name of [
    "memory",
    "lm_resizer_alloc",
    "lm_resizer_free",
    "lm_resizer_compress_json",
    "lm_resizer_retrieve_json",
    "lm_resizer_string_free"
  ]) {
    if (!exports[name]) {
      throw new Error(`lm-resizer wasm export missing: ${name}`);
    }
  }

  function memoryBytes() {
    return new Uint8Array(exports.memory.buffer);
  }

  function writeBytes(bytes) {
    // Zero-length input needs no allocation: the Rust ABI treats a null pointer
    // with length 0 as an empty string. (lm_resizer_alloc(0) returns null by
    // design, so calling it here would spuriously look like an allocation
    // failure — this is the empty-`query` path.)
    if (bytes.length === 0) {
      return 0;
    }
    const ptr = exports.lm_resizer_alloc(bytes.length);
    if (!ptr) {
      throw new Error("lm_resizer_alloc returned null");
    }
    try {
      memoryBytes().set(bytes, ptr);
      return ptr;
    } catch (error) {
      exports.lm_resizer_free(ptr, bytes.length);
      throw error;
    }
  }

  function readCString(ptr) {
    const memory = memoryBytes();
    let end = ptr;
    while (end < memory.length && memory[end] !== 0) {
      end += 1;
    }
    return decoder.decode(memory.subarray(ptr, end));
  }

  function compressJson(content, query = "") {
    const contentBytes = encoder.encode(content);
    const queryBytes = encoder.encode(query);
    let contentPtr = 0;
    let queryPtr = 0;
    let outPtr = 0;
    try {
      contentPtr = writeBytes(contentBytes);
      queryPtr = writeBytes(queryBytes);
      outPtr = exports.lm_resizer_compress_json(
        contentPtr,
        contentBytes.length,
        queryPtr,
        queryBytes.length
      );
      if (!outPtr) {
        throw new Error("lm_resizer_compress_json returned null");
      }
      const json = readCString(outPtr);
      const report = JSON.parse(json);
      if (report && report.error) {
        throw new Error(report.error);
      }
      return report;
    } finally {
      if (outPtr) {
        exports.lm_resizer_string_free(outPtr);
      }
      exports.lm_resizer_free(contentPtr, contentBytes.length);
      exports.lm_resizer_free(queryPtr, queryBytes.length);
    }
  }

  function retrieve(hash) {
    const hashBytes = encoder.encode(hash);
    const hashPtr = writeBytes(hashBytes);
    let outPtr = 0;
    try {
      outPtr = exports.lm_resizer_retrieve_json(hashPtr, hashBytes.length);
      if (!outPtr) {
        throw new Error("lm_resizer_retrieve_json returned null");
      }
      const json = readCString(outPtr);
      const report = JSON.parse(json);
      if (report && report.error) {
        throw new Error(report.error);
      }
      return report;
    } finally {
      if (outPtr) {
        exports.lm_resizer_string_free(outPtr);
      }
      exports.lm_resizer_free(hashPtr, hashBytes.length);
    }
  }

  return { compressJson, retrieve };
}

/**
 * Load the `lm_resizer_wasm.wasm` shipped inside this npm package (Node.js).
 * Equivalent to reading the file next to index.js and calling initLmResizerWasm().
 */
export async function initLmResizerWasmFromPackage() {
  const { readFile } = await import("node:fs/promises");
  const bytes = await readFile(new URL("./lm_resizer_wasm.wasm", import.meta.url));
  return initLmResizerWasm(bytes);
}
