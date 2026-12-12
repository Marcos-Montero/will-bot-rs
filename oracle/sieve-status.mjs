// SPDX-License-Identifier: GPL-3.0-only
// Differential Sieve decisions, visible identities and convention notes, by seat.
// With no input, generate independent physical deals and replay the JS decisions.
import { readFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { parseArgs, isDeepStrictEqual } from "node:util";
import { resolve, dirname } from "node:path";
import { pathToFileURL } from "node:url";
import { replay } from "./reference.mjs";
import { CARD_STATUS } from "./reference/src/basics/Card.js";
import { Table, seededDeck } from "./table.mjs";

const { values } = parseArgs({
  options: {
    native: { type: "string", default: "target/release/will-bot" },
    input: { type: "string" },
    wasm: { type: "string" },
    seed: { type: "string", default: "4187" },
    turns: { type: "string", default: "100" },
    variant: { type: "string", default: "base" },
    players: { type: "string", default: "2,3,4,5" },
    convention: { type: "string", default: "RefSieve,PlayfulSieve" },
  },
});
const limit = Number(values.turns),
  seeds = values.seed.split(",").map(Number);
if (
  !Number.isInteger(limit) ||
  limit <= 0 ||
  !seeds.every(seed => Number.isInteger(seed) && seed >= 0 && seed <= 0xffffffff)
)
  throw Error("Invalid turn count or seed");
const oracleErrors = [], rejected = [], rows = [];
let completedGames = 0;
function snapshot(game, player) {
  const orders = game.state.hands.flat().sort((a, b) => a - b);
  const withStatus = (status) =>
    orders.filter((o) => player.thoughts[o].status === status);
  return {
    calledToPlay: withStatus(CARD_STATUS.CALLED_TO_PLAY),
    calledToDiscard: withStatus(CARD_STATUS.CALLED_TO_DC),
    finessed: withStatus(CARD_STATUS.FINESSED),
    chopMoved: withStatus(CARD_STATUS.CM),
    permissionToDiscard: orders.filter(
      (o) => player.thoughts[o].permission_to_discard,
    ),
    beliefs: orders.map((order) => {
      const c = player.thoughts[order];
      return { order, possible: c.possible.value, inferred: c.inferred.value };
    }),
  };
}
async function record(id, observation, budget = 0) {
  let phase = 'replay';
  try {
    const game = replay(observation);
    phase = 'decision';
    game.state.options = {
      ...game.state.options,
      endgameBudgetMs: budget === 0 ? -1 : budget,
    };
    const common = snapshot(game, game.common),
      player = snapshot(game, game.me);
    const decision =
      game.state.currentPlayerIndex === observation.seat
        ? await game.take_action()
        : null;
    // The solver sometimes repeats the actor in an otherwise identical action.
    if (decision?.playerIndex != null && decision.playerIndex !== observation.seat)
      throw Error("The reference chose an action for another seat");
    const action = decision && {
      type: decision.type,
      target: decision.target,
      ...(decision.value === undefined ? {} : { value: decision.value }),
    };
    rows.push({
      id,
      observation,
      budget,
      expected: { action, common, player },
    });
    return action;
  } catch (e) {
    oracleErrors.push({ id, phase, message: e.message });
    rejected.push({ id, phase, observation, budget, error:e.message });
    return undefined;
  }
}
if (values.input) {
  for (const line of readFileSync(values.input, "utf8")
    .split("\n")
    .filter((x) => x.trim())) {
    const { id, observation, endgameBudgetMs } = JSON.parse(line);
    if (["RefSieve", "PlayfulSieve"].includes(observation.convention))
      await record(id, observation, endgameBudgetMs);
  }
} else {
  for (const convention of values.convention.split(",")) {
    if (!["RefSieve", "PlayfulSieve"].includes(convention))
      throw Error("Unknown Sieve convention");
    for (const n of values.players.split(",").map(Number)) {
      if (![2, 3, 4, 5, 6].includes(n)) throw Error("Invalid player count");
      if (convention === "PlayfulSieve" && n !== 2) continue;
      for (const variant of values.variant.split(",")) {
        for (const seed of seeds) {
          const table = new Table(
            variant,
            1,
            n,
            [0, 0, 5, 5, 4, 4, 3][n],
            seededDeck(variant, seed),
          );
          for (let turn = 0; turn < limit; turn++) {
            const observation = { ...table.observe(), convention };
            const id = [
              convention,
              variant,
              n + "p",
              "s" + seed,
              "t" + turn,
            ].join("-");
            const action = await record(id, observation);
            if (!action) break;
            try {
              table.move(action);
            } catch (e) {
              oracleErrors.push({ id, phase: "apply", message: e.message });
              break;
            }
            if (
              table.remainingTurns === 0 ||
              table.strikes === 3 ||
              table.stacks.every((x) => x === 5)
            ) {
              completedGames++;
              break;
            }
          }
        }
      }
    }
  }
}
if (!rows.length && !rejected.length) {
  console.error(JSON.stringify({ observations: 0, matched: 0, oracleErrors }));
  throw Error("No replayable Sieve observations");
}
const requests = [
  ...rows.map(row => ({...row, op: "inspect-sieve"})),
  ...rejected.flatMap(row => [{...row, op: "inspect-sieve"}, {...row, op: "inspect"}]),
];
const input = requests.map(({op, observation, budget}) =>
  JSON.stringify({op, observation, endgameBudgetMs:budget})).join("\n") + "\n";
const cli = spawnSync(resolve(values.native), [], {
  input,
  encoding: "utf8",
  maxBuffer: 256 * 1024 * 1024,
});
if (cli.error || cli.status !== 0) throw cli.error ?? Error(cli.stderr);
const actual = cli.stdout
  .trim()
  .split("\n")
  .map((line) => JSON.parse(line));
if (actual.length !== requests.length) throw Error("Incomplete native response");
if (values.wasm) {
  const path = resolve(values.wasm);
  const { loadEngine } = await import(pathToFileURL(resolve(dirname(path), "loader.mjs")));
  const engine = await loadEngine(readFileSync(path));
  for (const [i, {id, op, observation, budget}] of requests.entries()) {
    let portable;
    try {
      portable = engine.decide({op, observation, endgameBudgetMs:budget});
    } catch (e) {
      portable = {error:e.message};
    }
    if (!isDeepStrictEqual(portable, actual[i])) {
      throw Error("Native and WASM differ at " + id + " (" + op + ")");
    }
  }
}
const matches = {};
let full = 0;
rows.forEach(({ id, expected }, index) => {
  const result = actual[index],
    different = [];
  for (const [path, want, got] of [
    ["action", expected.action, result.action],
    ...["common", "player"].flatMap((view) =>
      Object.keys(expected[view]).map((field) => [
        view + "." + field,
        expected[view][field],
        result[view]?.[field],
      ]),
    ),
  ]) {
    matches[path] ??= 0;
    if (isDeepStrictEqual(want, got)) matches[path]++;
    else
      different.push({
        path,
        want:
          Array.isArray(want) && path.endsWith("beliefs")
            ? want.find((x, i) => !isDeepStrictEqual(x, got?.[i]))
            : want,
        got:
          Array.isArray(got) && path.endsWith("beliefs")
            ? got.find((x, i) => !isDeepStrictEqual(x, want?.[i]))
            : got,
      });
  }
  if (different.length) console.error(JSON.stringify({ id, different }));
  else full++;
});
let matchedErrors = 0;
for (const [index, {id, phase, error}] of rejected.entries()) {
  const decision = actual[rows.length + index * 2];
  const inspection = actual[rows.length + index * 2 + 1];
  if (decision.error === error && !decision.action && (phase === "replay"
      ? inspection.error === error : Array.isArray(inspection.beliefs))) {
    matchedErrors++;
  } else {
    console.error(JSON.stringify({id, phase, expectedError:error, decision, inspection}));
  }
}
console.log(
  JSON.stringify({
    observations: rows.length,
    matched: full,
    matches,
    ...(values.input ? {} : { completedGames }),
    matchedErrors,
    ...(values.wasm ? {nativeWasm: requests.length} : {}),
    oracleErrors,
  }),
);
if (full !== rows.length || matchedErrors !== oracleErrors.length) process.exitCode = 1;
