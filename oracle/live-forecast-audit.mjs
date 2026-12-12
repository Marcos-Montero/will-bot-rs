// SPDX-License-Identifier: GPL-3.0-only
// Compare fallback and winning strategy at synthetic seed 122507 against the original Node worker.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';
import { resolveVariant } from './reference/finesse-variants.js';

const {values} = parseArgs({options:{upstream:{type:'string'},native:{type:'string'},wasm:{type:'string'},exhaustive:{type:'boolean'}}});
const fixture=JSON.parse(readFileSync(new URL('./fixtures/forecast-122507-t61.json',import.meta.url),'utf8'));
const refRoot=fileURLToPath(new URL('./reference/',import.meta.url));
function observation(turn) {
  const end=fixture.events.findIndex(e=>e.type==='turn' && e.num===turn);
  assert.notEqual(end,-1);
  return {...fixture,events:fixture.events.slice(0,end+1)};
}

async function probe({directory,turn,budget,engine,monteCarlo=true}) {
  const load=p=>import(pathToFileURL(join(directory,'src',p)));
  const {State}=await load('basics/State.js');
  const {default:HGroup}=await load('conventions/h-group.js');
  const {globalModify}=await load('tools/util.js');
  const {default:logger}=await load('tools/logger.js');
  const {solve_game}=await load('conventions/shared/endgame.js');
  const {find_all_clues,find_all_discards}=await load('conventions/h-group/take-action.js');
  const obs=observation(turn), variant=resolveVariant(obs.variant), names=['Seat 1','Seat 2'];
  logger.setLevel(logger.LEVELS.ERROR);
  logger.off();
  function replay() {
    globalModify({variant,playerNames:names,cache:new Map()});
    const state=new State(names,obs.seat,variant,{endgameBudgetMs:budget===0?-1:budget});
    let game=new HGroup(state,false,undefined,obs.level);
    game.catchup=true;
    for(const event of structuredClone(obs.events)) game=game.handle_action(event);
    return game;
  }
  const game=replay();
  let reason;
  const action=monteCarlo ? await game.take_action(r=>{reason=r;}) : undefined;
  const view=replay();
  const votes=new Map();
  if (budget===30000) {
    const prefix='endgame winnable! found actions ';
    logger.highlight=(_colour,message)=>{
      if (typeof message==='string' && message.startsWith(prefix)) {
        const outcome=message.slice(prefix.length);
        votes.set(outcome,(votes.get(outcome)??0)+1);
      }
    };
  }
  const start=performance.now();
  let solver;
  try {
    const {action,winrate}=solve_game(view,obs.seat,find_all_clues,find_all_discards,monteCarlo);
    solver={action,winrate:{numerator:winrate.numerator,denominator:winrate.denominator}};
  } catch(e) { solver={error:e.message}; }
  solver.ms=Math.round(performance.now()-start);
  return {turn,budget,engine,action,reason,solver,...(votes.size>0 && {representativeVotes:Object.fromEntries(votes)})};
}

if(process.env.WILL_FORECAST_PROBE) {
  console.log(JSON.stringify(await probe(JSON.parse(process.env.WILL_FORECAST_PROBE))));
} else {
  assert.ok(values.upstream && values.native && values.wasm,'Pass --upstream CHECKOUT --native BIN --wasm FILE.');
  const revision='7fe96649b09476ed6f5b8f5bd53004ced3b3b396';
  const upstream=mkdtempSync(join(tmpdir(),'will-live-deadline-'));
  try {
    const tar=execFileSync('git',['-C',resolve(values.upstream),'archive',revision,'package.json','src'],{maxBuffer:8*1024*1024});
    execFileSync('tar',['-x','-C',upstream],{input:tar});
    // The observation supplies the suit descriptor. Avoid both import-time network requests.
    const variantFile=join(upstream,'src/variants.js');
    const source=readFileSync(variantFile,'utf8');
    const begin=source.indexOf('const variants_promise ='), end=source.indexOf('export async function getVariant',begin);
    assert.ok(begin>=0 && end>begin);
    writeFileSync(variantFile,source.slice(0,begin)+'const variants_promise=Promise.resolve([]), colours_promise=Promise.resolve([]);\n'+source.slice(end));
    // Upstream hard-codes 30 s. Scale its clock for nonstandard budgets only.
    // The original worker inherits the same preloader from the parent Node process.
    const clock=join(upstream,'clock.mjs');
    writeFileSync(clock,`const b=JSON.parse(process.env.WILL_FORECAST_PROBE).budget;
if(b===0){let ticks=0;Date.now=()=>ticks+=60000;}
else if(b!==30000){const t=performance.now();Date.now=()=>Math.floor((performance.now()-t)*30000/b);}`);
    const wasmFile=resolve(values.wasm);
    const {loadEngine}=await import(pathToFileURL(join(dirname(wasmFile),'loader.mjs')));
    const wasm=(await loadEngine(readFileSync(wasmFile))).decide;
    const native=request=>JSON.parse(execFileSync(resolve(values.native),{input:JSON.stringify(request)+'\n',encoding:'utf8'}));
    for(const turn of [59,61]) for(const budget of [0,100,30000]) {
      const results=[];
      for(const [engine,directory] of [['upstream',upstream],['finesse-js',refRoot]]) {
        const isolatedProbe=monteCarlo=>{
          const searchBudget=monteCarlo ? budget : 120000;
          const preload=engine==='upstream' && searchBudget!==30000 ? ['--import',clock]:[];
          const settings={turn,budget:searchBudget,engine,directory,monteCarlo};
          const stdout=execFileSync(process.execPath,[...preload,fileURLToPath(import.meta.url)],{encoding:'utf8',
            env:{...process.env,WILL_FORECAST_PROBE:JSON.stringify(settings)}});
          return JSON.parse(stdout.trim());
        };
        const result=isolatedProbe(true);
        if (values.exhaustive && budget===30000) result.exhaustive={...isolatedProbe(false).solver,budget:120000};
        results.push(result);
      }
      for(const [engine,run] of Object.entries({native,wasm})) {
        const request={observation:observation(turn),endgameBudgetMs:budget};
        const {action,reason}=run({...request,op:'decide'});
        function solve(monteCarlo) {
          const start=performance.now();
          const endgameBudgetMs=monteCarlo ? budget : 120000;
          const {solved,action,winrate}=run({...request,endgameBudgetMs,op:'solve-endgame',monteCarlo});
          return {...(solved?{action,winrate}:{solved:false}),ms:Math.round(performance.now()-start)};
        }
        results.push({turn,budget,engine,action,reason,solver:solve(true),
          ...(values.exhaustive && budget===30000 && {exhaustive:{...solve(false),budget:120000}})});
      }
      for(const result of results) console.log(JSON.stringify(result));
      // Physical execution speed may change which engines meet the 100 ms limit.
      if(budget===100) continue;
      for(const result of results) {
        assert.deepEqual(result.action,results[0].action);
        if(budget===30000) {
          const modes=values.exhaustive ? ['solver','exhaustive'] : ['solver'];
          for (const mode of modes) {
            assert.deepEqual(result[mode].action,results[0].solver.action);
            assert.deepEqual(result[mode].winrate,{numerator:1,denominator:1});
          }
        }
      }
    }
  } finally { rmSync(upstream,{recursive:true,force:true}); }
}
