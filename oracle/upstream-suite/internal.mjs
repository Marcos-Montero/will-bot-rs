// SPDX-License-Identifier: GPL-3.0-only
// Score pre-elimination test initializer deltas independently of public observations.
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {readFileSync} from 'node:fs';
import {dirname, join, resolve} from 'node:path';
import {pathToFileURL} from 'node:url';
import {isDeepStrictEqual, parseArgs} from 'node:util';
import {inspect, replay} from '../reference.mjs';
import {solve_game} from '../reference/src/conventions/shared/endgame.js';
import {inspectHypo} from './diagnostics.mjs';

const {values} = parseArgs({options:{
  input:{type:'string'}, native:{type:'string'}, wasm:{type:'string'}, oracle:{type:'boolean'}, details:{type:'boolean'},
}});
assert.ok(values.input && (values.native || values.wasm || values.oracle), 'supply --input and at least one target');
const rows = readFileSync(values.input, 'utf8').trim().split('\n').map(l => JSON.parse(l));
const ops = {beliefs:'inspect', chopMoved:'inspect-conventions', hypo:'inspect-fixture-hypo', action:'decide', solve:'solve-endgame'};
const entries = rows.flatMap(row => Object.entries(row.expected).map(([field, expected]) => ({
  row, field, expected, request:{op:'upstream-fixture', command:ops[field], observation:row.observation, fixture:row.fixture},
})));
const unpack = (reply, key) => key === 'solve' || key === 'hypo' ? reply : reply[key] ?? reply;
function score(target, actual) {
  const compared = {}, matched = {}, failed = new Set();
  for (const [i,{row,field,expected}] of entries.entries()) {
    compared[field] = (compared[field] ?? 0) + 1;
    if (isDeepStrictEqual(actual[i], expected)) matched[field] = (matched[field] ?? 0) + 1;
    else {
      failed.add(row.id);
      if (field==='beliefs' && Array.isArray(actual[i]) && !values.details) {
        const k=expected.findIndex((v,k) => !isDeepStrictEqual(v,actual[i][k]));
        console.error(JSON.stringify({target,id:row.id,field,expected:expected[k],actual:actual[i][k]}));
      } else console.error(JSON.stringify({target,id:row.id,field,expected,actual:actual[i]}));
    }
  }
  console.error(JSON.stringify({target,states:rows.length,compared,matched,all:rows.length-failed.size}));
  if(failed.size) process.exitCode = 1;
}
if (values.native) {
  const run = spawnSync(resolve(values.native), [], {input:entries.map(e=>JSON.stringify(e.request)).join('\n')+'\n',
    encoding:'utf8', maxBuffer:128*1024*1024});
  if (run.error || run.status!==0) throw run.error ?? Error(run.stderr);
  const output = run.stdout.trim().split('\n').map(l=>JSON.parse(l));
  assert.equal(output.length,entries.length);
  score('original/native-internal',output.map((v,i)=>unpack(v,entries[i].field)));
}
if (values.wasm) {
  const path = resolve(values.wasm);
  const {default:init,decideJson} = await import(pathToFileURL(join(dirname(path),'will_bot_rs.js')));
  await init({module_or_path:readFileSync(path)});
  score('original/WASM-internal',entries.map(({request,field}) => {
    try {return unpack(JSON.parse(decideJson(JSON.stringify(request))),field);}
    catch(e) {return {error:e.message};}
  }));
}
if (values.oracle) {
  const output=[];
  for(const {row,field} of entries) {
    try {
      const game = replay(row.observation,row.fixture);
      switch(field) {
      case 'beliefs': output.push(inspect(game));break;
      case 'chopMoved': output.push(game.state.hands.flat().filter(o=>game.common.thoughts[o].status==='chop moved').sort((a,b)=>a-b));break;
      case 'hypo': output.push(inspectHypo(game));break;
      case 'action': output.push(await game.take_action());break;
      case 'solve': {
        const {action,winrate} = solve_game(game,game.state.ourPlayerIndex);
        output.push({solved:true,action,winrate:{numerator:winrate.numerator,denominator:winrate.denominator}});break;
      }}
    } catch (e) {output.push({error:e.message});}
  }
  score('original/JS-internal',output);
}
