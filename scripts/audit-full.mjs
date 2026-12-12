// SPDX-License-Identifier: GPL-3.0-only
// Cache complete JS trajectories, then compare the same observations on both Rust targets.
import { createHash } from "node:crypto";
import { spawn, execFileSync } from "node:child_process";
import { createReadStream, createWriteStream } from "node:fs";
import { access, mkdir, rename, rm, writeFile } from "node:fs/promises";
import { resolve, join } from "node:path";
import { createInterface } from "node:readline";
import { pipeline } from "node:stream/promises";
import { parseArgs } from "node:util";

const { values } = parseArgs({options: {
  cache: {type:"string"}, seed: {type:"string",default:"1200"}, turns:{type:"string",default:"150"},
  native:{type:"string",default:"target/release/will-bot"}, wasm:{type:"string"},
  filter:{type:"string",default:""}, recorded:{type:"boolean"}, combined:{type:"boolean"}, budget:{type:"string"},
}});
if (!values.cache) throw Error("Supply a directory for the generated reference corpus with --cache DIR.");
const cache=resolve(values.cache);
await mkdir(cache,{recursive:true});
const reference=execFileSync("git",["rev-parse","HEAD:oracle/reference"],{encoding:"utf8"}).trim();
const harness=execFileSync("git",["hash-object","oracle/cases.mjs"],{encoding:"utf8"}).trim();
const history=values.recorded ? execFileSync("git",["hash-object","oracle/fixtures/seeded-trajectories.ndjson"],{encoding:"utf8"}).trim() : "live-game";
const native=resolve(values.native);
const wasm=values.wasm && resolve(values.wasm);

async function digest(file) {
  const hash=createHash("sha256");
  for await (const chunk of createReadStream(file)) hash.update(chunk);
  return hash.digest("hex");
}
function complete(child) {
  return new Promise((ok,fail)=>{
    child.once("error",fail);
    child.once("close",(code,signal)=>signal ? fail(Error(signal)) : ok(code));
  });
}
async function collect(filter,path) {
  try {await access(path);return;} catch (err) {if(err.code!=="ENOENT") throw err;}
  const temp=path+"."+process.pid+".partial";
  const child=spawn(process.execPath,["oracle/compare.mjs","--matrix","--turns",values.turns,"--seed",values.seed,"--filter",filter,"--dump",...(values.recorded?["--recorded"]:[]),...(values.recorded && values.budget!==undefined?["--budget",values.budget]:[])],{stdio:["ignore","pipe","inherit"]});
  try {
    const [exit]=await Promise.all([complete(child),pipeline(child.stdout,createWriteStream(temp,{flags:"wx"}))]);
    if(exit!==0) throw Error("JS reference exited "+exit+" for "+filter);
    await rename(temp,path);
  } finally {await rm(temp,{force:true});}
}
async function compare(path) {
  const child=spawn(process.execPath,["oracle/compare.mjs","--input",path,"--native",native,...(values.combined?["--combined"]:[]),...(values.budget === undefined || values.recorded ? [] : ["--budget",values.budget]),...(wasm?["--wasm",wasm]:[])],{stdio:["ignore","ignore","pipe"]});
  const exit=complete(child);
  const aggregates={}, first={};
  for await (const line of createInterface({input:child.stderr,crlfDelay:Infinity})) {
    let r;
    try {r=JSON.parse(line);} catch {console.error(line);continue;}
    if(r.matched) aggregates[r.pair]=r;
    else if(r.id && !first[r.pair]) first[r.pair]=r;
  }
  const code=await exit;
  const pairs=wasm?["JS/native","JS/wasm","native/wasm"]:["JS/native"];
  if(!pairs.every(p=>aggregates[p])) throw Error("Incomplete comparison for "+path+" (exit "+code+")");
  return {aggregates,first,matched:code===0};
}
const report={revision:execFileSync("git",["rev-parse","HEAD"],{encoding:"utf8"}).trim(),
  dirty:!!execFileSync("git",["status","--porcelain"],{encoding:"utf8"}).trim(),
  nativeSha256:await digest(native),wasmSha256:wasm?await digest(wasm):undefined,reference,harness,history,
  seed:Number(values.seed),turns:Number(values.turns),endgameBudgetMs:values.budget === undefined ? "live" : Number(values.budget),groups:[]};
for(const [p,h] of [[2,5],[3,4],[3,5],[4,4],[5,4]]) {
  for(const variant of ["base","rainbow"]) {
    const filter=variant+"-"+p+"p-"+h+"c-";
    if(!filter.includes(values.filter)) continue;
    const path=join(cache,[filter,reference,harness,history,values.recorded ? values.budget ?? "live" : "trajectory",values.seed,values.turns].join(".")+".ndjson");
    await collect(filter,path);
    const group={filter,...await compare(path)};
    report.groups.push(group);
    console.log(JSON.stringify(group));
    await writeFile(join(cache,"audit.json"),JSON.stringify(report,null,2)+"\n");
    if(!group.matched) process.exitCode=1;
  }
}
if(!report.groups.length) throw Error("No matching table configuration.");
