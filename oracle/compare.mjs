// SPDX-License-Identifier: GPL-3.0-only
import { spawnSync } from "node:child_process";
import { createReadStream } from "node:fs";
import { createInterface } from "node:readline";
import { readFile } from "node:fs/promises";
import { isDeepStrictEqual, parseArgs } from "node:util";
import { pathToFileURL } from "node:url";
import { resolve, dirname } from "node:path";
import { cases } from "./cases.mjs";
import { reference } from "./reference.mjs";
import { recordedTables, replayTable } from "./trajectories.mjs";

const { values } = parseArgs({ options: {
  recorded: { type: "boolean" }, matrix: { type: "boolean" }, turns: { type: "string", default: "2" }, seed: { type: "string", default: "1200" },
  filter: { type: "string", default: "" }, native: { type: "string" }, wasm: { type: "string" },
  budget: {type:"string"}, combined: {type:"boolean"}, input: { type: "string" }, dump: { type: "boolean" }, equivalence: { type: "boolean" },
} });
if (!values.native && !values.wasm && !values.dump) throw Error("Specify --native PATH, --wasm PATH or --dump.");
if (values.equivalence && !(values.native && values.wasm)) throw Error("--equivalence requires both --native and --wasm.");
const turns = Number(values.turns), seed = Number(values.seed);
if (!(Number.isSafeInteger(turns) && turns > 0) || !(Number.isInteger(seed) && seed >= 0 && seed <= 0xffffffff)) {
  throw Error("Expected positive --turns and unsigned 32-bit --seed.");
}
// Upstream sometimes enables diagnostic logging while handling a rewind.
// Keep the NDJSON stream machine-readable even for those complete games.
if (values.dump) console.log = (...args) => console.error(...args);
const budget = values.budget === undefined ? undefined : Number(values.budget);
if (budget !== undefined && (!Number.isSafeInteger(budget) || budget < 0)) throw Error("Invalid --budget.");
const rows = [];
async function* savedCases(path) {
  const lines = createInterface({input:createReadStream(path),crlfDelay:Infinity});
  for await (const line of lines) {
    if (!line.trim()) continue;
    const row = JSON.parse(line);
    if (row.id.includes(values.filter)) yield row;
  }
}
function* recordedCases() {
  for (const trace of recordedTables(seed, values.filter)) yield* replayTable(trace, turns);
}
if (values.recorded && values.input) throw Error("--recorded and --input select different inputs.");
const corpus = values.input
  ? savedCases(values.input)
  : values.recorded ? recordedCases() : cases({ matrix: values.matrix, turns, seed, filter: values.filter });
for await (const row of corpus) {
  if (budget !== undefined || !row.expected) {
    row.expected = await reference(row.observation, budget);
    row.endgameBudgetMs = budget;
  }
  if (row.endgameBudgetMs !== undefined && (!Number.isSafeInteger(row.endgameBudgetMs) || row.endgameBudgetMs < 0)) {
    throw Error("Invalid recorded endgame budget for " + row.id);
  }
  if (values.dump) process.stdout.write(JSON.stringify(row) + "\n");
  rows.push(row);
}
if (!rows.length) throw Error("No matching observations.");
const requests = rows.flatMap(({ observation, endgameBudgetMs }) => {
  if (values.combined) return [{ op: "analyze", observation, endgameBudgetMs }];
  const decision = endgameBudgetMs === undefined ? observation : { op: "decide", observation, endgameBudgetMs };
  return [decision, { op: "inspect", observation }, { op: "inspect-conventions", observation }];
});
const outputs = {};
if (values.native) {
  const process = spawnSync(resolve(values.native), [], {
    input: requests.map(req => JSON.stringify(req)).join("\n") + "\n",
    encoding: "utf8", maxBuffer: 128 * 1024 * 1024,
  });
  if (process.error) throw process.error;
  if (process.status !== 0) throw Error("Native CLI failed: " + process.stderr);
  outputs.native = process.stdout.trim().split("\n").map(line => JSON.parse(line));
}
if (values.wasm) {
  const path = resolve(values.wasm);
  const { loadEngine } = await import(pathToFileURL(resolve(dirname(path), "loader.mjs")));
  const engine = await loadEngine(await readFile(path));
  outputs.wasm = [];
  for (const request of requests) {
    try { outputs.wasm.push(await engine.decide(request)); }
    catch (error) { outputs.wasm.push({ error: error.message }); }
  }
}
for (const responses of Object.values(outputs)) {
  if (responses.length !== requests.length) throw Error("Engine returned wrong number of responses.");
}

function compare(name, expected, actual, required = true) {
  const matched = { action: 0, reason: 0, beliefs: 0, chopMoved: 0, all: 0 };
  const compared = { action:0, reason:0, beliefs:0, chopMoved:0 };
  for (const [index, { id }] of rows.entries()) {
    const want = expected[index], got = actual[index];
    // Upstream Sieve policies return an action without the Finesse H-Group reason callback.
    const fields = ["action", "beliefs", "chopMoved"];
    if (want.reason !== undefined || !rows[index].observation.convention ||
        rows[index].observation.convention === "HGroup") fields.push("reason");
    const different = fields.filter(field => {
      compared[field]++;
      if (!isDeepStrictEqual(want[field], got[field])) return true;
      matched[field]++;
      return false;
    });
    if (want.error || got.error) different.push("error");
    if (!different.length) { matched.all++; continue; }
    if (required) process.exitCode = 1;
    const first = different[0];
    const diff = first === "beliefs" ? {
      want: want.beliefs?.find((row, i) => !isDeepStrictEqual(row, got.beliefs?.[i])),
      got: got.beliefs?.find((row, i) => !isDeepStrictEqual(row, want.beliefs?.[i])),
    } : { want: want[first], got: got[first] };
    console.error(JSON.stringify({ pair: name, id, different, first, ...diff, error: got.error }));
  }
  console.error(JSON.stringify({ pair: name, observations: rows.length, compared, matched }));
}

function replies(list) {
  return rows.map((_, i) => {
    const [decision, inspection, conventions] = values.combined ? [list[i],list[i],list[i]] : list.slice(3*i, 3*i+3);
    const error = decision.error ?? inspection.error ?? conventions.error ?? (
      !decision.action || typeof decision.reason !== "string" || !Array.isArray(inspection.beliefs) || !Array.isArray(conventions.chopMoved)
        ? "Malformed engine response" : undefined);
    return { ...decision, beliefs: inspection.beliefs, chopMoved: conventions.chopMoved, error };
  });
}
const expected = rows.map(row => row.expected);
for (const [name, list] of Object.entries(outputs)) compare("JS/" + name, expected, replies(list), !values.equivalence);
if (outputs.native && outputs.wasm) compare("native/wasm", replies(outputs.native), replies(outputs.wasm));
