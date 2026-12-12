// SPDX-License-Identifier: GPL-3.0-only
// Follow the JS benchmark trajectory and compare both engines at each shared pre-turn state.
import { spawnSync } from "node:child_process";
import { isDeepStrictEqual, parseArgs } from "node:util";
import { readFile } from "node:fs/promises";
import { dirname, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { compatibleDeal, firstSeed, observation } from "../scripts/benchmark/deals.mjs";
import { Table } from "./table.mjs";
import { restoreWillSeats } from "./reference/forecast-game.js";
import { globals } from "./reference/src/tools/util.js";

const { values, positionals } = parseArgs({
  allowPositionals:true, options:{wasm:{type:"string"}, strict:{type:"boolean"}},
});
const count = Number(positionals[0] ?? 5);
const budget = Number(positionals[1] ?? 100);
if (positionals.length > 2 || !Number.isSafeInteger(count) || count < 1 || !Number.isSafeInteger(budget) || budget < 0) {
  throw Error("Usage: node oracle/forecast-parity.mjs [number-of-deals] [endgame-budget-ms] [--strict] [--wasm FILE]");
}

function native(request) {
  const cmd = spawnSync(process.env.WILL_BOT_BIN ?? "target/release/will-bot", {
    input: JSON.stringify(request), encoding: "utf8",
  });
  if (cmd.error) throw cmd.error;
  if (cmd.status !== 0) throw Error(cmd.stderr);
  const result = JSON.parse(cmd.stdout);
  if (result.error) throw Error(result.error);
  return result;
}

const engines = {native};
if (values.wasm) {
  const wasm = resolve(values.wasm);
  const {loadEngine} = await import(pathToFileURL(resolve(dirname(wasm), "loader.mjs")));
  engines.wasm = (await loadEngine(await readFile(wasm))).decide;
}
for (let index = 0; index < count; index++) {
  const deck = compatibleDeal(index);
  const table = new Table(observation.variant, observation.level, observation.playerCount, observation.handSize, deck);
  let games = restoreWillSeats(observation, deck);
  const seed = firstSeed + index;
  const comparisons = Object.fromEntries(Object.keys(engines).map(name => [name, {
    matchingActions:0, matchingReasons:0, firstActionDifference:null, firstReasonDifference:null,
  }]));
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
    for (const [name, decide] of Object.entries(engines)) {
      const result = decide({op:"decide", observation:preturn, endgameBudgetMs:budget});
      if (result.error) throw Error(result.error);
      const comparison = comparisons[name];
      const turn = table.turn;
      if (isDeepStrictEqual(result.action, action)) comparison.matchingActions++;
      else comparison.firstActionDifference ??= {turn, seat:table.seat, js:{action,reason}, [name]:result};
      if (result.reason === reason) comparison.matchingReasons++;
      else comparison.firstReasonDifference ??= {turn, seat:table.seat, js:reason, [name]:result.reason};
    }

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
  const jsScore = games[0].state.score;
  for (const [name, decide] of Object.entries(engines)) {
    const {score,error} = decide({op:"simulate", observation, deck, endgameBudgetMs:budget});
    if (error) throw Error(error);
    const comparison = comparisons[name];
    console.log(JSON.stringify({seed, target:name, endgameBudgetMs:budget, turns:table.turn,
      jsScore, [name + "Score"]:score, ...comparison}));
    if (values.strict && (jsScore !== score || comparison.matchingActions !== table.turn
        || comparison.matchingReasons !== table.turn)) process.exitCode = 1;
  }
}
