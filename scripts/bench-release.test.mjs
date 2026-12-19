import test from 'node:test';
import assert from 'node:assert/strict';
import { summarize, parseSample } from './bench-release.mjs';

test('nearest-rank p95 and ordinary median without mutation', () => {
  const data = [8, 2, 6, 4];
  assert.deepEqual(summarize(data), { median: 5, p95: 8 });
  assert.deepEqual(data, [8, 2, 6, 4]);
  assert.throws(() => summarize([]));
});

test('rejects wrong workloads and malformed timing data', () => {
  const s = { ticks: 600, generation_ns: 1, simulation_ns: 2, meshing_ns: 3, triangles: 16360, save_bytes: 55324 };
  assert.deepEqual(parseSample(JSON.stringify(s)), s);
  for (const bad of [{ticks: 599}, {triangles: 0}, {save_bytes: 1}, {generation_ns: -1}, {simulation_ns: '2'}]) {
    assert.throws(() => parseSample(JSON.stringify({ ...s, ...bad })));
  }
});
