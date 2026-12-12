// SPDX-License-Identifier: GPL-3.0-only
// Follow the JS benchmark trajectory and compare both engines at each shared pre-turn state.
import { spawnSync } from "node:child_process";
import { isDeepStrictEqual } from "node:util";
import { compatibleDeal, firstSeed, observation } from "../scripts/benchmark/deals.mjs";
import { Table } from "./table.mjs";
import { restoreWillSeats } from "./reference/forecast-game.js";
import { globals } from "./reference/src/tools/util.js";

const count = Number(process.argv[2] ?? 5);
const budget = Number(process.argv[3] ?? 100);
if (!Number.isSafeInteger(count) || count < 1 || !Number.isSafeInteger(budget) || budget < 0) {
  throw Error("Usage: node oracle/forecast-parity.mjs [number-of-deals] [endgame-budget-ms]");
}

function native(request) {
  const cmd = spawnSync(process.env.WILL_BOT_BIN ?? "target/release/will-bot", {
    input: JSON.stringify({ ...request, endgameBudgetMs: budget }), encoding: "utf8",
  });
  if (cmd.error) throw cmd.error;
  if (cmd.status !== 0) throw Error(cmd.stderr);
  const result = JSON.parse(cmd.stdout);
  if (result.error) throw Error(result.error);
  return result;
}

for (let index = 0; index < count; index++) {
  const deck = compatibleDeal(index);
  const table = new Table(observation.variant, observation.level, observation.playerCount, observation.handSize, deck);
  let games = restoreWillSeats(observation, deck);
  const seed = firstSeed + index;
  let firstActionDifference = null;
  let firstReasonDifference = null;
  let matchingActions = 0;
  let matchingReasons = 0;
  for (;;) {
    const state = games[0].state;
    if (state.strikes >= 3 || state.endgameTurns === 0 || state.score === state.maxScore) break;
    const preturn = table.observe();
    const game = games[table.seat];
    // Zero disables Rust search. A deadline already elapsed gives JS the same fallback.
    game.state.options.endgameBudgetMs = budget === 0 ? -1 : budget;
    globals.cache.clear();
    let reason;
    const action = await game.take_action(selected => { reason = selected; });
    const result = native({ op: "decide", observation: preturn });
    const turn = table.turn;
    if (isDeepStrictEqual(result.action, action)) matchingActions++;
    else firstActionDifference ??= { turn, seat: table.seat, js: { action, reason }, native: result };
    if (result.reason === reason) matchingReasons++;
    else firstReasonDifference ??= { turn, seat: table.seat, js: reason, native: result.reason };

    const processed = table.events.length;
    table.move(action);
    games = games.map((view, seat) => {
      globals.cache.clear();
      for (const event of table.observe(seat).events.slice(processed)) {
        const s = view.state;
        if (s.strikes >= 3 || s.endgameTurns === 0 || s.score === s.maxScore) break;
        view = view.handle_action(event);
      }
      return view;
    });
  }
  console.log(JSON.stringify({
    seed, endgameBudgetMs: budget, turns: table.turn, matchingActions, matchingReasons,
    jsScore: games[0].state.score, nativeScore: native({ op: "simulate", observation, deck }).score,
    firstActionDifference, firstReasonDifference,
  }));
}
