// SPDX-License-Identifier: GPL-3.0-only
// Observe the reference's fix list in its actual receiver/hand/clue order.
import { readFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { registerHooks } from 'node:module';
import { dirname, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { parseArgs, isDeepStrictEqual } from 'node:util';
import { Table,seededDeck } from './table.mjs';

const { values } = parseArgs({options:{
  input:{type:'string'}, native:{type:'string'}, wasm:{type:'string'}, dump:{type:'boolean'}, decisions:{type:'boolean'},
}});
const fixURL = new URL('./reference/src/conventions/h-group/clue-finder/fix-clues.js',import.meta.url).href;
registerHooks({ load(url,ctx,next) {
  const result = next(url,ctx);
  if (url !== fixURL) return result;
  const src = String(result.source), marker = 'fix_clues[target].push({ ...clue, trash, result, urgent: seems_playable });';
  const sections = src.split(marker);
  if (sections.length !== 3) throw Error('Expected both upstream fix routes');
  const annotate = direct => 'fix_clues[target].push({ ...clue, order, direct:' + direct + ', trash, result, urgent:seems_playable });';
  return {...result,source:sections[0]+annotate(false)+sections[1]+annotate(true)+sections[2]};
}});
const { replay, reference:decision } = await import('./reference.mjs');
const { find_clues } = await import('./reference/src/conventions/h-group/clue-finder/clue-finder.js');
const { find_clue_value } = await import('./reference/src/conventions/h-group/action-helper.js');
function reference(obs) {
  const game=replay(obs);
  const fixes=find_clues(game).fix_clues;
  const bySeat=Array.from({length:obs.playerCount-1},(_,i)=>fixes[(obs.seat+i+1)%obs.playerCount]??[]);
  return bySeat.flat().map(c=>({
    action:{type:c.type+2,target:c.target,value:c.value}, order:c.order, direct:c.direct, urgent:c.urgent,
    trash:c.trash, value:find_clue_value(c.result), bad:c.result.bad_touch.length,
  }));
}
function rowsFrom(file) { return readFileSync(file,'utf8').trim().split('\n').map(l=>JSON.parse(l)); }
// Compact action logs use permanent draw orders for plays/discards and
// seat.value for clues. The referee projects away all of the actor's draws.
function fixtures() {
  const traces = [
    ['nonurgent-direct', 382, 'base', 5, 3, 'c2.0'],
    ['urgent-fix-decision', 382, 'base', 5, 3, 'r2.1'],
    ['two-strikes-bad-touch', 48, 'rainbow', 3, 4, 'p2 r2.2 r3.5 d12 p16 r2.2 p8 r1.3 c2.1 d4 c1.4 r1.1 p3 r3.1 r3.4 d15 r3.4 r0.1 d19 r1.3 p1 d7'],
    ['indirect-urgent-fix', 523, 'base', 8, 3, 'c1.1 p7 c0.0 r1.2 c2.3 d10 d0 c2.4 r0.1 c1.1 d5 p11 c1.0 r2.1 c0.1 d1 p9 c0.1 r1.1 p18 d12 d2 c2.1 r0.1 p24 d6 p13 c1.3 p22 d14 d3 p26 c0.4 r1.1 d8 d16 d4 c2.4 r0.1 c1.0 d15 d19 c1.0 r2.1 d23 d17 d21 c0.4'],
    ['trash-cm-does-not-need-fix', 1500, 'base', 10, 4, 'r3.1 c2.3 p10 p14 r2.5 d4 c1.1 p15 c3.3 p18 d9 p19 d0 r0.4 r0.2 p13 p23 c0.4 d11 p24 p1 r2.1 d26 p27 c3.0 r3.3 p29 p22 d2 d5 c3.2 r2.2'],
    ['bluff-rewind-duplicate-fix', 1400, 'base', 11, 3, 'r2.1 r2.4 r1.5 c1.4 p9 p12 r1.2 d7 p13 c2.0 p17 p14 d0 c0.0 p11 c1.1'],
    ['discarded-bluff-avoids-spurious-fix', 1500, 'base', 14, 4, 'r3.1 c2.3 p10 r1.1 p3 r2.5 c3.1 p15 c3.1 d6 r3.3 p18 r1.5 p19 r3.5 p13 d0 r0.4 d9 c0.4 p23 d21 p24 d14 c3.0 p26 r3.4 d28 r2.4 p29 d27 p22 p1 c3.2 d32 p20'],
    ['unneeded-fix', 380, 'rainbow', 5, 3, 'c1.0 d5']
  ];
  return traces.map(([id,seed,variant,level,n,moves])=>{
    const table=new Table(variant,level,n,n===3?5:4,seededDeck(variant,seed));
    for (const token of moves.split(' ')) {
      const kind=token[0], [target,value]=token.slice(1).split('.').map(Number);
      table.move({type:{p:0,d:1,c:2,r:3}[kind],target,value});
    }
    return {id,observation:table.observe()};
  });
}
const rows=values.input?rowsFrom(values.input):fixtures();
if (!values.native&&!values.wasm&&!values.dump) throw Error('Provide --native path, --wasm path, or --dump');
const requests=rows.map(({observation})=>({op:'inspect-fixes',observation}));
const namedDecisions = {
  'urgent-fix-decision': 'fix',
  'bluff-rewind-duplicate-fix': 'fix',
  'discarded-bluff-avoids-spurious-fix': 'finesse-play',
};
const decisionRows = values.decisions ? rows : rows.filter(r => r.id in namedDecisions);
for (const row of decisionRows) requests.push(row.observation);
const outputs={};
if(values.native){
  const res=spawnSync(resolve(values.native),[],{encoding:'utf8',input:requests.map(r=>JSON.stringify(r)).join('\n')+'\n',maxBuffer:128*1024*1024});
  if(res.error||res.status!==0) throw res.error??Error(res.stderr);
  outputs.native=res.stdout.trim().split('\n').map(l=>JSON.parse(l));
}
if(values.wasm){
  const path=resolve(values.wasm);
  const {loadEngine}=await import(pathToFileURL(resolve(dirname(path),'loader.mjs')));
  const wasm=await loadEngine(readFileSync(path));
  outputs.wasm=[]; for(const req of requests)outputs.wasm.push(await wasm.decide(req));
}
const totals={positions:rows.length,withFix:0,direct:0,indirect:0,urgent:0,trash:0,bad:0,matched:{}};
for (const [i,row] of rows.entries()){
  const expected=reference(row.observation);
  if(values.dump)console.log(JSON.stringify({id:row.id,expected}));
  if(expected.length)totals.withFix++;
  for(const f of expected){totals[f.direct?'direct':'indirect']++; if(f.trash)totals.trash++; if(f.urgent)totals.urgent++; if(f.bad)totals.bad++;}
  for(const [target,v] of Object.entries(outputs)){
    if(!Array.isArray(v[i]?.fixes))throw Error('Missing fix list for '+row.id+': '+JSON.stringify(v[i]));
    const got=v[i].fixes;
    if(isDeepStrictEqual(expected,got)) totals.matched[target]=(totals.matched[target]??0)+1;
    else {process.exitCode=1; console.error(JSON.stringify({id:row.id,target,expected,got}));}
  }
}
const decisionSummary = { jsFix: 0, checked: {}, matched: {} };
const isFix = reason => reason === 'fix' || reason === 'trash-fix';
for (const [i,row] of decisionRows.entries()) {
  const { action, reason } = await decision(row.observation);
  if (row.id in namedDecisions && reason !== namedDecisions[row.id]) throw Error('Unexpected JS branch for ' + row.id);
  if (isFix(reason)) decisionSummary.jsFix++;
  for (const [target,results] of Object.entries(outputs)) {
    const actual = results[rows.length + i];
    if (!actual?.action) throw Error('Missing decision for ' + row.id);
    if (!(row.id in namedDecisions) && !isFix(reason) && !isFix(actual.reason)) continue;
    decisionSummary.checked[target] = (decisionSummary.checked[target] ?? 0) + 1;
    if (isDeepStrictEqual(actual,{ action, reason })) {
      decisionSummary.matched[target] = (decisionSummary.matched[target] ?? 0) + 1;
    } else {
      process.exitCode = 1;
      console.error(JSON.stringify({ id:row.id, target, decision:{action,reason}, actual }));
    }
  }
}
totals.decisions = decisionSummary;
if(!values.input && !(totals.direct && totals.indirect && totals.bad && totals.trash && totals.urgent && totals.withFix < totals.positions)) {
  throw Error('A named JS fixture no longer exercises its convention');
}
console.error(JSON.stringify(totals));
