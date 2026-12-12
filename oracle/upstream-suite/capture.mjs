// SPDX-License-Identifier: GPL-3.0-only
// Hooks installed in a temporary archive of the pinned upstream test utilities.
import { createHash } from 'node:crypto';
import { appendFileSync } from 'node:fs';

import { variants } from '../reference/finesse-variants.js';
const exact = process.env.WILL_SUITE_FULL === '1';
const captureDirect = process.env.WILL_SUITE_DIRECT === '1';
const presets = process.env.WILL_SUITE_PRESETS === '1';
const variantKeys = new Map(Object.entries(variants).map(([key, rules]) => [rules.id, key]));
const games = new WeakMap();
const write = record => appendFileSync(process.env.WILL_SUITE_CAPTURE, JSON.stringify(record) + '\n');

function fingerprint(game) {
  // Include public state, private and shared beliefs; upstream lazy decode caches
  // are intentionally ignored. A mutation by a test invalidates later snapshots.
  const snapshot = JSON.stringify(game, (name, value) => {
    if (name === '_array') return undefined;
    if (value instanceof Map || value instanceof Set) return Array.from(value);
    return value;
  });
  return createHash('sha256').update(snapshot).digest('hex');
}

function locate() {
  const match = new Error().stack.match(/\/test\/(h-group|playful-sieve|ref-sieve|conventionless)\/([^()\s]+?\.js):(\d+):\d+/);
  if (!match) throw Error('Could not identify upstream setup site');
  return (exact ? match[1] + '/' : '') + match[2] + ':' + match[3];
}

export function start(game, hands, options) {
  const origin = locate(), n = hands.length, size = hands[0].length;
  const variant = game.state.variant.id;
  const unsupported = Object.keys(options).filter(k => ![
    'level', 'variant', 'ourPlayerIndex', 'starting', 'play_stacks', 'clue_tokens', 'strikes', 'discarded', 'init'
  ].includes(k));
  let excluded;
  if (unsupported.length) excluded = 'unsupported setup option';
  else if (options.init) excluded = 'custom initializer';
  else if (!presets && options.play_stacks?.some(Boolean)) excluded = 'preset stacks';
  else if (!presets && options.discarded?.length) excluded = 'preset discards';
  else if (!presets && (options.strikes || (options.clue_tokens ?? 8) !== 8)) excluded = 'preset strikes or clues';
  else if (exact ? !variantKeys.has(variant) : ![0,16].includes(variant)) excluded = 'different variant';
  else if (exact && !['HGroup', 'PlayfulSieve', 'RefSieve'].includes(game.convention_name)) excluded = 'non-decision test class';
  else if (exact ? !(n >= 2 && n <= 6 && hands.every(h => h.length === size) &&
      Math.abs([0,0,5,5,4,4,3][n] - size) <= 1) : !(n >= 2 && n <= 5 && hands.every(h => h.length === size) &&
      (n === 2 ? size === 5 : n === 3 ? [4,5].includes(size) : size === 4))) excluded = 'different hand size';
  write({ origin, setup: true, excluded });
  if (excluded) return;
  const events = game.state.deck.map(({ order, suitIndex, rank }, i) => ({
    type: 'draw', order, playerIndex: Math.floor(i / size), suitIndex, rank,
  }));
  const opening = presets && (options.play_stacks?.some(Boolean) || options.discarded?.length ||
      options.strikes || (options.clue_tokens ?? 8) !== 8) ? {
    stacks: [...game.state.play_stacks], discards: game.state.discard_stacks.map(row => [...row]),
    clueTokens: game.state.clue_tokens, strikes: game.state.strikes,
  } : undefined;
  games.set(game, { origin, opening, variant: exact ? variantKeys.get(variant) : variant === 0 ? 'base' : 'rainbow', level: game.level ?? 1,
    convention: game.convention_name,
    playerCount: n, handSize: size, initialSeat: options.starting ?? 0, events, turn: 0 });
  finish(game);
}

export function before(game) {
  const row = games.get(game);
  if (row && row.fingerprint !== fingerprint(game)) {
    write({ origin: row.origin, turn: row.turn + 1, excluded: 'state mutated outside setup/takeTurn' });
    games.delete(game);
  }
}

