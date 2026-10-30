import { test } from 'node:test';
import assert from 'node:assert/strict';
import { initLmResizerWasm } from './index.js';
test('query allocation failure releases the already allocated content', async () => {
  const instantiate = WebAssembly.instantiate;
  const freed = []; let allocations = 0;
  WebAssembly.instantiate = async () => ({ instance: { exports: {
    memory: new WebAssembly.Memory({ initial: 1 }),
    lm_resizer_alloc: () => ++allocations === 1 ? 8 : 0,
    lm_resizer_free: (ptr, len) => { if (ptr) freed.push([ptr, len]); },
    lm_resizer_compress_json: () => { throw new Error('must not compress'); },
    lm_resizer_retrieve_json: () => 0, lm_resizer_string_free: () => {}
  } } });
  try {
    const api = await initLmResizerWasm(new Uint8Array());
    assert.throws(() => api.compressJson('content', 'query'), /alloc returned null/);
    assert.deepEqual(freed, [[8, 7]]);
  } finally { WebAssembly.instantiate = instantiate; }
});
