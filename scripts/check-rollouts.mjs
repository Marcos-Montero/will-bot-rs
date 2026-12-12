// SPDX-License-Identifier: GPL-3.0-only
// Exercise both compiled interfaces with identical compatible physical deals.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFile } from "node:fs/promises";
import { resolve, dirname } from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { cases } from "../oracle/cases.mjs";
const {values}=parseArgs({options:{
  native:{type:"string",default:"target/release/will-bot"},
  wasm:{type:"string",default:"dist/will_bot_rs_bg.wasm"},
}});
const wasmPath=resolve(values.wasm);
const {loadEngine}=await import(pathToFileURL(resolve(dirname(wasmPath),"loader.mjs")));
const wasm=await loadEngine(await readFile(wasmPath));
function runBoth(input) {
  const cmd=spawnSync(resolve(values.native),[],{input:JSON.stringify(input)+"\n",encoding:"utf8"});
  if(cmd.error)throw cmd.error;
  assert.equal(cmd.status,0,cmd.stderr);
  const local=JSON.parse(cmd.stdout);
  assert.equal(local.error,undefined);
  assert.deepEqual(wasm.decide(input),local,"Native/WASM disagreement in "+input.op);
  return local;
}
for(const [filter,seed] of [["base-2p-5c-h1-",1200],["rainbow-3p-4c-h5-",1301],["last-winning-play",231]]) {
  for await (const {id,observation} of cases({matrix:true,filter,turns:1})) {
    const {actions}=runBoth({op:"candidates",observation});
    assert.ok(actions.length);
    const {deck}=runBoth({op:"sample",observation,seed});
    assert.equal(deck.length,observation.variant==="rainbow"?60:50);
    const alternative=actions.find(a=>a.type!==actions[0].type)??actions[1];
    const starts=[undefined,actions[0],alternative].filter((a,i)=>i===0||a!==undefined);
    // A real 100 ms deadline can fire on different nodes across platforms.
    // Compare complete trajectories with deterministic fallback and also exercise
    // the production deadline in the short, already determined final round.
    const scores=starts.map(firstAction=>runBoth({op:"simulate",observation,deck,firstAction,endgameBudgetMs:0}).score);
    if (filter === "last-winning-play") {
      for (const firstAction of starts) runBoth({op:"simulate",observation,deck,firstAction});
    }
    assert.ok(scores.every(score=>Number.isInteger(score)&&score>=0&&score<=(deck.length/2)));
    console.log(JSON.stringify({id,seed,scores}));
  }
}
