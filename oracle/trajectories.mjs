// SPDX-License-Identifier: GPL-3.0-only
// Store only the physical moves that lead to each test observation. Expected
// decisions and private notes are always recomputed by the pinned JS oracle.
import assert from "node:assert/strict";
import { createReadStream, readFileSync } from "node:fs";
import { createInterface } from "node:readline";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { Table, seededDeck } from "./table.mjs";
import { sizes } from "./cases.mjs";

const filename = new URL("./fixtures/seeded-trajectories.ndjson", import.meta.url);

function tableFor(id) {
  const match = /^(base|rainbow)-(\d+)p-(\d+)c-h(\d+)-s(\d+)$/.exec(id);
  assert.ok(match, "Unknown seeded table " + id);
  const [, variant, players, handSize, level, seed] = match;
  return new Table(variant, +level, +players, +handSize, seededDeck(variant, +seed));
}

function originalSeed(id) {
  const table = tableFor(id);
  const index = sizes.findIndex(([count, size]) => count === table.playerCount && size === table.handSize);
  assert.notEqual(index, -1, "Unsupported table " + id);
  return Number(id.split("-s").at(-1)) - index * 100 - Number(table.variant === "rainbow");
}

export function recordedTables(seed, filter = "") {
  return readFileSync(filename, "utf8").trim().split("\n").map(line => JSON.parse(line))
    .filter(trace => originalSeed(trace.id) === seed && trace.id.includes(filter));
}

export function* replayTable({ id, actions }, turns = Infinity) {
  const table = tableFor(id);
  for (let turn = 0; turn <= actions.length && turn < turns; turn++) {
    yield { id: id + "-t" + turn, observation: table.observe() };
    if (turn < actions.length) {
      const [type, target, value] = actions[turn];
      table.move({ type, target, value });
    }
  }
}

async function record(paths) {
  const games = new Map();
  for (const path of paths) {
    for await (const line of createInterface({input:createReadStream(path),crlfDelay:Infinity})) {
      if (!line.trim()) continue;
      const {id, observation} = JSON.parse(line);
      const match = /^(.*-s\d+)-t(\d+)$/.exec(id);
      if (!match) continue;
      const [,game,turn] = match;
      if (!games.has(game)) games.set(game, { table:tableFor(game), actions:[] });
      const {table, actions} = games.get(game);
      if (+turn > 0) {
        const event = observation.events[table.events.length];
        let move;
        if (event.type === "clue") move = [event.clue.type + 2, event.target, event.clue.value];
        else {
          assert.ok(event.type === "play" || event.type === "discard", id);
          move = [event.type === "play" || event.failed ? 0 : 1, event.order];
        }
        const [type, target, value] = move;
        table.move({type, target, value});
        actions.push(move);
      }
      assert.equal(table.turn, +turn, id);
      assert.deepEqual(table.observe(), observation, id);
    }
  }
  for (const id of [...games.keys()].sort()) {
    process.stdout.write(JSON.stringify({id, actions:games.get(id).actions}) + "\n");
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const { values, positionals } = parseArgs({allowPositionals:true, options:{
    record:{type:"boolean"}, seed:{type:"string", default:"1200"}, filter:{type:"string", default:""},
    turns:{type:"string", default:"150"},
  }});
  if (values.record) {
    if (!positionals.length) throw Error("--record requires JS-oracle NDJSON inputs");
    await record(positionals);
  } else {
    const traces = recordedTables(Number(values.seed), values.filter);
    if (!traces.length) throw Error("No matching recorded tables");
    for (const trace of traces) for (const row of replayTable(trace, Number(values.turns))) {
      process.stdout.write(JSON.stringify(row) + "\n");
    }
  }
}
