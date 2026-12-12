// SPDX-License-Identifier: GPL-3.0-only
// Exercise the public native and WASM observation boundary on complete JS trajectories.
import assert from "node:assert/strict";
import { seededDeck, Table } from "../oracle/table.mjs";
import { spawnSync } from "node:child_process";
import { readFile } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";

const { values } = parseArgs({
  options: {
    input: { type: "string", multiple: true },
    "final-round": { type: "boolean" },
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

function checkFinalRound(rows) {
  const opening = rows[0].observation;
  const seed = Number(/-s(\d+)-t0$/.exec(rows[0].id)?.[1]);
  assert.ok(Number.isInteger(seed), "The first row must identify the physical deck seed");
  const {variant, level, playerCount, handSize, convention} = opening;
  const deck = seededDeck(variant, seed);
  const table = new Table(variant, level, playerCount, handSize, deck);
  const requests = [];
  let finalTurns = 0;
  for (const {id, observation, expected} of rows) {
    assert.deepEqual(table.observe().events, observation.events, id);
    if (table.remainingTurns !== undefined) {
      finalTurns++;
      for (let seat = 0; seat < playerCount; seat++) {
        const perspective = {...table.observe(seat), convention};
        const simulate = {op:"simulate", observation:perspective, deck, endgameBudgetMs:0};
        const leaked = structuredClone(perspective);
        const draw = leaked.events.find(event => event.type === "draw" && event.playerIndex === seat);
        Object.assign(draw, deck[draw.order]);
        requests.push(simulate, {...simulate, firstAction:expected.action}, {...simulate, observation:leaked});
      }
    }
    table.move(expected.action);
  }
  assert.ok(table.remainingTurns === 0 || table.strikes === 3 || table.stacks.every(rank => rank === 5),
    "Incomplete trajectory: " + rows.at(-1).id);
  const score = table.stacks.reduce((sum, rank) => sum + rank, 0);
  const results = requests.length ? runBoth(requests) : [];
  for (let i = 0; i < results.length; i += 3) {
    assert.equal(results[i].score, score);
    assert.equal(results[i + 1].score, score);
    assert.match(results[i + 2].error, /observer.s draw must be hidden/);
  }
  return {game:rows[0].id.replace(/-t0$/, ""), score, finalTurns,
    projections:requests.length / 3, requestsPerTarget:requests.length};
}

for (const path of values.input) {
  const rows = (await readFile(path, "utf8"))
    .trim()
    .split("\n")
    .map((line) => JSON.parse(line));
  assert.ok(rows.length > 0);
  if (values["final-round"]) {
    console.log(JSON.stringify(checkFinalRound(rows)));
    continue;
  }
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
