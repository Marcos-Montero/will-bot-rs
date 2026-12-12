// SPDX-License-Identifier: GPL-3.0-only
import { readFileSync } from "node:fs";
import { Table, parseCards, seededDeck } from "./table.mjs";
import { conventionCases } from "./upstream-cases.mjs";
import { reference } from "./reference.mjs";

export const levels = [1,2,3,4,5,6,7,8,9,10,11,13,14];
export const sizes = [[2,5],[3,4],[3,5],[4,4],[5,4]];
export const blueFour = JSON.parse(readFileSync(new URL("./fixtures/blue-four.json", import.meta.url)));

export function lastRound() {
  // Synthetic 51-move regression from the Finesse empty-deck test.
  const cards = "p1 y5 b1 p5 p1 r2 p3 g4 y2 r5 r4 b1 y1 g1 b4 p4 b3 p3 g3 p4 y3 r3 p1 y2 y4 g4 b3 r1 r2 r3 b4 g1 b5 g5 p2 r4 b1 g1 p2 y1 g3 r1 g2 b2 y3 r1 b2 g2 y4 y1";
  const moves = "n2 p0 n4 p0 p2 n5 p0 p0 d0 n1 d2 n5 d0 d0 d3 p3 n3 d0 n4 d0 n4 d0 n3 d0 n1 p1 d0 n3 d3 p1 n4 p2 d0 p1 p0 n3 n2 p2 d3 p0 d1 n4 p0 n1 p3 n4 p2 d2 d0 d1 p0";
  const table = new Table("base", 5, 4, 4, parseCards(cards));
  for (const [type, arg] of moves.split(" ")) {
    table.move(type === "n" ? { type: 3, target: (table.seat + 1) % 4, value: Number(arg) }
      : { type: type === "p" ? 0 : 1, target: table.hands[table.seat][Number(arg)] });
  }
  return table;
}

// Adapted from Will-Bot's GPL test/h-group/level-1/play-clues.js.
// Hands in those tests are newest first; Table records chronological orders.
export function upstreamFocusCases() {
  return [
    ["one-touch", "g4 r1 b5 p2 y1", 8],
    ["multi-touch", "r1 r4 r3 p2 y1", 9],
    ["touch-chop", "r3 r4 p2 b5 r1", 5],
  ].map(([label, bob, focus]) => {
    const deck = [...parseCards("g2 g1 b2 p3 y2"), ...parseCards(bob).reverse()];
    const table = new Table("base", 1, 2, 5, [...deck, ...parseCards("r2 g3 y4")]);
    table.move({ type: 2, target: 1, value: 0 });
    return { label: "upstream-" + label, observation: table.observe(), focus };
  });
}

// Independent observations are materialized before teacher-forcing the reference action.
// Both implementations always see precisely the same history, even after a candidate error.
export async function* cases({ matrix = false, turns = 2, seed = 1200, filter = "" } = {}) {
  for (const [sizeIndex, [playerCount, handSize]] of sizes.entries()) {
    for (const [variantIndex, variant] of ["base", "rainbow"].entries()) {
      for (const level of matrix ? levels : [levels[(sizeIndex * 3 + variantIndex) % levels.length]]) {
        const dealSeed = seed + sizeIndex * 100 + variantIndex;
        const id = variant + "-" + playerCount + "p-" + handSize + "c-h" + level + "-s" + dealSeed;
        if (!id.includes(filter)) continue;
        const table = new Table(variant, level, playerCount, handSize, seededDeck(variant, dealSeed));
        for (let t = 0; t < turns && table.remainingTurns !== 0 && table.strikes < 3; t++) {
          const observation = table.observe();
          const expected = await reference(observation);
          yield { id: id + "-t" + t, observation, expected };
          table.move(expected.action);
          if (table.stacks.every(rank => rank === 5)) break;
        }
      }
    }
  }
  for (const { label, observation } of [...upstreamFocusCases(), ...conventionCases()]) {
    if (label.includes(filter)) yield { id: label, observation, expected: await reference(observation) };
  }
  if (filter === "blue-four-suits") {
    for (let suit = 0; suit < 5; suit++) {
      const observation = structuredClone(blueFour);
      observation.convention = "HGroup";
      const swapBlue = value => value === 3 ? suit : value === suit ? 3 : value;
      for (const event of observation.events) {
        if (event.suitIndex !== undefined) event.suitIndex = swapBlue(event.suitIndex);
        if (event.type === "clue" && event.clue.type === 0) event.clue.value = swapBlue(event.clue.value);
      }
      yield {id:"blue-four-suits-" + suit, observation, expected:await reference(observation, 0), endgameBudgetMs:0};
    }
  }
  if ("blue-four".includes(filter)) yield { id: "blue-four", observation: blueFour, expected: await reference(blueFour) };
  if ("three-arrangement-endgame".includes(filter)) {
    const observation = JSON.parse(readFileSync(new URL("./fixtures/three-arrangement-endgame.json", import.meta.url)));
    yield { id: "three-arrangement-endgame", observation, expected: await reference(observation) };
  }
  if ("last-winning-play".includes(filter)) {
    const observation = JSON.parse(readFileSync(new URL("./fixtures/last-winning-play.json", import.meta.url)));
    yield { id: "last-winning-play", observation, expected: await reference(observation) };
  }
  if ("empty-deck".includes(filter)) {
    const table = lastRound();
    while (table.remainingTurns > 0 && table.strikes < 3) {
      const observation = table.observe();
      const expected = await reference(observation);
      yield { id: "empty-deck-remaining-" + table.remainingTurns, observation, expected };
      table.move(expected.action);
    }
  }
}
