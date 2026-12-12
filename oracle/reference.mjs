// SPDX-License-Identifier: GPL-3.0-only
import { replayWillGame } from "./reference/runtime.js";
import { produce } from "./reference/src/StateProxy.js";
import { IdentitySet } from "./reference/src/basics/IdentitySet.js";
import { applyInitializer } from "./upstream-suite/diagnostics.mjs";
import logger from "./reference/src/tools/logger.js";

logger.off();

export function replay(observation, fixture) {
  const initialize = fixture ? game => applyInitializer(game, fixture, produce, IdentitySet) : undefined;
  return replayWillGame(observation, structuredClone(observation.events), undefined, initialize);
}

export function inspect(game) {
  return game.state.hands.flat().sort((a, b) => a - b).map(order => {
    const { possible, inferred } = game.me.thoughts[order];
    return { order, possible: possible.value, inferred: inferred.value };
  });
}

export async function reference(observation, endgameBudgetMs) {
  const game = replay(observation);
  if (game.state.currentPlayerIndex !== game.state.ourPlayerIndex) throw Error("Actor differs from observer.");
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
