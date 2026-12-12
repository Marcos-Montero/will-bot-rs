// SPDX-License-Identifier: GPL-3.0-only
// Run both extensions against the Finesse referee in a supplied web checkout.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { dirname, join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';

const {values} = parseArgs({options: {finesse:{type:'string'}, native:{type:'string'}, wasm:{type:'string'}}});
if (!values.finesse || !values.native || !values.wasm) throw Error('Pass --finesse WEB_CHECKOUT --native BIN --wasm FILE.');
const web = resolve(values.finesse);
const require = createRequire(join(web, 'package.json'));
const compiled = await require('esbuild').build({
  stdin: { contents: "export * from './lib/game/rules'; export * from './lib/game/deck'; export * from './lib/playground/hanabi-types';", resolveDir:web },
  bundle:true, platform:'node', format:'esm', write:false, logLevel:'silent',
});
const rules = await import('data:text/javascript;base64,' + Buffer.from(compiled.outputFiles[0].contents).toString('base64'));
const modulePath = resolve(values.wasm);
const {loadEngine} = await import(pathToFileURL(join(dirname(modulePath), 'loader.mjs')));
const wasm = await loadEngine(await readFile(modulePath));
const native = request => JSON.parse(execFileSync(resolve(values.native), {input:JSON.stringify(request) + '\n', encoding:'utf8'}));
function compare(request) {
  const result = wasm.decide(request);
  assert.deepEqual(native(request),result,request.op);
  return result;
}

function start(variant, colors, count, ids) {
  const physical = ids.map(({suitIndex,rank}, order) => rules.createCard(String(order), colors[suitIndex], rank));
  const size = rules.startingHandSize(count);
  const players = Array.from({length:count}, (_,i) => ({
    id:String(i), name:'Seat ' + i, isHuman:false, hand:{cards:physical.slice(i*size,(i+1)*size),clues:[]},
  }));
  return {variant, players, deck:physical.slice(count*size), playedCards:rules.createEmptyPlayedCards(),
    discardedCards:[], clueTokens:8,errorTokens:0,turnNumber:1,turnLog:[],
    currentPlayerIndex:count-1,phase:'playing',finalRoundTurnsLeft:null,score:0};
}

function project(variant,count,seat,events) {
  return {variant,convention:'FinesseGunpowder',playerCount:count,handSize:rules.startingHandSize(count),
    seat,startingSeat:count-1,events:events.map(event => event.type === 'draw' && event.playerIndex === seat
      ? {...event, rank:-1, suitIndex:-1} : event)};
}

function initial(game,colors) {
  return game.players.flatMap((p,playerIndex)=>p.hand.cards.map(c=>({type:'draw',playerIndex,order:Number(c.id),rank:c.number,suitIndex:colors.indexOf(c.color)})));
}

function step(game,colors,wire,events) {
  const playerIndex=game.currentPlayerIndex;
  let action;
  if (wire.type < 2) {
    const cardIndex=game.players[playerIndex].hand.cards.findIndex(c=>Number(c.id)===wire.target);
    action={type:wire.type===0?'play':'discard',playerIndex,cardIndex};
    assert.equal(rules.validateAction(game,action).valid,true);
    const card=game.players[playerIndex].hand.cards[cardIndex];
    const play=action.type==='play' && rules.isPlayable(card,game.playedCards);
    events.push({type:play?'play':'discard',playerIndex,order:wire.target,rank:card.number,suitIndex:colors.indexOf(card.color),
      ...(!play && {failed:action.type==='play'})});
  } else {
    const clue={type:wire.type===2?'color':'number',value:wire.type===2?colors[wire.value]:wire.value};
    action={type:'clue',playerIndex,targetPlayerIndex:wire.target,clue};
    assert.equal(rules.validateAction(game,action).valid,true);
    const recipient=game.players[wire.target];
    const list=rules.getMatchingCardIndices(recipient,clue.type,clue.value).map(i=>Number(recipient.hand.cards[i].id));
    events.push({type:'clue',giver:playerIndex,target:wire.target,clue:{type:wire.type-2,value:wire.value},list});
  }
  const next=rules.executeAction(game,action);
  const draw=next.turnLog.at(-1).cardDrawn;
  if(draw)events.push({type:'draw',playerIndex,order:Number(draw.id),rank:draw.number,suitIndex:colors.indexOf(draw.color)});
  events.push({type:'turn',num:game.turnNumber,currentPlayerIndex:next.currentPlayerIndex});
  return next;
}

function shuffled(items, seed) {
  const result=[...items];
  for(let i=result.length-1;i>0;i--) {
    seed=(Math.imul(seed,1664525)+1013904223)>>>0;
    const j=seed%(i+1);
    [result[i],result[j]]=[result[j],result[i]];
  }
  return result;
}

for(const variant of ['gunpowder','rainbow-gunpowder']) {
  const colors=['red','yellow','green','blue','white',...(variant==='rainbow-gunpowder'?['multicolor']:[]),'gunpowder'];
  for(const count of [2,3,5,6]) {
    const original=rules.buildDeck(variant).map(c=>({suitIndex:colors.indexOf(c.color),rank:c.number}));
    const originalGame=start(variant,colors,count,shuffled(original,7021+count));
    const observation=project(variant,count,count-1,initial(originalGame,colors));
    const {deck}=compare({op:'sample',observation,seed:701+count});
    const sort=ids=>ids.map(c=>c.suitIndex*5+c.rank).sort((a,b)=>a-b);
    assert.deepEqual(sort(deck),sort(original));
    const choices=compare({op:'candidates',observation}).actions;
    for(const firstAction of [undefined,choices.find(a=>a.type===1)??{type:0,target:(count-1)*observation.handSize}]) {
      const expected=compare({op:'simulate',observation,deck,firstAction}).score;
      let game=start(variant,colors,count,deck);
      const events=initial(game,colors);
      let action=firstAction;
      while(game.phase!=='game_over') {
        const obs=project(variant,count,game.currentPlayerIndex,events);
        const decision=compare({op:'decide',observation:obs});
        game=step(game,colors,action??decision.action,events);
        action=undefined;
      }
      assert.equal(game.score,expected,variant + '/' + count);
      console.log(JSON.stringify({variant,players:count,forced:firstAction!==undefined,turns:game.turnNumber-1,
        score:game.score,gunpowder:game.playedCards.gunpowder,highestOrder:Math.max(...events.filter(e=>e.type==='draw').map(e=>e.order))}));
    }
  }
}
