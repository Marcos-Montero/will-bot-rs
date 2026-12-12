// SPDX-License-Identifier: GPL-3.0-only
import test from 'node:test';
import assert from 'node:assert/strict';
import { legal } from './legal.mjs';
function opening() {
  return { playerCount: 2, handSize: 5, variant: 'base', seat: 0,
    events: Array.from({ length: 10 }, (_, order) => ({
      type: 'draw', order, playerIndex: order < 5 ? 0 : 1,
      suitIndex: order < 5 ? -1 : order - 5, rank: order < 5 ? -1 : 1,
    })) };
}

test('reconstruction requires a distinct physical copy for every dealt order', () => {
  const obs = opening();
  assert.equal(legal(obs), undefined);
  for (const draw of obs.events.slice(5, 9)) draw.suitIndex = 0;
  assert.equal(legal(obs), 'no physical deck matches known clues and reveals');
});

test('rejects a leak and an unidentified opponent draw', () => {
  const obs = opening();
  obs.events[0].suitIndex = 1;
  assert.equal(legal(obs), 'unidentified visible draw');
  obs.events[0].suitIndex = -1;
  obs.events[6].rank = -1;
  assert.equal(legal(obs), 'unidentified visible draw');
});

test('combines positive and negative clues across earlier turns', () => {
  const obs = opening();
  const clue = (giver, list, type, value) => ({ type: 'clue', giver, target: 1 - giver, list, clue: { type, value } });
  const sequence = [
    clue(0, [5], 0, 0), clue(1, [0,1], 0, 0),
    clue(0, [5,6,7,8,9], 1, 1), clue(1, [0,1], 1, 5),
  ];
  for (const [i,e] of sequence.entries()) {
    obs.events.push(e, { type: 'turn', num: i+1, currentPlayerIndex: 1-e.giver });
  }
  assert.equal(legal(obs), 'no physical deck matches known clues and reveals');
  sequence[3].list.pop();
  assert.equal(legal(obs), undefined);
});

test('opening clues constrain one physical order and allow unmarked identical cards', () => {
  const obs = opening();
  const redFive = [ {type:0, value:0, giver:1}, {type:1, value:5, giver:1} ];
  obs.opening = {
    stacks:Array(5).fill(0), discards:Array.from({length:5}, () => Array(5).fill(0)),
    clueTokens:8, strikes:0, preClues:[{order:0, clues:redFive}, {order:1, clues:[]}],
  };
  assert.equal(legal(obs), undefined);
  obs.opening.preClues[1].clues = redFive;
  assert.equal(legal(obs), 'no physical deck matches known clues and reveals');
  obs.opening.preClues[0].clues = [{type:0, value:0, giver:1}];
  assert.equal(legal(obs), undefined);
});


test('an empty server clue must agree with the entire recipient hand', () => {
  const obs = opening();
  const hint = {type:'clue', giver:0, target:1, list:[], clue:{type:1, value:2}};
  obs.events.push(hint, {type:'turn', num:1, currentPlayerIndex:1});
  assert.equal(legal(obs, 1), undefined);
  hint.clue.value = 1;
  assert.equal(legal(obs, 1), 'no physical deck matches known clues and reveals');
});
