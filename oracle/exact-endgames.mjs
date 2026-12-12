// SPDX-License-Identifier: GPL-3.0-only
// Check the original solve_game outcomes through each compiled endpoint.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';

const { values } = parseArgs({options: {
  native: {type: 'string'}, wasm: {type: 'string'}, upstream: {type: 'string'}, case: {type: 'string'},
}});
assert.ok(values.native || values.wasm || values.upstream, 'supply --native, --wasm or --upstream');
const fixtures = JSON.parse(await readFile(new URL('fixtures/exact-endgames.json', import.meta.url), 'utf8'));

async function upstreamResult(request, directory) {
  const load = path => import(pathToFileURL(join(resolve(directory), path)).href);
  const [{ setup, preClue }, { default: HGroup }, { solve_game }, { find_all_clues }] = await Promise.all([
    load('test/test-utils.js'), load('src/conventions/h-group.js'),
    load('src/conventions/shared/endgame.js'), load('src/conventions/h-group/take-action.js'),
  ]);
  const { observation: obs, preClues, monteCarlo } = request;
  const { stacks, discards, clueTokens } = obs.opening;
  const suits = 'rygbp';
  const hands = Array.from({length: obs.playerCount}, () => []);
  for (const {order, playerIndex, suitIndex, rank} of obs.events) {
    // Restore the own cards explicitly named in the upstream test setup.
    const hints = preClues.find(p => p.order === order)?.clues ?? [];
    const colour = hints.find(c => c.type === 0)?.value;
    const number = hints.find(c => c.type === 1)?.value;
    const card = rank > 0 ? suits[suitIndex] + rank :
      colour !== undefined && number !== undefined ? suits[colour] + number : 'xx';
    hands[playerIndex].unshift(card);
  }
  const discarded = discards.flatMap((pile, suit) => pile.flatMap((n, r) => Array(n).fill(suits[suit] + (r + 1))));
  const game = setup(HGroup, hands, {
    play_stacks: stacks, discarded, clue_tokens: clueTokens,
    level: {min: obs.level, max: obs.level},
    init: initial => { for (const {order, clues} of preClues) preClue(initial, order, clues); },
  });
  const {action, winrate} = solve_game(game, obs.seat, find_all_clues, () => [], monteCarlo);
  return {solved: true, action, winrate: {numerator: winrate.numerator, denominator: winrate.denominator}};
}

if (values.case !== undefined) {
  const {request} = fixtures[Number(values.case)];
  console.log(JSON.stringify(await upstreamResult(request, values.upstream)));
} else {
  const targets = [];
  if (values.upstream) {
    // The pinned implementation keeps transposition tables at module scope.
    targets.push(['upstream', (_, i) => JSON.parse(execFileSync(process.execPath, [
      ...process.execArgv, fileURLToPath(import.meta.url), '--upstream', values.upstream, '--case', String(i),
    ], {encoding: 'utf8', env: {...process.env, LOG_LEVEL: '4'}}))]);
  }
  if (values.native) {
    targets.push(['native', request => JSON.parse(execFileSync(resolve(values.native), [], {
      input: JSON.stringify(request) + '\n', encoding: 'utf8',
    }))]);
  }
  if (values.wasm) {
    const wasm = resolve(values.wasm);
    const {default: init, decideJson} = await import(pathToFileURL(join(dirname(wasm), 'will_bot_rs.js')));
    await init({module_or_path: await readFile(wasm)});
    targets.push(['WASM', request => JSON.parse(decideJson(JSON.stringify(request)))]);
  }
  for (const [name, run] of targets) {
    for (const [i, {id, request, expected}] of fixtures.entries())
      assert.deepEqual(run(request, i), expected, name + ' ' + id);
    console.log(name + ' reproduced all ' + fixtures.length + ' original endgame actions and fractions');
  }
}
