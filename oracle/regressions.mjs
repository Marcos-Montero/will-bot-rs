// SPDX-License-Identifier: GPL-3.0-only
// Regression assertions ported from named, synthetic convention cases. The
// unfiltered compare runner measures every field independently of these assertions.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFile } from "node:fs/promises";
import { dirname, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { conventionCases } from "./upstream-cases.mjs";
import { blueFour, cases, upstreamFocusCases } from "./cases.mjs";
import { reference } from "./reference.mjs";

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
  for (const {label, observation, focus} of upstreamFocusCases()) {
    const row = run({op:"inspect",observation}).beliefs.find(row => row.order === focus);
    assert.equal(row.inferred, 1, name+" "+label);
  }
  const decision = run(blueFour);
  assert.deepEqual(decision, {action:{type:0,target:34},reason:"priority-play"}, name+" blue-four");
  for await (const {observation, expected} of cases({matrix:true,filter:"base-3p-4c-h1-",turns:1})) {
    assert.deepEqual(run(observation), { action: expected.action, reason: expected.reason }, name+" forward finesse");
    assert.deepEqual(run({op:"inspect",observation}).beliefs, expected.beliefs, name+" forward finesse");
  }
  console.log(name + " passed named upstream and local regressions");
}
