// SPDX-License-Identifier: GPL-3.0-only
// Test the InitData adapter, private replays and sampled final turns in one process per target.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { isDeepStrictEqual, parseArgs } from 'node:util';
import { inspect, reference, replay } from './reference.mjs';
import { resolveVariant } from './reference/finesse-variants.js';
import { cardTouched, colourableSuits } from './reference/src/variants.js';
import { seededDeck, Table } from './table.mjs';

const { values } = parseArgs({options: {
  native: {type:'string'}, wasm: {type:'string'}, deals: {type:'string', default:'12'},
}});
assert.ok(values.native && values.wasm, 'use --native BINARY --wasm FILE [--deals N]');
const dealCount = Number(values.deals);
assert.ok(Number.isSafeInteger(dealCount) && dealCount > 0);
const wasmPath = resolve(values.wasm);
const {loadEngine} = await import(pathToFileURL(join(dirname(wasmPath), 'loader.mjs')));
const wasm = await loadEngine(await readFile(wasmPath));
const elapsed = {};

function runBoth(requests, operation) {
  let start = performance.now();
  const run = spawnSync(resolve(values.native), [], {
    input:requests.map(q => JSON.stringify(q)).join('\n') + '\n', encoding:'utf8', maxBuffer:128*1024*1024,
  });
  assert.ifError(run.error);
  assert.equal(run.status, 0, run.stderr);
  const local = run.stdout.trim().split('\n').map(l => JSON.parse(l));
  const nativeMs = performance.now() - start;
  start = performance.now();
  const web = requests.map(q => {
    try { return wasm.decide(q); } catch (e) { return {error:e.message}; }
  });
  elapsed[operation] = {requests:requests.length, nativeMs:Math.round(nativeMs), wasmMs:Math.round(performance.now()-start)};
  assert.equal(local.length, requests.length);
  for (const [i,repl] of local.entries()) {
    assert.ok(!repl.error, JSON.stringify({i, operation, error:repl.error}));
    assert.deepEqual(web[i], repl, operation + ' native/WASM request ' + i);
  }
  return local;
}

const handSizes = [0,0,5,5,4,4,3];
const compound = {name:'Composite', suits:['Red','Frost White','Pale Muddy','Jet Black','Deep Dark Prism','Blue'],
  criticalRank:2};

function initData(observation, options, convention) {
  const {playerCount, handSize, seat, variant, ...rest} = observation;
  return {...rest, convention, ourPlayerIndex:seat, playerNames:Array(playerCount).fill('Seat'),
    options:{numPlayers:99, startingPlayer:77, deckPlays:true, emptyClues:true, speedrun:true,
      allOrNothing:true, detrimentalCharacters:true, variantName:variant, ...options}};
}

const checks = [];
for (let n=2; n<=6; n++) for (const delta of [-1,0,1]) {
  const size = handSizes[n]+delta;
  const variant = delta === 1 ? compound : (delta === -1 ? 'Pink (5 Suits)' : '6 Suits');
  const deck = seededDeck(variant, 7700+n*4+delta);
  const table = new Table(variant, 1, n, size, deck);
  for (const convention of n===2 ? ['HGroup','RefSieve','PlayfulSieve'] : ['HGroup','RefSieve']) {
    for (let seat=0; seat<n; seat++) {
      const o = initData(table.observe(seat), {oneLessCard:delta===-1,oneExtraCard:delta!==0}, convention);
      const game = replay(o);
      assert.equal(game.state.handSize,size);
      assert.equal(game.state.numPlayers,n);
      assert.equal(game.state.currentPlayerIndex,0);
      assert.equal(game.state.ourPlayerIndex,seat);
      checks.push({op:'inspect', observation:o, expected:inspect(game)});
      if (seat===0) {
        const {action} = await reference(o,0);
        checks.push({op:'decide', observation:o, expected:action});
      }
    }
  }
}

function clue(table) {
  const target = (table.seat+1)%table.playerCount;
  const variant = resolveVariant(table.variant);
  for (let value=0; value<colourableSuits(variant).length; value++) {
    if (table.hands[target].some(order => cardTouched(table.deck[order],variant,{type:0,value})))
      return {type:2,target,value};
  }
  for(let value=1; value<=5; value++) {
    if(table.hands[target].some(order => cardTouched(table.deck[order],variant,{type:1,value})))
      return {type:3,target,value};
  }
  throw Error('target has no legal clue');
}

// Preserve one rank 1 in hand to keep the table live while dealing through order 59.
const full = seededDeck('6 Suits', 419);
const protectedOrder = full.findIndex(id => id.rank===1);
const last = new Table('6 Suits',1,6,3,full);
while(last.nextOrder<full.length) {
  if(last.tokens===8) last.move(clue(last));
  else last.move({type:1,target:last.hands[last.seat].find(o=>o!==protectedOrder)});
}
assert.equal(last.nextOrder,60);
assert.equal(last.remainingTurns,6);
const lastSeats = Array.from({length:6},(_,seat) => last.observe(seat));
for(const [seat,o] of lastSeats.entries()) {
  const actual = replay(o).state;
  assert.equal(actual.cardOrder,59);
  assert.equal(actual.endgameTurns,6);
  assert.ok(o.events.every(e => e.type!=='draw' || e.playerIndex!==seat || (e.rank===-1 && e.suitIndex===-1)));
}
const highOrders = runBoth(lastSeats.map(observation => ({op:'sample',observation,seed:767})), 'lastOrder');
for (const [seat,{deck}] of highOrders.entries()) {
  assert.equal(deck.length,60);
  for(const e of lastSeats[seat].events) if(e.type==='draw' && e.playerIndex!==seat)
    assert.deepEqual(deck[e.order], {suitIndex:e.suitIndex,rank:e.rank});
}

