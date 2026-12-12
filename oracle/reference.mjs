// SPDX-License-Identifier: GPL-3.0-only
import { createWillGame } from "./reference/runtime.js";
import { team_elim } from "./reference/src/basics/helper.js";
import { CARD_STATUS } from "./reference/src/basics/Card.js";
import { produce } from "./reference/src/StateProxy.js";
import { find_possibilities } from "./reference/src/variants.js";
import { IdentitySet } from "./reference/src/basics/IdentitySet.js";
import { applyInitializer } from "./upstream-suite/diagnostics.mjs";
import logger from "./reference/src/tools/logger.js";

logger.off();

export function replay(observation, fixture) {
  let game = createWillGame(observation);
  for (const event of structuredClone(observation.events)) {
    game = game.handle_action(event);
    if ((observation.opening || fixture) && event.type === "draw" && event.order + 1 === game.state.numPlayers * game.state.handSize)
      installOpening(game, observation.opening ?? {
        stacks:game.state.play_stacks, discards:game.state.discard_stacks,
        strikes:game.state.strikes, clueTokens:game.state.clue_tokens,
      }, fixture);
  }
  return game;
}

// The upstream test helper sets these public fields after dealing, then runs
// team elimination and takes a rewind base. Hidden identities stay redacted.
function installOpening(game, board, fixture) {
  const { state, common } = game;
  state.play_stacks = [...board.stacks];
  for (const view of game.allPlayers) view.hypo_stacks = [...board.stacks];
  state.discard_stacks = board.discards.map(suit => [...suit]);
  for (const [suitIndex, suit] of board.discards.entries()) {
    for (const [index, count] of suit.entries()) {
      if (count === state.cardCount({suitIndex, rank:index+1}))
        state.max_ranks[suitIndex] = Math.min(state.max_ranks[suitIndex], index);
    }
  }
  state.cardsLeft -= state.score + board.discards.flat().reduce((a,b) => a+b, 0);
  state.clue_tokens = board.clueTokens;
  state.strikes = board.strikes;
  if (board.earlyGame !== undefined) state.early_game = board.earlyGame;
  for (const {order, clues} of board.preClues ?? []) {
    const record = draft => {
      draft.clued = true;
      for (const clue of clues) draft.clues.push({...clue, turn:-1});
    };
    state.deck[order] = produce(state.deck[order], record);
    const possible = clues.reduce((ids, clue) => ids.intersect(find_possibilities(clue, state.variant)), state.all_ids);
    common.updateThoughts(order, draft => {
      draft.inferred = possible;
      draft.possible = possible;
      draft.status = CARD_STATUS.CLUED;
      record(draft);
    });
  }
  for (const order of board.chopMoved ?? [])
    common.updateThoughts(order, draft => draft.updateStatus(CARD_STATUS.CM));
  if (fixture) applyInitializer(game, fixture, produce, IdentitySet);
  let updated = common.card_elim(state);
  if (game.good_touch) updated = updated.good_touch_elim(state);
  Object.assign(common, updated.refresh_links(state));
  team_elim(game);
  game.base = { state:state.minimalCopy(), players:game.players.map(p => p.clone()), common:common.clone() };
}

export function inspect(game) {
  return game.state.hands.flat().sort((a, b) => a - b).map(order => {
    const { possible, inferred } = game.me.thoughts[order];
    return { order, possible: possible.value, inferred: inferred.value };
  });
}

export async function reference(observation, endgameBudgetMs) {
  const game = replay(observation);
  if (game.state.currentPlayerIndex !== observation.seat) throw Error("Actor differs from observer.");
  if (endgameBudgetMs !== undefined) {
    // A negative timeout expires before the first clock read in the JS solver.
    game.state.options = { ...game.state.options, endgameBudgetMs: endgameBudgetMs === 0 ? -1 : endgameBudgetMs };
  }
  const beliefs = inspect(game);
  const chopMoved = game.state.hands.flat().filter(o => game.common.thoughts[o].status === "chop moved").sort((a,b) => a-b);
  let reason;
  const action = await game.take_action(selected => { reason = selected; });
  return { action, reason, beliefs, chopMoved };
}
