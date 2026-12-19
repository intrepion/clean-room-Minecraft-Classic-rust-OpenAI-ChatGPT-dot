import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { readFile } from 'node:fs/promises';
const wasm = process.argv[2] ?? 'target/wasm32-unknown-unknown/release/island_browser.wasm';
const wasmBytes = await readFile(wasm);
assert.ok(wasmBytes.length <= 40 * 1024, `WASM exceeds the initial 40 KiB budget: ${wasmBytes.length}`);
const { instance: { exports: e } } = await WebAssembly.instantiate(wasmBytes);
e.game_reset(87);
for (let i = 0; i < 600; i++) {
  e.game_tick(i % 3 - 1, i % 5 - 2, Number(i % 23 === 0));
  if (i % 9 === 0) e.game_look(i % 40 - 20, 1);
  if (i % 13 === 0) e.game_edit(0, 0);
}
function save() {
  const ptr = e.save_ptr();
  return Buffer.from(new Uint8Array(e.memory.buffer, ptr, e.save_len()));
}
const expected = execFileSync('cargo', ['run','--locked','--quiet','--release','-p','island-core','--example','replay','--','--bytes']);
const actual = save();
assert.deepEqual(actual, expected);
assert.equal(createHash('sha256').update(actual).digest('hex'), '1e2e8a88f00f297f9877395e73e07ea7f4180c97569364a6dd15d533c75df101');
assert.equal(e.mesh_len() / 18, 16_360);
assert.equal(actual.length, e.load_cap());
e.game_reset(9);
const ptr = e.load_ptr();
new Uint8Array(e.memory.buffer, ptr, e.load_cap()).set(actual);
assert.equal(e.load_save(actual.length - 1), 0);
assert.equal(e.load_save(actual.length), 1);
assert.deepEqual(save(), expected);
console.log(`Native and WebAssembly identical after 600 ticks (${actual.length} save bytes); invalid and valid restore checked.`);
