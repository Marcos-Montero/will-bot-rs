// SPDX-License-Identifier: GPL-3.0-only
// Replay a single measured disagreement without changing the saved oracle trajectory.
import { readFile } from "node:fs/promises";
import { spawnSync } from "node:child_process";
import { dirname, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { replay } from "./reference.mjs";
import { find_clues } from "./reference/src/conventions/h-group/clue-finder/clue-finder.js";
import { find_clue_value } from "./reference/src/conventions/h-group/action-helper.js";
import { clueToPerform } from "./reference/src/tools/util.js";

const { values } = parseArgs({options: {
  input:{type:"string"}, id:{type:"string"}, native:{type:"string",default:"target/release/will-bot"},
  wasm:{type:"string"}, budget:{type:"string",default:"100"},
}});
if (!values.input || !values.id) throw Error("Supply --input corpus.ndjson and --id exact-case-id.");
const ms = Number(values.budget);
if (!Number.isSafeInteger(ms) || ms < 0) throw Error("Invalid solver budget.");
const row = (await readFile(values.input,"utf8")).split("\n").filter(Boolean).map(line=>JSON.parse(line)).find(r=>r.id===values.id);
if(!row) throw Error("Case not found.");
const {observation} = row;
function native(input) {
  const cmd=spawnSync(resolve(values.native),[],{input:JSON.stringify(input)+"\n",encoding:"utf8"});
  if(cmd.error)throw cmd.error;
  if(cmd.status!==0)throw Error(cmd.stderr);
  const out=JSON.parse(cmd.stdout);
  if(out.error)throw Error(out.error);
  return out;
}
const targets={native};
if(values.wasm) {
  const path=resolve(values.wasm);
  const {loadEngine}=await import(pathToFileURL(resolve(dirname(path),"loader.mjs")));
  targets.wasm=(await loadEngine(await readFile(path))).decide;
}
const report={id:row.id, recorded:{action:row.expected.action,reason:row.expected.reason},trials:[]};
for(const budget of new Set([0,ms])) {
  const game=replay(observation);
  // Expire the oracle's real deadline before the first clock read. Rust
  // explicitly selects H-Group fallback for a zero budget.
  game.state.options={...game.state.options,endgameBudgetMs:budget===0?-1:budget};
  let reason;
  const start=performance.now();
  const action=await game.take_action(r=>{reason=r;});
  const trial={endgameBudgetMs:budget,js:{action,reason,elapsedMs:performance.now()-start}};
  for(const [name,run] of Object.entries(targets)) {
    const now=performance.now();
    trial[name]={...run({op:"decide",observation,endgameBudgetMs:budget}),elapsedMs:performance.now()-now};
  }
  report.trials.push(trial);
}
const refs=find_clues(replay(observation));
report.jsClues=[...refs.play_clues.flat(),...refs.save_clues.filter(Boolean)].map(c=>({
  action:clueToPerform(c),value:find_clue_value(c.result),safe:c.result.safe,
  playables:c.result.playables.map(p=>p.card.order), remainder:c.result.remainder,
}));
report.rustClues=native({op:"inspect-clues",observation}).clues.filter(c=>c.play||c.save).map(c=>({
  action:c.action,value:c.value,safe:c.safe,deferred:c.defer,
}));
process.stdout.write(JSON.stringify(report,null,2)+"\n");
