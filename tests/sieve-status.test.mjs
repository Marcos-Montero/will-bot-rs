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
