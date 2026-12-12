// SPDX-License-Identifier: GPL-3.0-only
// Exercise the public native and WASM observation boundary on complete JS trajectories.
import assert from "node:assert/strict";
import { seededDeck } from "../oracle/table.mjs";
import { spawnSync } from "node:child_process";
import { readFile } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";

const { values } = parseArgs({
  options: {
    input: { type: "string", multiple: true },
    native: { type: "string" },
    wasm: { type: "string" },
  },
});
if (!values.input?.length || !values.native || !values.wasm) {
  throw Error(
    "Use --native BINARY --wasm FILE --input JS-TURNS.ndjson [--input ...]",
  );
}
const native = resolve(values.native);
const wasmPath = resolve(values.wasm);
const { loadEngine } = await import(
  pathToFileURL(join(dirname(wasmPath), "loader.mjs"))
);
const wasm = await loadEngine(await readFile(wasmPath));

function runBoth(requests) {
  const local = spawnSync(native, [], {
    input: requests.map((q) => JSON.stringify(q)).join("\n") + "\n",
    encoding: "utf8",
    maxBuffer: 128 * 1024 * 1024,
  });
  if (local.error || local.status !== 0)
    throw local.error ?? Error(local.stderr);
  const responses = local.stdout
    .trim()
    .split("\n")
    .map((line) => JSON.parse(line));
  assert.equal(responses.length, requests.length);
  for (const [i, request] of requests.entries()) {
    let portable;
    try {
      portable = wasm.decide(request);
    } catch (error) {
      portable = { error: error.message };
    }
    assert.deepEqual(
      portable,
      responses[i],
      request.op + " on " + request.observation.seat,
    );
  }
  return responses;
}

for (const path of values.input) {
  const rows = (await readFile(path, "utf8"))
    .trim()
    .split("\n")
    .map((line) => JSON.parse(line));
  assert.ok(rows.length > 0);
  const deckLength = seededDeck(rows[0].observation.variant, 0).length;
  const cases = rows.flatMap(({ observation }) =>
    [11, 23].map((seed) => ({ op: "sample", observation, seed })),
  );
  const samples = runBoth(cases);
  const requests = [];
  let hiddenAlternatives = 0,
    differentFutures = 0;
  let previousDraws = 0;
  const seats = new Set();
  for (const [i, { id, observation }] of rows.entries()) {
    const { events, seat } = observation;
    seats.add(seat);
    const draws = events.filter((e) => e.type === "draw");
    assert.ok(draws.length >= previousDraws, id);
    previousDraws = draws.length;
    const decks = [samples[2 * i].deck, samples[2 * i + 1].deck];
    const removed = new Set(
      events
        .filter((e) => e.type === "play" || e.type === "discard")
        .map((e) => e.order),
    );
    const own = draws.filter(
      (e) => e.playerIndex === seat && !removed.has(e.order),
    );
    if (
      own.some(
        (e) =>
          JSON.stringify(decks[0][e.order]) !==
          JSON.stringify(decks[1][e.order]),
      )
    )
      hiddenAlternatives++;
    if (
      JSON.stringify(decks[0].slice(draws.length)) !==
      JSON.stringify(decks[1].slice(draws.length))
    )
      differentFutures++;
    for (const deck of decks) {
      assert.equal(
        deck.length,
        deckLength,
        id,
      );
      for (const [n, draw] of draws.entries()) {
        assert.equal(draw.order, n, id);
        const expected =
          draw.playerIndex === seat ? { suitIndex: -1, rank: -1 } : deck[n];
        assert.deepEqual(
          { suitIndex: draw.suitIndex, rank: draw.rank },
          expected,
          id,
        );
      }
    }
    const clean = { op: "analyze", observation, endgameBudgetMs: 0 };
    requests.push(
      clean,
      { ...clean, deck: decks[0] },
      { ...clean, deck: decks[1] },
    );
    const contaminated = structuredClone(observation);
    const draw = contaminated.events.find(
      (e) => e.type === "draw" && e.playerIndex === seat,
    );
    Object.assign(draw, decks[0][draw.order]);
    requests.push({ ...clean, observation: contaminated });
    assert.ok(own.length > 0);
  }
  const results = runBoth(requests);
  for (const [i, { id }] of rows.entries()) {
    const [normal, first, second, contaminated] = results.slice(
      4 * i,
      4 * i + 4,
    );
    assert.ok(
      normal.action && normal.reason && Array.isArray(normal.beliefs),
      id,
    );
    assert.deepEqual(first, normal, id);
    assert.deepEqual(second, normal, id);
    assert.match(contaminated.error, /observer.s draw must be hidden/, id);
  }
  assert.equal(seats.size, rows[0].observation.playerCount);
  assert.ok(hiddenAlternatives > 0 && differentFutures > 0);
  console.log(
    JSON.stringify({
      game: rows[0].id.replace(/-t0$/, ""),
      turns: rows.length,
      seats: seats.size,
      sampledHiddenHandsDiffer: hiddenAlternatives,
      sampledFuturesDiffer: differentFutures,
      contaminatedDrawsRejected: rows.length,
    }),
  );
}
