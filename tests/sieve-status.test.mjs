// SPDX-License-Identifier: GPL-3.0-only
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import test, { before } from "node:test";

const root = fileURLToPath(new URL("../", import.meta.url));
const native = resolve(root, "target/debug/will-bot");

before(() =>
  execFileSync("cargo", ["build", "--quiet", "--bin", "will-bot"], {
    cwd: root,
  }),
);

function compare(convention, variant, seed, turns, players = "2") {
  const output = execFileSync(
    process.execPath,
    [
      "oracle/sieve-status.mjs",
      "--native",
      native,
      "--convention",
      convention,
      "--players",
      players,
      "--variant",
      variant,
      "--seed",
      String(seed),
      "--turns",
      String(turns),
    ],
    { cwd: root, encoding: "utf8" },
  );
  const result = JSON.parse(output.trim().split("\n").at(-1));
  assert.deepEqual(result.oracleErrors, []);
  assert.equal(result.observations, result.matched);
  for (const [field, count] of Object.entries(result.matches)) {
    assert.equal(count, result.observations, field);
  }
  return result;
}

test("all common and observer Sieve notes match Will across a complete generated deal", () => {
  const result = compare("RefSieve", "base", 4187, 100);
  assert.equal(result.completedGames, 1);
  assert.equal(result.observations, 61);
});

test("Playful Sieve reproduces the rotating observer's public and private notes", () => {
  const result = compare("PlayfulSieve", "base", 81001, 8);
  assert.equal(result.observations, 8);
});

test("three to five players resolve delayed finesses through the end of each deal", () => {
  for (const [players, seed, turns] of [[3, 4192, 32], [4, 4208, 38], [5, 4189, 46]]) {
    const result = compare("RefSieve", "base", seed, 100, String(players));
    assert.equal(result.completedGames, 1);
    assert.equal(result.observations, turns);
  }
});

test("Sieve reports decision and replay errors at the same turn as Will", () => {
  for (const [convention, variant, players, valid, phase, error] of [
    ["PlayfulSieve", "base", 2, 5, "replay", "Cannot assign to read only property 'suitIndex' of object '#<Card>'"],
    ["RefSieve", "black5", 3, 44, "decision", "Invalid reference arrangement: 8 cards for 3 draws"],
  ]) {
    const output = execFileSync(process.execPath, ["oracle/sieve-status.mjs",
      "--native", native, "--convention", convention, "--variant", variant,
      "--players", String(players), "--seed", "314159", "--turns", String(valid + 1),
    ], {cwd:root, encoding:"utf8"});
    const report = JSON.parse(output.trim());
    assert.equal(report.completedGames, 0);
    assert.equal(report.observations, valid);
    assert.equal(report.matched, valid);
    assert.equal(report.matchedErrors, 1);
    assert.deepEqual(report.oracleErrors, [{
      id: [convention, variant, players + "p", "s314159", "t" + valid].join("-"), phase, message:error,
    }]);
  }
});

test("identifying a hidden Playful card succeeds once elimination has copied its notes", async () => {
  const { replay, inspect } = await import("../oracle/reference.mjs");
  const frozen = "Cannot assign to read only property 'suitIndex' of object '#<Card>'";
  for (const convention of ["PlayfulSieve", "RefSieve", "HGroup"]) {
    for (const lastVisibleRank of [2, 5]) {
      // Only a visible five exhausts a face and copies the first player's private notes.
      const events = Array.from({length:10}, (_, order) => ({
        type:"draw", order, playerIndex:order < 5 ? 0 : 1,
        suitIndex:order < 5 ? -1 : order - 5, rank:order < 5 ? -1 : order === 9 ? lastVisibleRank : 2,
      }));
      events.push({type:"play", playerIndex:0, order:1, suitIndex:0, rank:1});
      const observation = {variant:"base", level:1, convention, playerCount:2, handSize:5, seat:0, events};
      const response = JSON.parse(execFileSync(native, [], {
        input: JSON.stringify({op:"inspect", observation}) + "\n", encoding:"utf8",
      }));
      if (lastVisibleRank === 2 && convention === "PlayfulSieve") {
        assert.throws(() => replay(observation), {message:frozen});
        assert.deepEqual(response, {error:frozen});
      } else {
        const game = replay(observation);
        assert.equal(game.common.thoughts[1].rewinded, true);
        assert.deepEqual(response.beliefs, inspect(game));
      }
    }
  }
});

test("the Playful copy limit distinguishes replay, clue simulation and a direct play", async () => {
  const { replay, inspect, reference } = await import("../oracle/reference.mjs");
  const { Table, seededDeck } = await import("../oracle/table.mjs");
  const table = new Table("black5", 1, 2, 5, seededDeck("black5", 11));
  const observation = table => ({ ...table.observe(), convention: "PlayfulSieve" });
  const call = (op, observation) => JSON.parse(execFileSync(native, [], {
    input: JSON.stringify({ op, observation, endgameBudgetMs: 0 }) + "\n", encoding: "utf8",
  }));
  for (let turn = 0; turn < 14; turn++) table.move((await reference(observation(table), 0)).action);
  const position = Object.assign(Object.create(Table.prototype), structuredClone(table));
  const error = "Maximum recursive depth reached.";
  // The same order can be played or discarded. One continuation needs to
  // evaluate a hypothetical clue, while the other can act directly.
  position.move({ type: 1, target: 0 });
  const clueSearch = observation(position);
  assert.deepEqual(call("inspect", clueSearch).beliefs, inspect(replay(clueSearch)));
  await assert.rejects(reference(clueSearch, 0), { message: error });
  assert.deepEqual(call("decide", clueSearch), { error });

  table.move({ type: 0, target: 0 });
  const direct = observation(table);
  const {action} = await reference(direct, 0);
  assert.deepEqual(call("decide", direct).action, action);
  table.move(action);
  const exhausted = observation(table);
  assert.throws(() => replay(exhausted), { message: error });
  assert.deepEqual(call("inspect", exhausted), { error });
});
