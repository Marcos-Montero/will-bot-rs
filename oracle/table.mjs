// SPDX-License-Identifier: GPL-3.0-only
// Test referee: physical identities are held here; only observations cross the engine boundary.
import assert from "node:assert/strict";

import { resolveVariant } from "./reference/finesse-variants.js";
import { cardCount, cardTouched, colourableSuits } from "./reference/src/variants.js";

export function seededDeck(variant, seed) {
  const deck = [];
  const rules = resolveVariant(variant);
  for (let suitIndex = 0; suitIndex < rules.suits.length; suitIndex++) {
    for (let rank = 1; rank <= 5; rank++) {
      for (let i = 0; i < cardCount(rules, { suitIndex, rank }); i++) deck.push({ suitIndex, rank });
    }
  }
  for (let i = deck.length - 1; i > 0; i--) {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    const j = Math.floor(((seed / 2 ** 32) * (i + 1)));
    [deck[i], deck[j]] = [deck[j], deck[i]];
  }
  return deck;
}

export function parseCards(cards) {
  return cards.split(" ").map(([suit, rank]) => ({ suitIndex: "rygbpm".indexOf(suit), rank: Number(rank) }));
}

export class Table {
  constructor(variant, level, playerCount, handSize, deck) {
    Object.assign(this, { variant, level, playerCount, handSize, deck });
    this.events = [];
    this.hands = Array.from({ length: playerCount }, () => []);
    this.stacks = Array(resolveVariant(variant).suits.length).fill(0);
    this.tokens = 8;
    this.strikes = 0;
    this.turn = 0;
    this.nextOrder = 0;
    this.remainingTurns = undefined;
    for (let seat = 0; seat < playerCount; seat++) {
      for (let i = 0; i < handSize; i++) this.draw(seat);
    }
  }

  get seat() { return this.turn % this.playerCount; }

  draw(playerIndex) {
    const order = this.nextOrder++;
    this.hands[playerIndex].push(order);
    this.events.push({ type: "draw", playerIndex, order, ...this.deck[order] });
    if (this.nextOrder === this.deck.length) this.remainingTurns = this.playerCount;
  }

  observe(seat = this.seat) {
    const { variant, level, playerCount, handSize } = this;
    const events = this.events.map(event => event.type === "draw" && event.playerIndex === seat
      ? { ...event, suitIndex: -1, rank: -1 }
      : structuredClone(event));
    return { variant, level, playerCount, handSize, seat, events };
  }

  move({ type, target, value }) {
    assert.ok(this.strikes < 3 && this.remainingTurns !== 0, "ended table");
    const playerIndex = this.seat;
    if (this.remainingTurns !== undefined) this.remainingTurns--;
    if (type === 0 || type === 1) {
      const index = this.hands[playerIndex].indexOf(target);
      assert.notEqual(index, -1, "wrong physical order");
      this.hands[playerIndex].splice(index, 1);
      const { rank, suitIndex } = this.deck[target];
      const play = type === 0 && this.stacks[suitIndex] + 1 === rank;
      const event = { type: play ? "play" : "discard", playerIndex, order: target, rank, suitIndex };
      if (play) this.stacks[suitIndex] = rank;
      if (!play) event.failed = type === 0;
      if (event.failed) this.strikes++;
      if (type === 1) assert.ok(this.tokens < 8, "discard at full clues");
      if (type === 1 || (play && rank === 5)) this.tokens = Math.min(8, this.tokens + 1);
      this.events.push(event);
      if (this.nextOrder < this.deck.length && this.strikes < 3) this.draw(playerIndex);
    } else {
      assert.ok(type === 2 || type === 3);
      assert.ok(this.tokens > 0 && target !== playerIndex && this.hands[target]);
      const rules = resolveVariant(this.variant);
      assert.ok(Number.isInteger(value) && (type === 2
        ? value >= 0 && value < colourableSuits(rules).length
        : (rules.clueRanks ?? [1, 2, 3, 4, 5]).includes(value)));
      const list = this.hands[target].filter(order => {
        const { suitIndex, rank } = this.deck[order];
        return cardTouched({ suitIndex, rank }, rules, { type: type - 2, value });
      });
      assert.ok(list.length, "empty clue");
      this.tokens--;
      this.events.push({ type: "clue", giver: playerIndex, target, clue: { type: type - 2, value }, list });
    }
    this.turn++;
    this.events.push({ type: "turn", num: this.turn, currentPlayerIndex: this.seat });
  }
}
