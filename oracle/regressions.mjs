// SPDX-License-Identifier: GPL-3.0-only
// Regression assertions ported from named, synthetic convention cases. The
// unfiltered compare runner measures every field independently of these assertions.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFile } from "node:fs/promises";
import { dirname, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { conventionCases, lowTokenSafety, trashPushViews } from "./upstream-cases.mjs";
import { blueFour, cases, upstreamFocusCases } from "./cases.mjs";
import { reference, replay } from "./reference.mjs";
import { clue_safe } from "./reference/src/conventions/h-group/clue-finder/clue-safe.js";

const { values } = parseArgs({options:{native:{type:"string"},wasm:{type:"string"}}});
if (!values.native && !values.wasm) throw Error("Specify --native PATH or --wasm PATH.");
const engines = [];
if (values.native) engines.push(["native", request => {
  const result = spawnSync(resolve(values.native), [], {input: JSON.stringify(request) + "\n", encoding:"utf8"});
  if (result.error) throw result.error;
  assert.equal(result.status, 0, result.stderr);
  return JSON.parse(result.stdout);
}]);
if (values.wasm) {
  const path = resolve(values.wasm);
  const { loadEngine } = await import(pathToFileURL(resolve(dirname(path),"loader.mjs")));
  const engine = await loadEngine(await readFile(path));
  engines.push(["wasm", request => engine.decide(request)]);
}

for (const [name, run] of engines) {
  for (const { label, observation, order, inference } of conventionCases()) {
    const expected = await reference(observation);
    if (order !== undefined) {
      assert.deepEqual(run({op:"inspect-conventions",observation}).chopMoved, expected.chopMoved, name+" "+label);
    }
    if (inference) {
      const row = run({op:"inspect",observation}).beliefs.find(row => row.order === inference[0]);
      assert.equal(row.inferred, inference[1], name+" "+label);
    }
    if (label.includes("known-bluff")) {
      assert.deepEqual(run(observation), {action: expected.action, reason: expected.reason}, name+" "+label);
    }
  }
  for (const {observation, order, mask} of trashPushViews()) {
    const js = replay(observation);
    assert.equal(js.common.thoughts[order].status, "finessed");
    assert.equal(js.me.thoughts[order].inferred.value, mask);
    const card = run({op:"inspect",observation}).beliefs.find(b => b.order === order);
    assert.equal(card.inferred, mask, name + " H14 trash push seat " + observation.seat);
  }
  for (const {label, observation, focus} of upstreamFocusCases()) {
    const row = run({op:"inspect",observation}).beliefs.find(row => row.order === focus);
    assert.equal(row.inferred, 1, name+" "+label);
  }
  const decision = run(blueFour);
  assert.deepEqual(decision, {action:{type:0,target:34},reason:"priority-play"}, name+" blue-four");
  const incident = await reference(blueFour);
  assert.deepEqual(run({op:"inspect",observation:blueFour}).beliefs, incident.beliefs, name+" blue-four beliefs");
  // These seeded openings exercise forward finesses (H1), a chop save while
  // finessed (H5), a visible connector followed by a self-finesse (H2), and
  // a rainbow intermediate bluff versus an ordinary layered finesse.
  for (const [filter, turns] of [
    ["base-3p-4c-h1-", 2], ["base-3p-4c-h5-", 2], ["base-5p-4c-h2-", 2],
    ["rainbow-4p-4c-h13-", 4], ["rainbow-5p-4c-h11-", 2], ["base-4p-4c-h14-", 4],
  ]) {
    for await (const {id, observation, expected} of cases({matrix:true, filter, turns})) {
      assert.deepEqual(run(observation), {action: expected.action, reason: expected.reason}, name + " " + id);
      assert.deepEqual(run({op:"inspect",observation}).beliefs, expected.beliefs, name + " " + id);
    }
  }
  // The target of a rank clue can rule out a self-bluff when they see
  // a truthful two-card finesse, even though it takes more blind plays.
  // At turn 15 an intermediate 3 bluff makes the same action legal in H13.
  for (const [level, turns] of [[11, [7, 9, 11, 15]], [13, [15]]]) {
    for await (const {id, observation, expected} of cases({
      matrix: true, filter: "base-2p-5c-h" + level + "-", turns: 16,
    })) {
      if (!turns.includes(Number(id.split("-t").at(-1)))) continue;
      assert.deepEqual(run(observation), {action: expected.action, reason: expected.reason}, name + " " + id);
      assert.deepEqual(run({op:"inspect",observation}).beliefs, expected.beliefs, name + " " + id);
    }
  }
  // Check a bluff which needs a second, previously clued connector. Its
  // public reveal refines the focus and the later prompt in each seat's view.
  const checkpoints = new Set([36, 39, 42, 43, 45, 50, 53]);
  for await (const {id, observation, expected} of cases({
    matrix: true, filter: "rainbow-3p-4c-h11-", turns: 54,
  })) {
    const turn = Number(id.split("-t").at(-1));
    if (!checkpoints.has(turn)) continue;
    assert.deepEqual(run(observation), {action: expected.action, reason: expected.reason}, name + " " + id);
    assert.deepEqual(run({op:"inspect",observation}).beliefs, expected.beliefs, name + " " + id);
    assert.deepEqual(run({op:"inspect-conventions",observation}).chopMoved, expected.chopMoved, name + " " + id);
  }
  // At turn 35 the newly inferred purple 1 is playable, but its literal
  // identity is still unknown. It cannot replace the save of the partner's 5.
  // At turn 38 a real red 4 save also allows the green 2 -> 3 -> 4 reading.
  // The red clue distinguishes it, so it wins over a rank 4 clue.
  for (const [prefix, turn, action, reason] of [
    ["rainbow-3p-5c-h7-s1401", 35, {type:3,target:1,value:5}, "save"],
    ["rainbow-5p-4c-h7-s1601", 38, {type:2,target:4,value:0}, "generation-save"],
  ]) {
    let checked = false;
    for await (const row of cases({matrix:true, filter:prefix, turns:turn + 1})) {
      if (row.id !== prefix + "-t" + turn) continue;
      assert.deepEqual({action:row.expected.action, reason:row.expected.reason}, {action,reason}, "JS " + row.id);
      assert.deepEqual(run(row.observation), {action,reason}, name + " " + row.id);
      checked = true;
    }
    assert.ok(checked, prefix + "-t" + turn);
  }
  for (const level of [5, 11]) {
    const observation = lowTokenSafety(level);
    const game = replay(observation);
    for (const [target, type, value, safe, discard] of [[1,1,3,false,6],[2,0,1,true,5],[2,1,3,true,5]]) {
      const expected = clue_safe(game, game.me, {target, type, value});
      assert.deepEqual(expected, {safe, discard}, "reference low-token safety H" + level);
      assert.deepEqual(run({op: "inspect-clue-safety", observation, target, clue:{type, value}}),
        expected, name + " low-token safety H" + level);
    }
  }
  console.log(name + " passed named upstream and local regressions");
}
