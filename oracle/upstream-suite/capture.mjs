// SPDX-License-Identifier: GPL-3.0-only
// Hooks installed in a temporary archive of the pinned upstream test utilities.
import { createHash } from 'node:crypto';
import { appendFileSync } from 'node:fs';
import { isDeepStrictEqual } from 'node:util';

import { initializerDelta, inspectHypo, snapshot } from './diagnostics.mjs';
import { variants } from '../reference/finesse-variants.js';
const exact = process.env.WILL_SUITE_FULL === '1';
const captureDirect = process.env.WILL_SUITE_DIRECT === '1';
const presets = process.env.WILL_SUITE_PRESETS === '1';
const variantKeys = new Map(Object.entries(variants).map(([key, rules]) => [rules.id, key]));
const games = new WeakMap();
const initializers = new WeakMap();
const diagnosticMode = process.env.WILL_SUITE_DIAGNOSTICS === '1';
let constructingPerspective = false;
const write = record => appendFileSync(process.env.WILL_SUITE_CAPTURE, JSON.stringify(record) + '\n');

function serialized(game) {
  // Include public state, private and shared beliefs; upstream lazy decode caches
  // are intentionally ignored. A mutation by a test invalidates later snapshots.
  return JSON.stringify(game, (name, value) => {
    if (name === '_array') return undefined;
    if (value instanceof Map || value instanceof Set) return Array.from(value);
    return value;
  });
}

function canonical(value) {
  if (Array.isArray(value)) return value.map(canonical);
  if (!value || typeof value !== 'object') return value;
  return Object.fromEntries(Object.keys(value).sort().map(k => [k,canonical(value[k])]));
}

function fingerprint(game) {
  return createHash('sha256').update(serialized(game)).digest('hex');
}

function equalState(a, b) {
  const left = serialized(a), right = serialized(b);
  return left === right || left !== undefined && right !== undefined &&
    isDeepStrictEqual(JSON.parse(left), JSON.parse(right));
}

// A fixture can encode a prior clue without a turn/giver action in history.
// Capture only its public hints, explicit early-game flag and moved orders.
// The complete upstream object is independently reconstructed below.
export function initialize(game, run) {
  const before = diagnosticMode && snapshot(game);
  const earlyGame = game.state.early_game;
  const row = {notes:[], active:true};
  initializers.set(game, row);
  try { run(game); } finally { row.active = false; }
  if (before) row.fixture = initializerDelta(before, game);
  row.earlyGame = earlyGame === game.state.early_game ? undefined : game.state.early_game;
  row.chopMoved = game.state.hands.flat().filter(o => game.common.thoughts[o].status === 'chop moved');
}

export function recordPreClue(game, order, clues) {
  const row = initializers.get(game);
  if (row?.active) row.notes.push({order, clues:clues.map(({type, value, giver}) => ({type, value, giver}))});
}

function replayInitializer(markers) {
  return (other, preClue) => {
    if (markers.earlyGame !== undefined) other.state.early_game = markers.earlyGame;
    for (const {order, clues} of markers.notes) preClue(other, order, clues);
    for (const order of markers.chopMoved)
      other.common.updateThoughts(order, draft => draft.updateStatus('chop moved'));
  };
}

function discrepancy(original, rebuilt) {
  if (equalState(original, rebuilt)) return;
  for (const field of ['cardsLeft','endgameTurns','play_stacks','discard_stacks']) {
    if (!equalState(original.state[field], rebuilt.state[field]))
      return 'initializer overrides state.' + field;
  }
  if (!equalState(original.state.deck, rebuilt.state.deck))
    return 'initializer sets literal card properties outside its recorded clues';
  const altered = (view, copy) => view.thoughts.flatMap((card, index) =>
    ['possible','inferred','clued','clues','status'].filter(k => !equalState(card[k], copy.thoughts[index][k])));
  const common = [...new Set(altered(original.common, rebuilt.common))];
  if (common.length) return 'initializer directly sets common ' + common.sort().join('/');
  if (original.players.some((player, p) => altered(player, rebuilt.players[p]).length))
    return 'initializer edits individual player beliefs';
  return 'initializer changes other convention state after team elimination';
}

function separateSetup(globals, work) {
  const saved = {...globals};
  constructingPerspective = true;
  try { return work(); }
  finally { constructingPerspective = false; Object.assign(globals, saved); }
}

function locate() {
  const match = new Error().stack.match(/\/test\/(h-group|playful-sieve|ref-sieve|conventionless)\/([^()\s]+?\.js):(\d+):\d+/);
  if (!match) throw Error('Could not identify upstream setup site');
  return (exact ? match[1] + '/' : '') + match[2] + ':' + match[3];
}

