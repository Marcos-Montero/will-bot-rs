// SPDX-License-Identifier: GPL-3.0-only
// Check whether at least one physical deck realizes every public clue and reveal
// in the prefix. Never use a later turn or fill an observer's hidden cards.
import { resolveVariant, legalRankClue } from "../reference/finesse-variants.js";
import { cardCount, cardTouched, colourableSuits } from "../reference/src/variants.js";

export function legal({ playerCount, handSize, variant, seat, events, startingSeat = 0, opening }, expectedActor = seat) {
  const rules = resolveVariant(variant), suits = rules.suits.length;
  if (opening?.chopMoved?.some(o => !Number.isInteger(o) || o < 0 || o >= playerCount * handSize))
    return 'invalid opening chop-moved order';
  const cards = [];
  for (let suitIndex = 0; suitIndex < suits; suitIndex++) {
    for (let rank = 1; rank <= 5; rank++) {
      const identity = { suitIndex, rank };
      const spent = opening ? opening.discards[suitIndex][rank - 1] + Number(opening.stacks[suitIndex] >= rank) : 0;
      if (spent > cardCount(rules, identity)) return 'impossible opening board';
      for (let copy = spent; copy < cardCount(rules, identity); copy++) cards.push(identity);
    }
  }
  const slots = [], hands = Array.from({ length: playerCount }, () => []), stacks = opening ? [...opening.stacks] : Array(suits).fill(0);
  let actor = startingSeat, tokens = opening?.clueTokens ?? 8, strikes = opening?.strikes ?? 0, finalTurns, turn = 0, phase = 'deal';
  const all = cards.map((_, i) => i);
  const known = (a,b) => a.rank === b.rank && a.suitIndex === b.suitIndex;
  for (const e of events) {
    if (strikes >= 3 || stacks.every(s => s === 5) || finalTurns === 0 && phase === 'action') return 'game over';
    if (e.type === 'draw') {
      if (slots.length >= cards.length || e.order !== slots.length || (phase === 'deal'
        ? e.playerIndex !== Math.floor(e.order / handSize)
        : phase !== 'draw' || actor !== e.playerIndex)) return 'invalid draw';
      if (e.playerIndex === seat ? e.suitIndex !== -1 || e.rank !== -1 : !cards.some(c => known(c,e))) return 'unidentified visible draw';
      slots.push(e.playerIndex === seat ? all : all.filter(i => known(cards[i],e)));
      if (e.order < playerCount * handSize) {
        for (const pre of opening?.preClues ?? []) {
          if (!Number.isInteger(pre.order) || pre.order < 0 || pre.order >= playerCount * handSize || !Array.isArray(pre.clues))
            return 'invalid opening clue order';
          if (pre.order !== e.order) continue;
          for (const hint of pre.clues) {
            if (!Number.isInteger(hint.giver) || hint.giver < 0 || hint.giver >= playerCount || hint.giver === e.playerIndex)
              return 'invalid opening clue giver';
            if (!(hint.type === 0 && Number.isInteger(hint.value) && hint.value >= 0 && hint.value < colourableSuits(rules).length ||
                 hint.type === 1 && legalRankClue(rules, hint.value))) return 'invalid opening clue value';
            slots[e.order] = slots[e.order].filter(i => cardTouched(cards[i], rules, hint));
          }
        }
      }
      hands[e.playerIndex].push(e.order);
      if (slots.length === cards.length) finalTurns = playerCount;
      if (phase === 'draw') phase = 'turn';
      else if (slots.length === playerCount * handSize) phase = 'action';
    } else if (e.type === 'turn') {
      actor = (actor + 1) % playerCount;
      if (phase !== 'turn' || e.currentPlayerIndex !== actor || e.num !== ++turn) return 'invalid turn transition';
      phase = 'action';
    } else {
      if (phase !== 'action') return 'missing draw or turn';
      if (finalTurns !== undefined) finalTurns--;
      if (e.type === 'clue') {
        if (e.giver !== actor || e.target === actor || !hands[e.target] || !tokens ||
            !e.list.length || new Set(e.list).size !== e.list.length || !e.list.every(o => hands[e.target].includes(o))) return 'invalid clue';
        const { type, value } = e.clue;
        if (!(type === 0 && value >= 0 && value < colourableSuits(rules).length || type === 1 && legalRankClue(rules, value))) return 'invalid clue';
        for (const o of hands[e.target]) {
          const touched = e.list.includes(o);
          slots[o] = slots[o].filter(i => cardTouched(cards[i], rules, e.clue) === touched);
        }
        tokens--; phase = 'turn';
      } else {
        const hand = hands[actor];
        if (!['play','discard'].includes(e.type) || e.playerIndex !== actor || !hand.includes(e.order)) return 'invalid reveal';
        const playable = stacks[e.suitIndex] + 1 === e.rank;
        if (e.type === 'play' && !playable || e.type === 'discard' && (e.failed ? playable : tokens === 8)) return 'illegal play or discard';
        hand.splice(hand.indexOf(e.order), 1);
        slots[e.order] = slots[e.order].filter(i => known(cards[i],e));
        if (e.type === 'play') stacks[e.suitIndex]++;
        if (e.failed) strikes++;
        if (e.type === 'play' ? e.rank === 5 : !e.failed) tokens = Math.min(8, tokens + 1);
        phase = slots.length === cards.length ? 'turn' : 'draw';
      }
    }
  }
  if (phase !== 'action' || actor !== expectedActor) return 'incomplete turn';
  if (strikes === 3 || finalTurns === 0 || stacks.every(s => s === 5)) return 'game over';
  // Bipartite matching: distinct dealt orders must use distinct physical copies.
  const owner = Array(cards.length).fill(-1);
  function assign(order, seen) {
    for (const copy of slots[order]) {
      if (seen.has(copy)) continue;
      seen.add(copy);
      if (owner[copy] === -1 || assign(owner[copy], seen)) {
        owner[copy] = order;
        return true;
      }
    }
    return false;
  }
  if (!slots.every((_,o) => assign(o, new Set()))) return 'no physical deck matches known clues and reveals';
}