export function act(game, event) {
  const row = games.get(game);
  if (row) row.events.push(structuredClone(event));
  Object.assign(game, game.handle_action(event));
}

export function finish(game) {
  const row = games.get(game);
  if (!row) return;
  row.direct = undefined;
  row.fingerprint = fingerprint(game);
  const turn = row.turn++;
  if (game.state.strikes >= 3 || game.state.endgameTurns === 0) {
    write({ origin: row.origin, turn, excluded: 'game over' });
    return;
  }
  const actor = game.state.currentPlayerIndex;
  for (let seat = 0; seat < row.playerCount; seat++) {
    const observation = emit(row, turn, actor, seat);
    if (!captureDirect || !observation || seat !== game.state.ourPlayerIndex) continue;
    // Some upstream puzzles supply the observer's own faces. Their in-memory
    // deductions may already have used information absent from our protocol.
    if (row.events.some(e => e.type === 'draw' && e.playerIndex === seat && e.suitIndex >= 0)) continue;
    const orders = game.state.hands.flat().sort((a,b) => a-b);
    const beliefs = orders.map(order => ({ order, possible: game.me.thoughts[order].possible.value,
      inferred: game.me.thoughts[order].inferred.value }));
    const chopMoved = orders.filter(o => game.common.thoughts[o].status === 'chop moved');
    write({ direct:true, origin:row.origin, turn, actor, observation, expected:{beliefs, chopMoved} });
    row.direct = { observation, turn, actor, fingerprint:row.fingerprint };
  }
}

// Wrap actual take_action calls by the upstream tests, at their own deadline.
export async function take(game, next) {
  const row = games.get(game), direct = row?.direct;
  const eligible = direct && direct.actor === game.state.ourPlayerIndex && direct.fingerprint === fingerprint(game);
  const action = await next();
  if (eligible) write({ direct:true, origin:row.origin, turn:direct.turn, actor:direct.actor,
    observation:direct.observation, expected:{action} });
  return action;
}

function emit(row, turn, actor, seat) {
  const { origin, variant, level, playerCount, handSize, initialSeat, events } = row;
  const decision = seat === actor;
  if (events.some(e => e.type === 'draw' && e.playerIndex !== seat && e.suitIndex < 0)) {
    if (decision) write({ origin, turn, excluded: 'unidentified visible draw' });
    return;
  }
  const visible = events.map(e => {
    if (e.type === 'draw' && e.playerIndex === seat) return { ...e, suitIndex: -1, rank: -1 };
    if (!exact && variant === 'rainbow' && e.suitIndex === 4) return { ...e, suitIndex: 5 };
    return e;
  });
  const adaptations = [];
  if (!exact && variant === 'rainbow') adaptations.push('upstream-five-suit-rainbow-to-six');
  const player = s => exact ? s : (s + playerCount - initialSeat) % playerCount;
  if (!exact && initialSeat !== 0) {
    // The Finesse referee always starts at seat zero and deals in seat blocks.
    // Keep a labelled derived case for scenarios that upstream starts elsewhere.
    adaptations.push('rotate-starting-seat');
    const dealSize = handSize * playerCount;
    const order = o => o < dealSize ? handSize * player(Math.floor(o / handSize)) + o % handSize : o;
    for (let i = 0; i < visible.length; i++) {
      const e = { ...visible[i] };
      for (const k of ['playerIndex','giver','target','currentPlayerIndex']) if (k in e) e[k] = player(e[k]);
      if ('order' in e) e.order = order(e.order);
      if (e.list) e.list = e.list.map(order);
      visible[i] = e;
    }
    const deal = visible.slice(0, dealSize).sort((a,b) => a.order - b.order);
    visible.splice(0, dealSize, ...deal);
  }
  const observation = { variant, ...(row.opening ? { opening:row.opening } : {}),
    ...(exact ? { convention:row.convention, startingSeat:initialSeat } : {}),
    playerCount, level, handSize, seat:player(seat), events:visible };
  write({ origin, turn, decision, actor:player(actor), adaptations, observation });
  return observation;
}
