// SPDX-License-Identifier: GPL-3.0-only
// Replay fresh seeded observations directly through the pinned upstream Node engine.
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { isDeepStrictEqual, parseArgs } from 'node:util';
import { resolveVariant } from '../reference/finesse-variants.js';

const {values} = parseArgs({options:{upstream:{type:'string'}, input:{type:'string', multiple:true}, native:{type:'string'}, wasm:{type:'string'}, exact:{type:'boolean'}}});
if (!values.upstream || !values.input?.length) throw Error('Use --upstream CHECKOUT --input PROFILE.ndjson [--input ...]');
if (values.exact && !values.native) throw Error('--exact needs both compiled targets');
if (!!values.native !== !!values.wasm) throw Error('Pass --native and --wasm together to compare review candidates');
let wasm;
if (values.wasm) {
  const wasmPath = resolve(values.wasm);
  const {loadEngine} = await import(pathToFileURL(join(dirname(wasmPath), 'loader.mjs')));
  wasm = await loadEngine(readFileSync(wasmPath));
}
const revision = '7fe96649b09476ed6f5b8f5bd53004ced3b3b396';
const dir = mkdtempSync(join(tmpdir(), 'will-raw-seed-'));
try {
  const archive = execFileSync('git', ['-C', resolve(values.upstream), 'archive', revision, 'package.json', 'src', ...(values.exact ? ['test'] : [])], {maxBuffer:8 * 1024 * 1024});
  execFileSync('tar', ['-x', '-C', dir], {input:archive});
  // The observations supply variant descriptors. Suppress the two import-time catalog requests.
  const variantFile = join(dir, 'src/variants.js');
  const variantSource = readFileSync(variantFile, 'utf8');
  const begin = variantSource.indexOf('const variants_promise =');
  const end = variantSource.indexOf('export async function getVariant', begin);
  if (begin < 0 || end < 0) throw Error('Unexpected upstream catalog declarations');
  writeFileSync(variantFile, variantSource.slice(0, begin) + 'const variants_promise = Promise.resolve([]), colours_promise = Promise.resolve([]);\n' + variantSource.slice(end));
  if (values.exact) {
    const script = fileURLToPath(new URL('../exact-endgames.mjs', import.meta.url));
    execFileSync(process.execPath, [script, '--upstream', dir, '--native', values.native, '--wasm', values.wasm], {stdio:'inherit'});
  }
  const from = path => import(pathToFileURL(join(dir, 'src', path)));
  const { State } = await from('basics/State.js');
  const { globalModify, clueToPerform } = await from('tools/util.js');
  const { find_all_clues } = await from('conventions/h-group/take-action.js');
  const { default:logger } = await from('tools/logger.js');
  const engines = {};
  for (const [name, file] of [['HGroup','h-group'],['RefSieve','ref-sieve'],['PlayfulSieve','playful-sieve']]) {
    engines[name] = (await from('conventions/' + file + '.js')).default;
  }
  logger.setLevel(logger.LEVELS.ERROR);
  logger.off();
  // Original workers write some solver failures to stdout. Keep the report machine-readable.
  console.log = (...args) => console.error(...args);
  for (const file of values.input) {
    const review = [];
    const summary = {rows:0, action:0, beliefs:0, chopMoved:0, expectedErrors:0};
    for (const line of readFileSync(file, 'utf8').trim().split('\n').filter(Boolean)) {
      const {id, observation:o, expected, endgameBudgetMs, error:expectedError} = JSON.parse(line);
      if (endgameBudgetMs !== 0) throw Error('This runner compares seeded profiles at an expired deadline');
      if (o.opening) throw Error('This runner requires an ordinary opening');
      const variant = resolveVariant(o.variant);
      const playerNames = Array.from({length:o.playerCount}, (_, index) => 'Seat ' + (index + 1));
      globalModify({variant, playerNames, cache:new Map()});
      const standard = [0,0,5,5,4,4,3][o.playerCount];
      const state = new State(playerNames, o.seat, variant, {oneLessCard:o.handSize < standard, oneExtraCard:o.handSize > standard});
      state.currentPlayerIndex = o.startingSeat ?? 0;
      const Engine = engines[o.convention ?? 'HGroup'];
      const level = o.level === 12 ? 11 : o.level;
      let game = new Engine(state, false, undefined, level);
      game.catchup = true;
      summary.rows++;
      let action, beliefs, chopMoved, error;
      try {
        for (const event of structuredClone(o.events)) game = game.handle_action(event);
        const orders = game.state.hands.flat().sort((a,b) => a-b);
        beliefs = orders.map(order => ({order, possible:game.me.thoughts[order].possible.value, inferred:game.me.thoughts[order].inferred.value}));
        chopMoved = orders.filter(order => game.common.thoughts[order].status === 'chop moved');
        action = await game.take_action();
        if (wasm && o.convention === 'HGroup') {
          // Finesse vendor/will-bot/review.js uses this list in display order.
          const {state, common, me} = game;
          const actions = [action];
          if (state.clue_tokens > 0) actions.push(...find_all_clues(game, o.seat).map(clueToPerform));
          actions.push(...me.thinksPlayables(state, o.seat).map(target => ({type:0, target})));
          const chop = common.chop(state.hands[o.seat]);
          if (chop !== undefined && state.clue_tokens < 8) actions.push({type:1, target:chop});
          const unique = actions.filter((a, i) => actions.findIndex(b => a.type === b.type && a.target === b.target && a.value === b.value) === i);
          review.push({id, actions:unique, request:{op:'candidates', observation:o, endgameBudgetMs:0}});
        }
      } catch (e) { error = e.message; }
      if (expectedError && error) {
        summary.expectedErrors++;
        process.stdout.write(JSON.stringify({id, originalError:error, adapterError:expectedError}) + '\n');
      } else {
        const result = {action, beliefs, chopMoved};
        const different = Object.keys(result).filter(field => {
          if (!expected || !isDeepStrictEqual(expected[field], result[field])) return true;
          summary[field]++;
          return false;
        });
        if (error || expectedError || different.length) {
          process.stdout.write(JSON.stringify({id, different, originalAction:action, expectedAction:expected?.action, error, expectedError}) + '\n');
          process.exitCode = 1;
        }
      }
    }
    if (review.length) {
      const output = execFileSync(resolve(values.native), [], {input:review.map(x => JSON.stringify(x.request)).join('\n') + '\n', encoding:'utf8'});
      const local = output.trim().split('\n').map(line => JSON.parse(line));
      const matches = {native:0, wasm:0, nativeWasm:0};
      for (const [i, {id, actions, request}] of review.entries()) {
        const native = local[i].actions;
        const portable = wasm.decide(request).actions;
        if (isDeepStrictEqual(actions, native)) matches.native++;
        if (isDeepStrictEqual(actions, portable)) matches.wasm++;
        if (isDeepStrictEqual(native, portable)) matches.nativeWasm++;
        if (!isDeepStrictEqual(actions, native) || !isDeepStrictEqual(actions, portable)) {
          process.stdout.write(JSON.stringify({id, originalCandidates:actions, nativeCandidates:native, wasmCandidates:portable}) + '\n');
          process.exitCode = 1;
        }
      }
      summary.orderedCandidates = {compared:review.length,...matches};
    }
    process.stdout.write(JSON.stringify({file,...summary}) + '\n');
  }
} finally { rmSync(dir, {recursive:true, force:true}); }
