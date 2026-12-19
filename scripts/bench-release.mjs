import { execFileSync } from 'node:child_process';
import { platform, arch, cpus, release } from 'node:os';
import { statSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const metrics = ['generation_ns', 'simulation_ns', 'meshing_ns', 'launch_and_workload_ns'];

export function summarize(values) {
  if (!values.length || values.some(v => !Number.isFinite(v) || v < 0)) throw new Error('Expected finite nonnegative samples');
  const sorted = values.toSorted((a, b) => a - b);
  const n = sorted.length;
  return { median: (sorted[Math.floor((n - 1) / 2)] + sorted[Math.floor(n / 2)]) / 2, p95: sorted[Math.ceil(n * 0.95) - 1] };
}

export function parseSample(text) {
  const s = JSON.parse(text);
  if (!s || s.ticks !== 600 || s.triangles !== 16360 || s.save_bytes !== 55324 ||
      metrics.slice(0, 3).some(k => !Number.isSafeInteger(s[k]) || s[k] < 0)) {
    throw new Error('Unexpected replay workload or timings');
  }
  return s;
}

function run(executable, iterations) {
  if (!Number.isInteger(iterations) || iterations < 10 || iterations > 100) throw new Error('Use 10–100 measured launches');
  executable = resolve(executable);
  const launch = () => {
    const start = process.hrtime.bigint();
    const sample = parseSample(execFileSync(executable, { encoding: 'utf8', timeout: 10_000, maxBuffer: 64 * 1024 }));
    return { ...sample, launch_and_workload_ns: Number(process.hrtime.bigint() - start) };
  };
  launch(); // One warm-up; these are fresh processes, not cold filesystem caches.
  const samples = Array.from({ length: iterations }, launch);
  const git = (...args) => execFileSync('git', args, { encoding: 'utf8' }).trim();
  return {
    host: { platform: platform(), release: release(), arch: arch(), cpu: cpus()[0]?.model },
    source: { commit: git('rev-parse', 'HEAD'), dirty: Boolean(git('status', '--porcelain')) },
    workload: { ticks: 600, triangles: 16360, save_bytes: 55324 },
    timing_scope: 'CPU only; launch includes initialization, workload, and process exit; not time to first frame',
    replay_executable_bytes: statSync(executable).size,
    summary_ns: Object.fromEntries(metrics.map(k => [k, summarize(samples.map(s => s[k]))])),
    samples,
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  if (!process.argv[2]) throw new Error('Pass a prebuilt uninstrumented release replay executable');
  console.log(JSON.stringify(run(process.argv[2], Number(process.argv[3] ?? 20)), null, 2));
}