export function start(game, hands, options, construct, globals) {
  if (constructingPerspective) return;
  const origin = locate(), n = hands.length, size = hands[0].length;
  const variant = game.state.variant.id;
  const unsupported = Object.keys(options).filter(k => ![
    'level', 'variant', 'ourPlayerIndex', 'starting', 'play_stacks', 'clue_tokens', 'strikes', 'discarded', 'init'
  ].includes(k));
  const initializer = initializers.get(game);
  const initializationProblem = initializer && separateSetup(globals, () =>
    discrepancy(game, construct(hands, game.state.ourPlayerIndex, replayInitializer(initializer))));
  let excluded;
  if (unsupported.length) excluded = 'unsupported setup option';
  else if (options.init && !initializer) excluded = 'custom initializer';
  else if (initializationProblem) excluded = initializationProblem;
  else if (!presets && options.play_stacks?.some(Boolean)) excluded = 'preset stacks';
  else if (!presets && options.discarded?.length) excluded = 'preset discards';
  else if (!presets && (options.strikes || (options.clue_tokens ?? 8) !== 8)) excluded = 'preset strikes or clues';
  else if (exact ? !variantKeys.has(variant) : ![0,16].includes(variant)) excluded = 'different variant';
  else if (exact && !['HGroup', 'PlayfulSieve', 'RefSieve'].includes(game.convention_name)) excluded = 'non-decision test class';
  else if (exact ? !(n >= 2 && n <= 6 && hands.every(h => h.length === size) &&
      Math.abs([0,0,5,5,4,4,3][n] - size) <= 1) : !(n >= 2 && n <= 5 && hands.every(h => h.length === size) &&
      (n === 2 ? size === 5 : n === 3 ? [4,5].includes(size) : size === 4))) excluded = 'different hand size';
  const setupDigest = exact && createHash('sha256').update(JSON.stringify(canonical(JSON.parse(serialized(game))))).digest('hex');
  write({origin, setup:true, setupDigest, initializer:!!options.init, excluded});
  const diagnostic = diagnosticMode && !!initializationProblem;
  if (excluded && !diagnostic) return;
  const events = game.state.deck.map(({ order, suitIndex, rank }, i) => ({
    type: 'draw', order, playerIndex: Math.floor(i / size), suitIndex, rank,
  }));
  const opening = presets && (initializer?.notes.length || initializer?.chopMoved.length || initializer?.earlyGame !== undefined || options.play_stacks?.some(Boolean) || options.discarded?.length ||
      options.strikes || (options.clue_tokens ?? 8) !== 8) ? {
    stacks: [...game.state.play_stacks], discards: game.state.discard_stacks.map(row => [...row]),
    clueTokens: game.state.clue_tokens, strikes: game.state.strikes,
    ...(initializer?.chopMoved.length ? {chopMoved:initializer.chopMoved} : {}),
    ...(initializer?.notes.length ? {preClues:initializer.notes} : {}),
    ...(initializer?.earlyGame !== undefined ? {earlyGame:initializer.earlyGame} : {}),
  } : undefined;
  const perspectives = new Map();
  if (diagnostic || initializer && process.env.WILL_SUITE_PERSPECTIVES === '1') {
    for (let seat = 0; seat < n; seat++) {
      if (events.some(e => e.playerIndex !== seat && e.suitIndex < 0)) {
        write({[diagnostic ? 'diagnosticSetup' : 'perspectiveSetup']:true, seat, reason:'unidentified opponent card in initial hands'});
        continue;
      }
      const masked = hands.map((h,p) => p === seat ? h.map(() => 'xx') : [...h]);
      separateSetup(globals, () => {
        const original = construct(masked, seat);
        const context = {...globals};
        if (diagnostic) {
          const fixture = initializers.get(original).fixture;
          perspectives.set(seat, {game:original, globals:context, fixture});
          write({diagnosticSetup:true, seat, reason:'available'});
          return;
        }
        const rebuilt = construct(masked, seat, replayInitializer(initializer));
        if (discrepancy(original, rebuilt)) {
          write({perspectiveSetup:true, seat, reason:'initializer changes on redacting the observer'});
          return;
        }
        perspectives.set(seat, {game:original, globals:context});
        write({perspectiveSetup:true, seat, reason:'available'});
      });
    }
  }
  if (diagnostic && opening) { delete opening.preClues; delete opening.chopMoved; }
  games.set(game, { origin, opening, perspectives, globals, diagnostic, limitation:initializationProblem, variant: exact ? variantKeys.get(variant) : variant === 0 ? 'base' : 'rainbow', level: game.level ?? 1,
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
  if (!row?.perspectives.size) return;
  const saved = {...row.globals};
  for (const [seat, lens] of row.perspectives) {
    if (event.type === 'draw' && event.playerIndex !== seat && event.suitIndex < 0) {
      row.perspectives.delete(seat); continue;
    }
    const visible = structuredClone(event);
    if (event.type === 'draw' && event.playerIndex === seat) Object.assign(visible, {suitIndex:-1, rank:-1});
    try {
      Object.assign(row.globals, lens.globals);
      lens.game.catchup = true;
      lens.game = lens.game.handle_action(visible);
      lens.globals = {...row.globals};
    } catch (error) {
      write({origin:row.origin, excluded:'original redacted perspective raised ' + error.name});
      row.perspectives.delete(seat);
    } finally { Object.assign(row.globals, saved); }
  }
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
    if (!observation) continue;
    const lens = row.perspectives.get(seat);
    if (row.diagnostic) {
      if (lens) {
        const sample = {diagnostic:true, origin:row.origin, turn, actor, observation,
          limitation:row.limitation, fixture:lens.fixture};
        write({...sample, expected:{...inspect(lens.game), hypo:inspectHypo(lens.game)}});
        lens.sample = sample;
      }
      continue;
    }
    if (lens) {
      const expected = inspect(lens.game);
      write({perspective:true, origin:row.origin, turn, actor, observation, expected});
    }
    if (!captureDirect || seat !== game.state.ourPlayerIndex) continue;
    // Some upstream puzzles supply the observer's own faces. Their in-memory
    // deductions may already have used information absent from our protocol.
    if (row.events.some(e => e.type === 'draw' && e.playerIndex === seat && e.suitIndex >= 0)) continue;
    write({ direct:true, origin:row.origin, turn, actor, observation, expected:inspect(game) });
    row.direct = { observation, turn, actor, fingerprint:row.fingerprint };
  }
}

function inspect(game) {
  const orders = game.state.hands.flat().sort((a,b) => a-b);
  const beliefs = orders.map(order => ({order, possible:game.me.thoughts[order].possible.value,
    inferred:game.me.thoughts[order].inferred.value}));
  const chopMoved = orders.filter(o => game.common.thoughts[o].status === 'chop moved');
  return {beliefs, chopMoved};
}

// Wrap actual take_action calls by the upstream tests, at their own deadline.
export async function take(game, next) {
  const row = games.get(game), direct = row?.direct;
  const eligible = direct && direct.actor === game.state.ourPlayerIndex && direct.fingerprint === fingerprint(game);
  const action = await next();
  if (row?.diagnostic) {
    const lens = row.perspectives.get(game.state.ourPlayerIndex);
    if (lens?.sample && lens.sample.actor === game.state.ourPlayerIndex && row.fingerprint === fingerprint(game)) {
      const saved = {...row.globals};
      try {
        Object.assign(row.globals, lens.globals);
        const redacted = await lens.game.take_action();
        write({...lens.sample, expected:{action:redacted}, originalAction:action});
      } finally { Object.assign(row.globals, saved); }
    }
  }
  if (eligible) write({ direct:true, origin:row.origin, turn:direct.turn, actor:direct.actor,
    observation:direct.observation, expected:{action} });
  return action;
}

export function solve(game, compute) {
  const result = compute(game);
  const row = games.get(game), lens = row?.perspectives.get(game.state.ourPlayerIndex);
  if (row?.diagnostic && lens?.sample) {
    // All five calls in this group solve the game of the current observer.
    const saved = {...row.globals};
    try {
      Object.assign(row.globals, lens.globals);
      const {action, winrate} = compute(lens.game);
      write({...lens.sample, expected:{solve:{solved:true, action,
        winrate:{numerator:winrate.numerator, denominator:winrate.denominator}}},
        originalSolve:{solved:true, action:result.action,
          winrate:{numerator:result.winrate.numerator, denominator:result.winrate.denominator}}});
    } finally { Object.assign(row.globals, saved); }
  }
  return result;
}

function emit(row, turn, actor, seat) {
  const { origin, variant, level, playerCount, handSize, initialSeat, events } = row;
  const decision = seat === actor;
  if (events.some(e => e.type === 'draw' && e.playerIndex !== seat && e.suitIndex < 0)) {
    if (decision && !row.diagnostic) write({ origin, turn, excluded: 'unidentified visible draw' });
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
  if (!row.diagnostic) write({ origin, turn, decision, actor:player(actor), adaptations, observation });
  return observation;
}
