// SPDX-License-Identifier: GPL-3.0-only
// Differential checks of Will-Bot's convention-discard branches, including
// cases in which an earlier-priority action wins the overall decision.
import { readFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { registerHooks } from 'node:module';
import { dirname, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { isDeepStrictEqual, parseArgs } from 'node:util';
import { Table, seededDeck } from './table.mjs';

const { values } = parseArgs({ options: {
  native: { type: 'string' }, wasm: { type: 'string' }, input: { type: 'string' }, all: { type: 'boolean' },
} });
if (!values.native && !values.wasm) throw Error('Specify --native path/to/will-bot or --wasm path/to/file.wasm');
const js = new URL('./reference/src/conventions/h-group/take-action.js', import.meta.url);

// Compile a test-only export in memory. Each branch and its own-hand priorities
// come verbatim from the pinned JS reference, in their original module scope.
function signalExport(src) {
  function block(begin, end, from = 0) {
    const a = src.indexOf(begin, from), b = src.indexOf(end, a + begin.length);
    if (a < 0 || b < 0) throw Error('Reference branch moved: ' + begin);
    return src.slice(a, b);
  }
  const prep = block('const { common, state, me } = game;', 'const is_finessed =', src.indexOf('export async function take_action'));
  const branches = [
    ['sarcastic', '// Sarcastic discard to someone else', '// Unlock other player than next'],
    ['gentlemansDiscard', "// Attempt a Gentleman's Discard", '// Playing a connecting card or playing a 5'],
    ['baton', '// Attempt a Baton Discard', '// Discard known trash at high pace'],
    ['shout', '// Shout Discard on a valuable card', '// Give TCCM'],
    ['positional', '// Perform a positional discard/misplay', '// Discard known trash (no pace requirement)'],
  ];
  const body = branches.map(([name, begin, end]) =>
    'out.' + name + ' = (() => { const choose = (a,r) => ' + (name === 'sarcastic' ? '[a,r]' : 'a') +
    '; ' + block(begin,end) + ' return null; })();').join('\n');
  return '\nexport function inspectSignalBranches(game) {\n' + prep +
    'const discardable = discards[0] ?? trash_orders[0] ?? common.chop(state.ourHand);\n' +
    'const targets = state.hands.map((_,i)=>i).filter(i=>i!==state.ourPlayerIndex);\n' +
    'const out = { targetedGD: targets.map(i=>find_gd(game,i) ?? null), connectable: targets.map(i=>connectable_simple(game,state.ourPlayerIndex,i)) };\n' +
    body + '\nreturn out; }\n';
}
registerHooks({ load(url, ctx, next) {
  const result = next(url, ctx);
  if (url !== js.href) return result;
  const src = String(result.source);
  return { ...result, source: src + signalExport(src) };
} });
const { inspectSignalBranches } = await import(js);
const { replay } = await import('./reference.mjs');

function trajectory(seed, stops) {
  const n = seed % 2 ? 3 : 4;
  const variant = seed % 3 ? 'base' : 'rainbow';
  const table = new Table(variant, seed % 2 ? 8 : 10, n, n === 3 ? 5 : 4, seededDeck(variant,seed));
  const rows = [];
  for (;;) {
    const fields = stops.get(table.turn);
    if (fields) rows.push({ id: 'seed-' + seed + '-turn-' + table.turn, observation: table.observe(), fields });
    if (table.turn === Math.max(...stops.keys())) return rows;
    const turn = table.turn, seat = table.seat, next = (seat + 1) % n, mode = (seed + turn) % 5;
    const hand = table.hands[seat], targetHand = table.hands[next];
    const play = hand.find(o => table.deck[o].rank === table.stacks[table.deck[o].suitIndex] + 1);
    // The test referee uses the physical deal to select legal plays, and only
    // passes redacted event prefixes across the engine boundary.
    if (table.tokens === 8 || table.tokens > 0 && mode < 3) {
      const low = targetHand.filter(o => table.deck[o].rank <= table.stacks[table.deck[o].suitIndex] + 1);
      const pool = low.length && mode !== 0 ? low : targetHand;
      const face = table.deck[pool[(seed + turn) % pool.length]];
      const rank = mode === 1 || face.suitIndex === 5;
      table.move({ type: rank ? 3 : 2, target: next, value: rank ? face.rank : face.suitIndex });
    } else if (play !== undefined && mode !== 3) table.move({ type: 0, target: play });
    else table.move({ type: 1, target: hand[0] });
  }
}
function readRows(file) { return readFileSync(file, 'utf8').trim().split('\n').map(l => JSON.parse(l)); }
function fixtures() {
  const wanted = new Map([
    ['7d2608f578',['gentlemansDiscard','targetedGD']],
    ['273b4257e5',['sarcastic']],
  ]);
  const cases = readRows(new URL('./upstream-suite/gate.ndjson',import.meta.url))
    .filter(r => wanted.has(r.id.split('/').at(-1)))
    .map(r => ({ ...r, fields: wanted.get(r.id.split('/').at(-1)) }));
  if (cases.length !== wanted.size) throw Error('Missing selected upstream regression');
  const baton = new Table('base', 10, 3, 5, seededDeck('base',1400));
  baton.move({ type:3, target:2, value:1 });
  baton.move({ type:3, target:2, value:4 });
  return [...cases,
    {id:'seed-1400-baton', observation:baton.observe(), fields:['baton']},
    ...trajectory(520, new Map([[50,['positional']],[56,['positional']]])),
    ...trajectory(521, new Map([[46,['shout','positional']]])),
    ...trajectory(522, new Map([[32,['shout']]])),
  ];
}
const rows = values.input ? readRows(values.input) : fixtures();
const requests = rows.map(r => ({ op: 'inspect-signals', observation: r.observation }));
const replies = {};
if (values.native) {
  const run = spawnSync(resolve(values.native), [], {
    input: requests.map(r => JSON.stringify(r)).join('\n') + '\n', encoding: 'utf8', maxBuffer: 128 * 1024 * 1024,
  });
  if (run.error || run.status !== 0) throw run.error ?? Error(run.stderr);
  replies.native = run.stdout.trim().split('\n').map(l => JSON.parse(l));
}
if (values.wasm) {
  const path = resolve(values.wasm);
  const { loadEngine } = await import(pathToFileURL(resolve(dirname(path),'loader.mjs')));
  const wasm = await loadEngine(readFileSync(path));
  replies.wasm = [];
  for (const r of requests) replies.wasm.push(await wasm.decide(r));
}
for (const [target, output] of Object.entries(replies)) if (output.length !== rows.length) throw Error('Wrong response count in ' + target);
const totals = {};
for (const [i,row] of rows.entries()) {
  const expected = inspectSignalBranches(replay(row.observation));
  for (const field of values.all ? Object.keys(expected) : row.fields ?? Object.keys(expected)) {
    if (!values.input && !values.all && expected[field] === null) throw Error('Expected positive JS branch ' + row.id + ' ' + field);
    for (const [target, output] of Object.entries(replies)) {
      const actual = output[i], key = target + ':' + field;
      totals[key] ??= { matched: 0, tested: 0 }; totals[key].tested++;
      if (isDeepStrictEqual(expected[field], actual[field])) totals[key].matched++;
      else { process.exitCode = 1; console.error(JSON.stringify({ id:row.id,target,field,expected:expected[field],actual:actual[field],error:actual.error })); }
    }
  }
}
console.log(JSON.stringify({ positions:rows.length, totals }));
