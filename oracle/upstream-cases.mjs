// SPDX-License-Identifier: GPL-3.0-only
// H-Group convention positions use newest-first hand notation as in the
// upstream suite. The referee materializes the rest from the standard deck.
import { parseCards, seededDeck, Table } from "./table.mjs";

function deal(level, hands, draws = "") {
  const size = hands[0].split(" ").length;
  const prefix = hands.flatMap(hand => parseCards(hand).reverse());
  if (draws) prefix.push(...parseCards(draws));
  const tail = seededDeck("base", 17);
  for (const id of prefix) {
    const index = tail.findIndex(card => card.rank === id.rank && card.suitIndex === id.suitIndex);
    if (index < 0) throw Error("Impossible test deal");
    tail.splice(index, 1);
  }
  return new Table("base", level, hands.length, size, [...prefix, ...tail]);
}

// Adapted from upstream level-13.js. Playing the first unknown 1
// demonstrates a rank-3 bluff of any suit to the observer who played it.
export function intermediateThreeBluff() {
  const table = deal(13, ["p4 b4 r2 b1 y3", "y1 b3 g1 y5 r4", "r3 y2 g2 g4 b4"], "p2");
  table.move({type:3,target:1,value:3});
  const clued = table.observe(1);
  table.move({type:0,target:9});
  return [clued, table.observe(1)];
}

export function conventionCases() {
  const rows = [];
  const save = (label, table, order, status) => rows.push({ label, observation: table.observe(), order, status });

  // H4 order chop move: Bob plays the second ordered one. Counterfactual at
  // level 3 still orders the ones but does not signal a chop move.
  for (const level of [3, 4]) {
    const table = deal(level, ["p3 b4 y4 g2 r5", "g3 p4 y1 r1 b4"], "p2");
    table.move({ type: 3, target: 1, value: 1 });
    table.move({ type: 0, target: 7 });
    save("ocm-h" + level, table, 0, level >= 4 ? "chop moved" : undefined);
  }

  // Five one unsaved card away from chop, after the first unclued discard.
  const five = deal(4, ["p3 b4 y4 g2 r5", "p3 y1 b2 g5 r4"], "r1");
  five.move({ type: 3, target: 1, value: 1 });
  five.move({ type: 1, target: 9 });
  five.move({ type: 3, target: 1, value: 5 });
  save("five-stall-full-tokens", five, 5, undefined);
  const mid = deal(4, ["p3 b4 y4 g2 r5", "p3 y1 b2 g5 r4"], "r1");
  mid.move({ type: 3, target: 1, value: 1 });
  mid.move({ type: 3, target: 0, value: 5 });
  mid.move({ type: 3, target: 1, value: 2 });
  mid.move({ type: 1, target: 9 });
  mid.move({ type: 3, target: 1, value: 5 });
  save("five-cm-h4", mid, 5, "chop moved");

  // Play a one in every suit, then clue a remaining one in the next hand.
  // Its rank is publicly trash and the untouched older cards move off chop.
  const trash = deal(4, ["r1 g1 p1 r4 r5", "y1 b1 b4 g3 y4"], "g2 y3 r3 b2 p1");
  for (const order of [4, 9, 3, 8, 2]) trash.move({type:0, target:order});
  trash.move({type:3, target:0, value:1});
  save("trash-cm-h4", trash, 0, "chop moved");
  // H14 level-14.js trash push, reached through real draws and five plays.
  // The rank-one clue touches only physical order 0. The untouched red two
  // immediately to its left is the new chop and must play.
  const pushed = deal(14, ["p1 g1 r1 r2 r1", "b1 y1 b4 g3 y4"], "g2 y3 r3 b2 p3");
  for (const order of [2,8,3,9,4]) pushed.move({type:0,target:order});
  // Spend two tokens before the push: at eight tokens this is a locked stall.
  pushed.move({type:3,target:0,value:3});
  pushed.move({type:3,target:1,value:4});
  pushed.move({type:3,target:0,value:1});
  rows.push({label:"trash-push-h14",observation:pushed.observe(),order:1,status:"finessed",
    inference:[1,[0,1,2,3,4].reduce((mask,suit)=>mask | (1 << (5*suit+1)),0)]});
  // H5 "understands a fake finesse" from test/h-group/level-5.js. Rotate the
  // original first actor to seat zero to match the browser history protocol.
  const fake = deal(5, ["r4 r4 g4 r5 b4", "g1 b3 r2 y3 p3", "b2 g1 r3 y4 y5"], "r1");
  fake.move({ type: 2, target: 2, value: 2 });
  fake.move({ type: 1, target: 5 });
  rows.push({ label: "upstream-fake-finesse", observation: fake.observe(), inference: [13, 1 << 10] });

  // H5 layered finesse, from level-5/layered-finesses.js. An unrelated
  // playable green one initially covers the connecting yellow one.
  const layer = deal(5, ["r4 r4 g4 r5 b4", "g1 y1 r2 y3 p3", "g2 b4 y2 p4 b1"], "b1 r3 r1 y1");
  layer.move({type: 2, target: 2, value: 1});
  layer.move({type: 0, target: 9});
  rows.push({ label: "upstream-hidden-layer-pending", observation: layer.observe(), inference: [12, 1 << 6] });
  layer.move({type: 1, target: 10});
  // The wire protocol starts at eight tokens. Spend a token on a side clue
  // when the original setup would discard from its initial seven-token game.
  layer.move({type: 3, target: 2, value: 4});
  layer.move({type: 0, target: 8});
  rows.push({ label: "upstream-hidden-layer-demonstrated", observation: layer.observe(), inference: [12, 1 << 6] });

  // H11 and H13 differ in the focused blue card. Three visible copies of
  // blue one remove blue one from our private response to the bluff.
  for (const level of [11, 13]) {
    const bluff = deal(level, ["p4 b1 b1 b1 y3", "y1 r4 p2 p1 g3", "r3 y2 g2 g2 " + (level === 11 ? "b2" : "b3")]);
    bluff.move({type: 2, target: 2, value: 3});
    rows.push({ label: "upstream-known-bluff-h" + level, observation: bluff.observe(),
      inference: [9, [0,1,2,4].reduce((mask, suit) => mask | 1 << (5 * suit), 0)] });
  }

  // H6 "understands a tccm" vs the H5 negative control in level-6.js.
  for (const level of [5, 6]) {
    const tempo = deal(level, ["y4 p1 b3 g2 p4", "r1 r2 g4 r5 b4", "g1 b3 r2 y3 p3"], "y5");
    tempo.move({type: 2, target: 1, value: 0});
    tempo.move({type: 0, target: 9});
    tempo.move({type: 3, target: 1, value: 2});
    save("upstream-tempo-h" + level, tempo, 5, level >= 6 ? "chop moved" : undefined);
  }

  return rows;
}