for(const convention of ['HGroup','PlayfulSieve']) {
  const t = new Table('base',1,2,5,seededDeck('base',123));
  for (let seat=0; seat<2; seat++) {
    const o=initData(t.observe(seat),{},convention);
    o.events.push({type:'clue',giver:0,target:1,list:[],clue:{type:1,value:3}});
    const game=replay(o);
    assert.equal(game.state.clue_tokens,7);
    checks.push({op:'inspect',observation:o,expected:inspect(game)});
  }
}

// Re-read the same private views after switching table, observer, variant and convention.
const ordered = [...checks, ...checks.toReversed()];
const outputs = runBoth(ordered.map(({op,observation}) => ({op,observation,endgameBudgetMs:0})), 'observations');
let exact = 0;
for(const [i,{op,expected,observation}] of ordered.entries()) {
  const actual = outputs[i][op==='decide' ? 'action' : 'beliefs'];
  assert.deepEqual(outputs[i],outputs[outputs.length-1-i], 'interleaved tables');
  if (isDeepStrictEqual(actual,expected)) exact++;
  else {
    const {events,...input} = observation;
    console.error(JSON.stringify({op,input,expected,actual}));
    process.exitCode = 1;
  }
}

// Start at four completed ranks per suit, draw the last card, then retain
// exactly one turn. A forced play has a directly calculable final score.
function finalTurn(convention, variant, players, delta, seed=2932+players) {
  const rules=resolveVariant(variant), size=handSizes[players]+delta;
  const shuffled=seededDeck(variant,seed), stacks=rules.suits.map(()=>4);
  for(let suitIndex=0;suitIndex<stacks.length;suitIndex++) for(let rank=1;rank<=4;rank++)
    shuffled.splice(shuffled.findIndex(id=>id.suitIndex===suitIndex && id.rank===rank),1);
  const kept=shuffled.splice(0,players*size+1);
  const discards=stacks.map(()=>[0,0,0,0,0]);
  for(const {suitIndex,rank} of shuffled) discards[suitIndex][rank-1]++;
  const opening={stacks,discards,clueTokens:7,strikes:0};
  const t=new Table(variant,1,players,size,kept);
  t.stacks=[...stacks];
  t.tokens=7;
  t.move({type:1,target:t.hands[0].find(o=>kept[o].rank!==5)});
  while(t.remainingTurns>1) t.move(clue(t));
  const o=initData({...t.observe(),opening},{oneExtraCard:delta===1,oneLessCard:delta===-1},convention);
  const game=replay(o);
  assert.equal(game.state.endgameTurns,1);
  assert.ok(game.state.score < game.state.maxScore);
  return {o, score:game.state.score, order:t.hands[t.seat].at(-1)};
}
const finalTables = [
  finalTurn('HGroup','6 Suits',2,1), finalTurn('PlayfulSieve','6 Suits',2,1),
  finalTurn('RefSieve','6 Suits',2,-1), finalTurn('HGroup','Rainbow (6 Suits)',6,-1),
  finalTurn('RefSieve','Rainbow (6 Suits)',6,1), finalTurn('RefSieve','6 Suits',2,-1,2940),
];
const jobs=Array.from({length:dealCount},(_,i)=>finalTables.map(t=>({...t,seed:185630+i}))).flat();
const sampled=runBoth(jobs.map(({o,seed})=>({op:'sample',observation:o,seed})),'sample');
const scores=runBoth(jobs.map(({o,order},i)=>({op:'simulate',observation:o,deck:sampled[i].deck,
  firstAction:{type:0,target:order},endgameBudgetMs:0})),'simulate');
for(const [i,{score,order}] of jobs.entries())
  assert.equal(scores[i].score, score + Number(sampled[i].deck[order].rank===5), 'forced last turn '+i);
const policies = new Map(), upstreamErrors=[];
for (const {o} of finalTables) {
  try { policies.set(o,(await reference(o,0)).action); }
  catch(e) {
    // RefSieve's original endgame assertion fails when it has erased visible faces.
    if (o.convention!=='RefSieve' || !/^Invalid reference arrangement: /.test(e.message)) throw e;
    upstreamErrors.push({convention:o.convention, players:o.playerNames.length, error:e.message});
  }
}
assert.deepEqual(upstreamErrors,[{convention:'RefSieve',players:2,error:'Invalid reference arrangement: 4 cards for 0 draws'}]);
const policyScores=runBoth(jobs.map(({o},i)=>({op:'simulate',observation:o,
  deck:sampled[i].deck,endgameBudgetMs:0})),'simulatePolicy');
for (const [i,{o,score}] of jobs.entries()) {
  const action=policies.get(o);
  if (!action) {
    assert.ok(policyScores[i].score===score || policyScores[i].score===score+1);
    continue;
  }
  const playsFive=action.type===0 && sampled[i].deck[action.target].rank===5;
  assert.equal(policyScores[i].score, score+Number(playsFive), 'upstream policy final turn '+i);
}
console.log(JSON.stringify({uniqueViewsAndDecisions:checks.length, exactWithRepeat:exact, maxOrder:59,
  finalTables:finalTables.length, dealsPerTable:dealCount, scoredPolicyForecasts:dealCount*policies.size, upstreamErrors, elapsed}));
