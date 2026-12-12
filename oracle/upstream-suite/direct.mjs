// SPDX-License-Identifier: GPL-3.0-only
// Compare live upstream test observations, including calls to the original decision
// method, with replay of precisely the same redacted evidence in the compiled engine.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { dirname, join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { isDeepStrictEqual, parseArgs } from 'node:util';
import { inspect, reference, replay } from '../reference.mjs';

const { values } = parseArgs({options:{
  input:{type:'string'}, native:{type:'string'}, wasm:{type:'string'},
  oracle:{type:'boolean'}, filter:{type:'string', default:''},
}});
if (!values.input || !(values.native || values.wasm || values.oracle)) throw Error('Specify --input FILE and --native BINARY, --wasm FILE or --oracle');
const rows = readFileSync(values.input, 'utf8').trim().split('\n').map(l => JSON.parse(l))
  .filter(r => r.id.includes(values.filter));
assert.ok(rows.length, 'no matching upstream test observations');
const requests = rows.flatMap(r => ['inspect','inspect-conventions',...(r.expected.action ? ['decide'] : [])]
  .map(op => ({op, observation:r.observation})));
const unpack = list => {
  assert.equal(list.length, requests.length);
  let i = 0;
  return rows.map(({expected}) => {
    const inspection = list[i++], conventions = list[i++], decision = expected.action && list[i++];
    return { beliefs:inspection.beliefs, chopMoved:conventions.chopMoved, action:decision?.action,
      error:inspection.error ?? conventions.error ?? decision?.error };
  });
};
const expected = rows.map(r => r.expected);
function check(name, actual) {
  const compared = {}, matched = {};
  let all = 0;
  for (const [i, row] of rows.entries()) {
    const diff = [];
    for (const field of Object.keys(expected[i])) {
      compared[field] = (compared[field] ?? 0) + 1;
      if (isDeepStrictEqual(expected[i][field], actual[i][field])) matched[field] = (matched[field] ?? 0) + 1;
      else diff.push(field);
    }
    if (!diff.length && !actual[i].error) all++;
    else {
      console.error(JSON.stringify({ pair:name, id:row.id, different:diff, error:actual[i].error }));
      process.exitCode = 1;
    }
  }
  console.error(JSON.stringify({ pair:name, observations:rows.length, compared, matched, all }));
}
if (values.native) {
  const run = spawnSync(resolve(values.native), [], {input:requests.map(q => JSON.stringify(q)).join('\n') + '\n',
    encoding:'utf8', maxBuffer:256*1024*1024});
  if (run.error || run.status !== 0) throw run.error ?? Error(run.stderr);
  check('original/native', unpack(run.stdout.trim().split('\n').map(l => JSON.parse(l))));
}
if (values.wasm) {
  const file = resolve(values.wasm);
  const { loadEngine } = await import(pathToFileURL(join(dirname(file), 'loader.mjs')));
  const wasm = await loadEngine(readFileSync(file));
  check('original/WASM', unpack(requests.map(q => {
    try { return wasm.decide(q); } catch (error) { return {error:error.message}; }
  })));
}
if (values.oracle) {
  const outputs = [];
  for (const {observation, expected} of rows) {
    try {
      if (expected.action) { outputs.push(await reference(observation)); continue; }
      const game = replay(observation);
      outputs.push({beliefs:inspect(game), chopMoved:game.state.hands.flat().filter(o =>
        game.common.thoughts[o].status === 'chop moved').sort((a,b) => a-b)});
    } catch (error) { outputs.push({error:error.message}); }
  }
  check('original/JS replay', outputs);
}