// Four-seat restricted-token case shared by H5 and H11. Refusing the first
// finesse changes whose chop the next rank-three clue exposes.
export function lowTokenSafety(level) {
  const table = new Table("base", level, 4, 4, seededDeck("base", 715));
  for (const [target, value] of [[1,4],[2,1],[3,1],[0,1],[1,4],[2,1],[3,1]]) {
    table.move({type: 3, target, value});
  }
  return table.observe();
}

// The giver sees the intermediate red two, the next player cannot see it,
// and the target cannot see the pushed red three. The three histories share
// public actions but their inference masks must remain distinct.
export function trashPushViews() {
  const table = deal(14, ["r1 b1 g5 y4 r4", "y1 p1 r5 r3 y1", "g1 y3 p4 g2 b5"], "g3 b2 p3 r2 g4");
  for (const target of [4,9,14,3,8]) table.move({type:0,target});
  for (const [target,value] of [[0,3],[2,3],[2,2],[1,1]]) table.move({type:3,target,value});
  return [2299974,2164806,2164804].map((mask,seat) => ({
    observation:table.observe(seat), order:6, mask,
  }));
}

// Colour trash bluff from H-Group level-14.js, with the green stack built
// by three legal plays. The fives exclude green five from the colour focus.
export function* colourTrashBluffViews() {
  for (const outcome of ["play", "discard"]) {
    const table = deal(14, ["g1 y3 r3 b2 p5", "g2 g4 b4 p3 b5", "g3 g1 b3 p3 y5"], "b1 r1 y1");
    for (const order of [4, 9, 14]) table.move({type:0, target:order});
    for (const target of [1, 2, 0]) table.move({type:3, target, value:5});
    table.move({type:2, target:2, value:2});
    if (outcome === "play") {
      for (const seat of [0, 1, 2]) yield {phase:"clue", observation:table.observe(seat)};
      table.move({type:0, target:16});
    } else {
      table.move({type:1, target:6});
    }
    for (const seat of [0, 1, 2]) yield {phase:outcome, observation:table.observe(seat)};
  }
}
