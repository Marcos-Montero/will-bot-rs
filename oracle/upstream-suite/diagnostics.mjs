// SPDX-License-Identifier: GPL-3.0-only
// Deltas are recorded inside test_options.init, before the original helper's
// card elimination, team propagation and save of the rewind base.
import { isDeepStrictEqual } from 'node:util';

function clues(card) {
  return card.clues.map(({type, value, giver, turn}) => ({type, value, giver, turn}));
}
function notes(card) {
  return {
    possible: card.possible.value, inferred: card.inferred.value, status: card.status ?? null,
    clued: card.clued, clues: clues(card), known: card.known, reset: card.reset, trash: card.trash,
  };
}
export function snapshot(game) {
  return {
    cardsLeft: game.state.cardsLeft, endgameTurns: game.state.endgameTurns, earlyGame: game.state.early_game,
    deck: game.state.deck.map(card => ({clued:card.clued, clues:clues(card)})),
    views: [game.common, ...game.players].map(view => ({
      cards: view.thoughts.map(notes), hypoStacks:[...view.hypo_stacks],
    })),
  };
}
function delta(a, b) {
  return Object.fromEntries(Object.entries(b).filter(([k,v]) => !isDeepStrictEqual(a[k], v)));
}
function changes(a, b) {
  return b.flatMap((card, order) => {
    const edits = delta(a[order], card);
    return Object.keys(edits).length ? [{order, ...edits}] : [];
  });
}
export function initializerDelta(before, game) {
  const {deck: oldDeck, views: oldViews, ...oldState} = before;
  const {deck, views, ...state} = snapshot(game);
  return {...delta(oldState, state), deck:changes(oldDeck, deck), views:views.flatMap((view, index) => {
    const cards = changes(oldViews[index].cards, view.cards);
    const stacks = isDeepStrictEqual(view.hypoStacks, oldViews[index].hypoStacks) ? {} : {hypoStacks:view.hypoStacks};
    return cards.length || Object.keys(stacks).length ? [{seat:index-1, cards, ...stacks}] : [];
  }), patched:[...game.common.patches.keys()]};
}

export function inspectHypo(game) {
  return {common:[...game.common.hypo_stacks], player:[...game.me.hypo_stacks]};
}

// Used only by the diagnostic runner. This data never enters the browser worker.
export function applyInitializer(game, f, produce, IdentitySet) {
  const {state} = game;
  if (f.cardsLeft !== undefined) state.cardsLeft = f.cardsLeft;
  if (f.endgameTurns !== undefined) state.endgameTurns = f.endgameTurns;
  if (f.earlyGame !== undefined) state.early_game = f.earlyGame;
  for (const {order, ...edits} of f.deck)
    state.deck[order] = produce(state.deck[order], draft => { Object.assign(draft, structuredClone(edits)); });
  for (const {seat, cards, hypoStacks} of f.views) {
    const view = seat === -1 ? game.common : game.players[seat];
    if (hypoStacks) view.hypo_stacks = [...hypoStacks];
    for (const {order, ...edits} of cards) {
      view.updateThoughts(order, draft => {
        for (const [k,v] of Object.entries(edits)) {
          if (k === 'inferred' || k === 'possible') draft[k] = new IdentitySet(state.variant.suits.length, v);
          else draft[k] = structuredClone(v ?? undefined);
        }
      }, seat === -1 && f.patched.includes(order));
    }
  }
  for (const order of f.patched) if (!game.common.patches.has(order)) game.common.patches.set(order, []);
}
