// SPDX-License-Identifier: GPL-3.0-only
// Generate fresh JS-led positions. Every target receives the same pre-turn history.
import { closeSync, openSync, writeSync } from "node:fs";
import { parseArgs } from "node:util";
import { Table, seededDeck } from "./table.mjs";
import { reference } from "./reference.mjs";
import catalog from "../catalog/variants.json" with { type: "json" };
import { variants, resolveVariant } from "./reference/finesse-variants.js";

const { values } = parseArgs({ options: {
  turns: {type:"string", default:"16"}, seed:{type:"string",default:"81001"},
  players:{type:"string",default:"2,3,4,5,6"}, convention:{type:"string",default:"HGroup"},
  levels:{type:"string",default:"1,5,11,14"}, variant:{type:"string"}, budget:{type:"string",default:"0"},
  errors:{type:"string"}, catalog:{type:"boolean"},
}});
if (values.variant && values.catalog) throw Error("Choose --variant or --catalog");
const selected = values.catalog ? catalog.names.map(([name]) => name) : values.variant?.split(",") ?? Object.keys(variants);
function integers(raw, min, max) {
  const values = raw.split(",").map(Number);
  if (!values.every(x => Number.isSafeInteger(x) && x >= min && x <= max)) throw Error("Invalid option: " + raw);
  return values;
}
const count = integers(values.turns, 1, 1000)[0], budget = integers(values.budget, 0, 3600000)[0];
const seeds = integers(values.seed, 0, 0xffffffff), players = integers(values.players, 2, 6);
const levels = integers(values.levels, 1, 14);
const errors = values.errors && openSync(values.errors, "w");
console.log = (...args) => console.error(...args);
try {
  for (const convention of values.convention.split(",")) {
    if (!["HGroup","PlayfulSieve","RefSieve"].includes(convention)) throw Error("Unknown convention: " + convention);
    for (const variant of selected) {
      resolveVariant(variant);
      for (const n of players) {
        if (convention === "PlayfulSieve" && n !== 2) continue;
        for (const level of convention === "HGroup" ? levels : [1]) {
          for (const seed of seeds) await generate(variant, convention, n, level, seed);
        }
      }
    }
  }
} finally {
  if (errors !== undefined) closeSync(errors);
}

async function generate(variant, convention, n, level, seed) {
  const table = new Table(variant, level, n, [0,0,5,5,4,4,3][n], seededDeck(variant,seed));
  for (let turn = 0; turn < count; turn++) {
    const observation = {...table.observe(), convention};
    const id = [convention,variant,n+"p","h"+level,"s"+seed,"t"+turn].join("-");
    let expected;
    try {
      expected = await reference(observation,budget);
      table.move(expected.action);
    } catch (error) {
      if (errors === undefined) throw Error(id, {cause:error});
      writeSync(errors, JSON.stringify({id, observation, endgameBudgetMs:budget, action:expected?.action,
        stage: expected ? "apply-reference-action" : "reference", error:error.message}) + "\n");
      console.error(id + ": " + error.message);
      process.exitCode = 1;
      return;
    }
    process.stdout.write(JSON.stringify({id,observation,endgameBudgetMs:budget,expected}) + "\n");
    if (table.remainingTurns === 0 || table.strikes === 3 || table.stacks.every(x => x === 5)) break;
  }
}
