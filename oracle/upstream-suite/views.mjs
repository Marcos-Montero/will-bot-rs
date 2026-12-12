// SPDX-License-Identifier: GPL-3.0-only
// Inspect nonacting observers; deciding a move for them would be invalid.
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { isDeepStrictEqual, parseArgs } from 'node:util';
import { inspect, replay } from '../reference.mjs';

const { values } = parseArgs({ options: {
  input: { type: 'string' }, native: { type: 'string' }, wasm: { type: 'string' },
  filter: { type: 'string', default: '' }, equivalence: { type: 'boolean' },
} });
if (!values.input || !values.native) throw Error('Specify --input views.ndjson --native path/to/will-bot [--wasm path/to/file.wasm]');
if (values.equivalence && !values.wasm) throw Error('--equivalence requires both native and WASM');
const rows = readFileSync(values.input, 'utf8').trim().split('\n').map(l => JSON.parse(l)).filter(r => r.id.includes(values.filter));
if (!rows.length) throw Error('No matching cases');
const requests = rows.flatMap(({ observation }) => ['inspect','inspect-conventions'].map(op => ({ op, observation })));
const native = spawnSync(resolve(values.native), [], {
  input: requests.map(r => JSON.stringify(r)).join('\n') + '\n', encoding: 'utf8', maxBuffer: 128 * 1024 * 1024,
});
if (native.error || native.status !== 0) throw native.error ?? Error(native.stderr);

function results(outputs) {
  if (outputs.length !== requests.length) throw Error('Unexpected engine output count');
  return rows.map((row,i) => {
    const { beliefs, error: beliefError } = outputs[2*i];
    const { chopMoved, error: cmError } = outputs[2*i+1];
    if (!Array.isArray(beliefs) || !Array.isArray(chopMoved)) throw Error('Invalid response for ' + row.id + ': ' + (beliefError ?? cmError));
    return { beliefs, chopMoved };
  });
}
const nativeViews = results(native.stdout.trim().split('\n').map(l => JSON.parse(l)));
const referenceViews = rows.map(row => {
  const game = replay(row.observation);
  if (game.state.currentPlayerIndex === row.observation.seat || game.state.currentPlayerIndex !== row.actor) throw Error('Wrong observer for ' + row.id);
  return { beliefs: inspect(game), chopMoved: game.state.hands.flat().filter(o =>
    game.common.thoughts[o].status === 'chop moved').sort((x,y) => x - y) };
});
function compare(pair, want, got, required) {
  const matched = { beliefs: 0, chopMoved: 0, all: 0 };
  for (const [i,row] of rows.entries()) {
    const a = want[i], b = got[i];
    const same = isDeepStrictEqual(a.beliefs,b.beliefs), sameCM = isDeepStrictEqual(a.chopMoved,b.chopMoved);
    if (same) matched.beliefs++;
    if (sameCM) matched.chopMoved++;
    if (same && sameCM) { matched.all++; continue; }
    const first = a.beliefs.findIndex((v,i) => !isDeepStrictEqual(v,b.beliefs[i]));
    console.error(JSON.stringify({ pair, id: row.id, actor: row.actor, observer: row.observation.seat,
      beliefs: same ? undefined : { want: a.beliefs[first], got: b.beliefs[first] },
      chopMoved: sameCM ? undefined : { want: a.chopMoved, got: b.chopMoved } }));
    if (required) process.exitCode = 1;
  }
  console.error(JSON.stringify({ pair, observations: rows.length, matched }));
}
compare('JS/native nonacting view', referenceViews, nativeViews, !values.equivalence);
if (values.wasm) {
  const path = resolve(values.wasm);
  const { loadEngine } = await import(pathToFileURL(resolve(dirname(path), 'loader.mjs')));
  const wasm = await loadEngine(readFileSync(path));
  const raw = [];
  for (const req of requests) raw.push(await wasm.decide(req));
  const wasmViews = results(raw);
  compare('JS/WASM nonacting view', referenceViews, wasmViews, !values.equivalence);
  compare('native/WASM nonacting view', nativeViews, wasmViews, true);
}
