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
import { solve_game } from './reference/src/conventions/shared/endgame.js';
import { find_all_clues, find_all_discards } from './reference/src/conventions/h-group/take-action.js';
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

function runBoth(requests, operation, expectedError = () => undefined) {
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
    assert.equal(repl.error, expectedError(requests[i]), operation + " error at request " + i);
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

// These are the six catalog layouts where a fixed Pink or Brown abbreviation
// repeats an earlier suit's letter. Include a layout using dynamic conflict resolution.
const collidingVariants = [
  'Ambiguous & Brown (5 Suits)', 'Very Ambiguous & Brown (4 Suits)',
  'Extremely Ambiguous & Pink (6 Suits)', 'Extremely Ambiguous & Pink (5 Suits)',
  'Extremely Ambiguous & Brown (6 Suits)', 'Dual-Color & Pink (6 Suits)',
];
const controlVariant = '6 Suits';
for (const variant of [...collidingVariants, controlVariant]) {
  const {suits, shortForms} = resolveVariant(variant);
  assert.equal(new Set(shortForms).size !== suits.length, variant !== controlVariant);
  for (let seed=1; seed<=10; seed++) {
    const table = new Table(variant, 1, 2, 5, seededDeck(variant,seed));
    for (let seat=0; seat<2; seat++) {
      const o=table.observe(seat);
      checks.push({op:'inspect',observation:o,expected:inspect(replay(o))});
      if(seat===0) checks.push({op:'decide',observation:o,expected:(await reference(o,0)).action});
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
const policies = new Map(), policyErrors = new Map(), upstreamErrors=[];
for (const {o} of finalTables) {
  try { policies.set(o,(await reference(o,0)).action); }
  catch(e) {
    // RefSieve's original endgame assertion fails when it has erased visible faces.
    if (o.convention!=='RefSieve' || !/^Invalid reference arrangement: /.test(e.message)) throw e;
    policyErrors.set(o,e.message);
    upstreamErrors.push({convention:o.convention, players:o.playerNames.length, error:e.message});
  }
}
assert.deepEqual(upstreamErrors,[{convention:'RefSieve',players:2,error:'Invalid reference arrangement: 4 cards for 0 draws'}]);
const errorFor = request => policyErrors.get(request.observation);
const errorViews = [...policyErrors.keys()];
const reviewed = runBoth(errorViews.map(observation => ({op:'inspect',observation})), 'replayBeforePolicyError');
for (const [i,o] of errorViews.entries()) assert.deepEqual(reviewed[i].beliefs, inspect(replay(o)));
runBoth(errorViews.map(observation => ({op:'decide',observation,endgameBudgetMs:0})), 'policyError', errorFor);
const policyScores=runBoth(jobs.map(({o},i)=>({op:'simulate',observation:o,
  deck:sampled[i].deck,endgameBudgetMs:0})),'simulatePolicy',errorFor);
for (const [i,{o,score}] of jobs.entries()) {
  const action=policies.get(o);
  if (!action) {
    assert.deepEqual(policyScores[i], {error:policyErrors.get(o)});
    continue;
  }
  const playsFive=action.type===0 && sampled[i].deck[action.target].rank===5;
  assert.equal(policyScores[i].score, score+Number(playsFive), 'upstream policy final turn '+i);
}
// A known winning five remains physically distinct even if another suit has
// the same abbreviation. Compare the exact and Monte Carlo solver endpoints.
const endgames = [];
for (const variant of [...collidingVariants, controlVariant]) {
  const rules = resolveVariant(variant);
  const firstCollision = rules.shortForms.findIndex((letter,i) => rules.shortForms.lastIndexOf(letter) > i);
  const fiveSuit = firstCollision < 0 ? 0 : firstCollision;
  const pool = seededDeck(variant, 714);
  function take(suit, rank) {
    const i = pool.findIndex(id => id.suitIndex===suit && id.rank===rank);
    assert.ok(i>=0);
    return pool.splice(i,1)[0];
  }
  const stacks=rules.suits.map((_, suit) => suit===fiveSuit ? 4 : 5);
  for(const [suit,top] of stacks.entries()) for(let r=1;r<=top;r++) take(suit,r);
  const hand=[5,1,1,2].map(rank=>take(fiveSuit,rank));
  const kept=[...hand,...pool.splice(0,5)];
  const discards=stacks.map(()=>[0,0,0,0,0]);
  for(const {suitIndex,rank} of pool) discards[suitIndex][rank-1]++;
  const opening={stacks,discards,clueTokens:7,strikes:0,preClues:hand.map((id,order)=>(
    {order,clues:[{type:0,value:fiveSuit,giver:1},{type:1,value:id.rank,giver:1}]}))};
  const t=new Table(variant,1,2,4,kept);
  const o={...t.observe(0),startingSeat:1,opening};
  o.events.push({type:'discard',playerIndex:1,order:4,failed:false,...kept[4]},
    {type:'draw',playerIndex:1,order:8,...kept[8]}, {type:'turn',num:1,currentPlayerIndex:0});
  for (const monteCarlo of [false,true]) {
    const g=replay(o);
    const {action,winrate} = solve_game(g,0,find_all_clues,find_all_discards,monteCarlo);
    const expected = {solved:true,action,winrate:{numerator:winrate.numerator,denominator:winrate.denominator}};
    endgames.push({request:{op:'solve-endgame',observation:o,monteCarlo,endgameBudgetMs:5000},expected});
  }
}
const solved=runBoth(endgames.map(e=>e.request),'abbreviationEndgames');
for(const [i,{expected}] of endgames.entries()) assert.deepEqual(solved[i],expected);
console.log(JSON.stringify({uniqueViewsAndDecisions:checks.length, exactWithRepeat:exact, maxOrder:59,
  finalTables:finalTables.length, dealsPerTable:dealCount, scoredPolicyForecasts:dealCount*policies.size, rejectedPolicyForecasts:dealCount*policyErrors.size, upstreamErrors, elapsed}));
