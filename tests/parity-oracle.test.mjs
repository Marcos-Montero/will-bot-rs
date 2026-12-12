// SPDX-License-Identifier: GPL-3.0-only
import assert from "node:assert/strict";
import test from "node:test";
import { blueFour, lastRound, sizes, upstreamFocusCases } from "../oracle/cases.mjs";
import { reference, replay } from "../oracle/reference.mjs";
import { seededDeck, Table } from "../oracle/table.mjs";

test("observers receive public reveals, visible cards and their own masked draws", () => {
  for (const variant of ["rainbow", "base"]) for (const [count, size] of sizes) {
    const deck = seededDeck(variant, 123);
    const table = new Table(variant, 5, count, size, deck);
    const next = table.hands[1][0];
    table.move({ type: 3, target: 1, value: deck[next].rank });
    table.move({ type: 1, target: next });
    for (let seat = 0; seat < count; seat++) {
      const view = table.observe(seat);
      assert.deepEqual(Object.keys(view).sort(), ["events","handSize","level","playerCount","seat","variant"]);
      const draws = view.events.filter(event => event.type === "draw");
      assert.deepEqual(draws.map(event => event.order), Array.from({length: count * size + 1}, (_, i) => i));
      for (const { rank, suitIndex, order, playerIndex } of draws) {
        const card = seat === playerIndex ? { suitIndex: -1, rank: -1 } : deck[order];
        assert.deepEqual({ rank, suitIndex }, card);
      }
      const played = view.events.find(event => event.type === "discard");
      assert.equal(played.rank, deck[next].rank);
      assert.equal(played.suitIndex, deck[next].suitIndex);
      const old = structuredClone(view);
      table.deck.splice(table.nextOrder, Infinity, ...table.deck.slice(table.nextOrder).reverse());
      assert.deepEqual(table.observe(seat), old);
    }
  }
});

test("stock seed and repeated calls are deterministic", async () => {
  const table = new Table("base", 1, 2, 5, seededDeck("base", 1200));
  const observation = table.observe();
  const first = await reference(observation);
  assert.deepEqual(first, await reference(observation));
  assert.deepEqual(first.action, { type: 3, target: 1, value: 2 });
  assert.equal(first.reason, "save");
});

for (const { label, observation, focus } of upstreamFocusCases()) {
  test(label + " infers red one on the upstream focus card", () => {
    const game = replay(observation);
    assert.equal(game.common.thoughts[focus].inferred.value, 1);
    assert.equal(game.me.thoughts[focus].inferred.value, 1);
  });
}

test("H5 pre-misplay view preserves upstream's blue-four inference", async () => {
  const game = replay(blueFour);
  assert.equal(game.state.play_stacks[3], 2);
  const visible = game.state.hands.flat().filter(order => game.state.deck[order].matches({ suitIndex: 3, rank: 3 }));
  assert.deepEqual(visible, [22, 35]);
  const { action, reason, beliefs } = await reference(blueFour);
  assert.deepEqual(action, { type: 0, target: 34 });
  assert.equal(reason, "priority-play");
  assert.deepEqual(beliefs.find(({order}) => order === 34), { order: 34, possible: 491520, inferred: 131072 });
  assert.equal(game.state.deck[34].rank, -1);
});

test("H5 four-seat empty deck completes four final moves with a legal offer on each turn", async () => {
  const table = lastRound();
  assert.equal(table.nextOrder, 50);
  for (let n = 4; n > 0; n--) {
    assert.equal(table.remainingTurns, n);
    const observation = table.observe();
    assert.equal(replay(observation).state.endgameTurns, n);
    table.move((await reference(observation)).action);
    assert.equal(table.nextOrder, 50);
  }
  assert.equal(table.remainingTurns, 0);
  assert.ok(table.stacks.reduce((acc, n) => acc + n, 0) >= 17);
});

import { conventionCases } from "../oracle/upstream-cases.mjs";

for (const { label, observation, order, status, inference } of conventionCases()) {
  test(label, () => {
    const game = replay(observation);
    if (inference) assert.equal(game.me.thoughts[inference[0]].inferred.value, inference[1]);
    else assert.equal(game.common.thoughts[order].status, status);
  });
}
