// SPDX-License-Identifier: GPL-3.0-only
// Regression assertions ported from named, synthetic convention cases. The
// unfiltered compare runner measures every field independently of these assertions.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFile } from "node:fs/promises";
import { dirname, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { intermediateThreeBluff, colourTrashBluffViews, conventionCases, lowTokenSafety, trashPushViews } from "./upstream-cases.mjs";
import { blueFour, upstreamFocusCases } from "./cases.mjs";
import { recordedTables, replayTable } from "./trajectories.mjs";
import { inspect, reference, replay } from "./reference.mjs";
import { clue_safe } from "./reference/src/conventions/h-group/clue-finder/clue-safe.js";

const { values } = parseArgs({options:{native:{type:"string"},wasm:{type:"string"}}});
if (!values.native && !values.wasm) throw Error("Specify --native PATH or --wasm PATH.");
const engines = [];
if (values.native) engines.push(["native", request => {
  const result = spawnSync(resolve(values.native), [], {input: JSON.stringify(request) + "\n", encoding:"utf8"});
  if (result.error) throw result.error;
  assert.equal(result.status, 0, result.stderr);
  return JSON.parse(result.stdout);
}]);
if (values.wasm) {
  const path = resolve(values.wasm);
  const { loadEngine } = await import(pathToFileURL(resolve(dirname(path),"loader.mjs")));
  const engine = await loadEngine(await readFile(path));
  engines.push(["wasm", request => engine.decide(request)]);
}

// Rebuild each named history from the recorded physical moves. Resolve the
// oracle action and private notes only at checkpoints that assert against them.
const tables = new Map();
function tableCases({filter, turns, seed = 1200}) {
  const key = JSON.stringify([filter, seed]);
  if (!tables.has(key)) {
    const matches = recordedTables(seed, filter);
    assert.equal(matches.length, 1, "Named game missing or ambiguous: " + filter);
    tables.set(key, [...replayTable(matches[0])]);
  }
  return tables.get(key).slice(0, turns);
}
function expectedFor(row) {
  return row.expected ??= reference(row.observation);
}

for (const [name, run] of engines) {
  for (const { label, observation, order, inference } of conventionCases()) {
    const expected = await reference(observation);
    if (order !== undefined) {
      assert.deepEqual(run({op:"inspect-conventions",observation}).chopMoved, expected.chopMoved, name+" "+label);
    }
    if (inference) {
      const row = run({op:"inspect",observation}).beliefs.find(row => row.order === inference[0]);
      assert.equal(row.inferred, inference[1], name+" "+label);
    }
    if (label.includes("known-bluff")) {
      assert.deepEqual(run(observation), {action: expected.action, reason: expected.reason}, name+" "+label);
    }
  }
  for (const {observation, order, mask} of trashPushViews()) {
    const js = replay(observation);
    assert.equal(js.common.thoughts[order].status, "finessed");
    assert.equal(js.me.thoughts[order].inferred.value, mask);
    const card = run({op:"inspect",observation}).beliefs.find(b => b.order === order);
    assert.equal(card.inferred, mask, name + " H14 trash push seat " + observation.seat);
  }
  for (const {phase, observation} of colourTrashBluffViews()) {
    const game = replay(observation);
    const mask = {clue:15360, play:7168, discard:8192}[phase];
    const label = name + " H14 colour trash bluff " + phase + " seat " + observation.seat;
    assert.equal(game.me.thoughts[13].inferred.value, mask, "JS " + label);
    const rust = run({op:"inspect",observation}).beliefs.find(b => b.order === 13);
    assert.equal(rust.inferred, mask, label);
    const moved = game.state.hands.flat().filter(o => game.common.thoughts[o].status === "chop moved");
    assert.deepEqual(run({op:"inspect-conventions",observation}).chopMoved, moved.sort((a,b) => a-b), label);
  }
  for (const observation of intermediateThreeBluff()) {
    const expected = inspect(replay(observation));
    const label = name + " H13 rank-three bluff " + observation.events.length;
    assert.equal(expected.find(b => b.order === 8).inferred, 4329604, label);
    assert.deepEqual(run({op:"inspect",observation}).beliefs, expected, label);
  }
  for (const {label, observation, focus} of upstreamFocusCases()) {
    const row = run({op:"inspect",observation}).beliefs.find(row => row.order === focus);
    assert.equal(row.inferred, 1, name+" "+label);
  }
  const decision = run(blueFour);
  assert.deepEqual(decision, {action:{type:0,target:34},reason:"priority-play"}, name+" blue-four");
  const identifiedCopy = JSON.parse(await readFile(new URL("./fixtures/identified-copy-after-clue.json", import.meta.url), "utf8"));
  const copyBeliefs = inspect(replay(identifiedCopy));
  assert.equal(copyBeliefs.find(b => b.order === 25).possible, 31391343, "JS literal copy deduction");
  assert.deepEqual(run({op:"inspect",observation:identifiedCopy}).beliefs, copyBeliefs, name + " literal copy deduction");
  const incident = await reference(blueFour);
  assert.deepEqual(run({op:"inspect",observation:blueFour}).beliefs, incident.beliefs, name+" blue-four beliefs");
  for (const [prefix, checkpoints, seed = 1200] of [
    // A separate seeded game keeps rainbow two directly playable beside
    // rainbow three and four when the red focus requires our unknown card.
    ["rainbow-3p-4c-h5-s30520", [12], 30419],
    // A public card restored by a fix can keep an inference beyond its
    // literal possibilities. The following discard leaves the chop alone.
    ["rainbow-2p-5c-h10-s33107", [63, 65, 67, 69, 71], 33106],
    // A public demonstration can isolate one identity for the observer
    // even when two pending connections were confirmed by the same play.
    ["base-5p-4c-h6-s33506", [18, 23, 25], 33106],
    // Restoring an eliminated copy patches every private view. A fix clue
    // delivers that patch on the next turn, a discard delivers it immediately.
    ["rainbow-2p-5c-h10-s1201", [29]],
    ["base-2p-5c-h10-s1200", [41]],
    // A previously clued card supplies the first rainbow rank openly,
    // leaving the first actual prompt in the recipient's hand.
    ["rainbow-3p-5c-h6-s1401", [33]],
    // A playable in the receiver's own hand can supply either rank three.
    // Later an observer's prompt excludes the receiver's alternate self-finesse.
    ["rainbow-3p-4c-h2-s1301", [26, 39]],
    // Replayed refusals can demonstrate an earlier focus, or retain an
    // earlier public reveal while a later clue reinterprets a hidden layer.
    ["base-5p-4c-h5-s1600", [16, 25, 30]],
    ["rainbow-4p-4c-h9-s1501", [45, 46, 47, 49]],
    // Refusing a visible bluff releases the playable focus immediately.
    ["rainbow-4p-4c-h13-s1501", [28]],
    ["base-5p-4c-h1-s8117", [12], 7717],
    // Prior connecting plays advance the giver’s inferred copy counts.
    ["base-5p-4c-h5-s8117", [7, 10], 7717],
    // An older blue 4 eliminates the last surviving interpretation of a new focus.
    ["base-3p-4c-h11-s1300", [48]],
    // Forward finesse, save during a finesse, and a visible connector
    // followed by a self-finesse.
    ["base-3p-4c-h1-s1300", [0, 1]], ["base-3p-4c-h5-s1300", [0, 1]],
    ["base-5p-4c-h2-s1600", [0, 1]], ["rainbow-5p-4c-h11-s1601", [0, 1]],
    ["rainbow-4p-4c-h13-s1501", [0, 1, 2, 3]],
    // A truthful two-card finesse outranks a self-bluff. A level 13
    // intermediate 3 bluff makes the same action legal at turn 15.
    ["base-2p-5c-h11-s1200", [7, 9, 11, 15]], ["base-2p-5c-h13-s1200", [15]],
    // Playing a focused card too early leaves the real finesse pending.
    // Refusing its connecting play causes the original clue to be re-read.
    ["base-3p-4c-h13-s1300", [10, 11, 14]], ["base-3p-4c-h14-s1300", [10, 11, 14, 15, 18]],
    ["rainbow-3p-4c-h14-s1301", [9]],
    // H8 writes an anxiety play in a locked hand with no tokens. In H14 a
    // truthful connector and a bluff can share the same first play.
    ["base-4p-4c-h8-s1500", [31, 33]], ["base-4p-4c-h14-s1500", [0, 1, 2, 3, 24, 25, 27, 31, 45, 49, 53]],
    // A receiver retries a self-finesse with suit-specific ignores. Two
    // different rank ones remain playable connectors after the first refusal.
    ["base-3p-5c-h11-s1400", [5, 8, 11, 14]],
    // A clued copy already supplies the physical rank after its known connectors.
    ["base-5p-4c-h5-s1600", [11]],
    // A second player supplies the same red 1. Its expected slot loses
    // the red 1 note under each surviving interpretation of the colour clue.
    ["base-3p-4c-h2-s1300", [7]],
    // Different observers see different extensions to an optional green
    // finesse. Refusing its second play can rewind a later chop move.
    ["base-5p-4c-h14-s1600", [20, 31, 33, 38]],
    // A red intermediate bluff stays possible for both giver and reactor.
    // The following rank clue identifies duplicate threes as a fix.
    ["base-3p-5c-h14-s1400", [10, 12, 15, 18, 21, 30, 33, 38, 41, 47, 50]],
    // A tempo clue protects a useful chop when the next chop is trash.
    // Later a known purple 2 is shared with the actor. The target can
    // also read a rank 5 through the giver's privately identifiable 4.
    ["rainbow-3p-5c-h14-s1401", [25, 32, 35, 41, 42, 43, 54]],
    // A previous gentleman's discard can still be layered, blocking a
    // fresh bluff. A literal chop save cannot double as a trash finesse.
    // A clued green 3 supplies the connecting rank before a blind duplicate.
    ["rainbow-5p-4c-h4-s1601", [20, 37, 49]],
    // A hidden prompt can carry a real reading through the observer's
    // slot. The next clue can require a second, still-ambiguous own slot.
    ["rainbow-5p-4c-h5-s1601", [18, 33, 34]],
    ["rainbow-5p-4c-h14-s1601", [20, 37, 41, 44, 49, 55]],
    // A playable finesse can wait for an alternative that still requires
    // another seat's yellow 2. Playing its own blind slot can then be a bluff.
    ["base-3p-4c-h11-s1300", [18, 21, 22, 23, 24, 26, 27, 28, 29, 32]],
    // A receiver can eliminate one public focus and leave its connector
    // untouched. The other playable then has higher priority.
    ["rainbow-3p-4c-h1-s1301", [35]],
    // A fake symmetric connection still reserves its blind slot. The
    // observer also knows a finesse is certain if the giver has a clued copy.
    ["rainbow-5p-4c-h3-s1601", [17, 19]],
    // Refusing a double reading restores the pre-finesse notes. A new
    // trash touch that advances a stack can become a burn at two seats.
    ["rainbow-2p-5c-h7-s1201", [60, 62, 75]],
    // Independent deals exercise a double finesse after a direct-looking
    // rank clue, a bluff with multiple live identities and a clue that
    // would overwrite a pending finesse on another hand.
    // Replayed own reveals, clandestine layered finesses and the distinction
    // between an ordinary and intermediate bluff on the same first slot.
    ["base-3p-4c-h1-s7817", [5, 8], 7717],
    ["base-3p-4c-h5-s7817", [1, 8, 14, 15], 7717],
    ["base-3p-4c-h11-s7817", [1, 8, 14, 15], 7717],
    ["base-3p-4c-h13-s7817", [14, 15], 7717],
    ["base-3p-5c-h2-s7917", [15], 7717],
    ["base-4p-4c-h11-s8017", [13], 7717],
    ["rainbow-3p-4c-h13-s7818", [1, 12], 7717],
    ["rainbow-3p-5c-h2-s7918", [12], 7717],
    ["rainbow-3p-5c-h2-s7918", [2], 7717],
    ["rainbow-5p-4c-h2-s8118", [10, 14], 7717],
    ["rainbow-4p-4c-h1-s1501", [43]],
    // A public prompt can explain a different focus from an adjacent
    // bluff. Revealing the observer's blind card reinterprets both.
    ["rainbow-3p-5c-h11-s7918", [12, 13, 14, 15], 7717],
    ["rainbow-3p-5c-h13-s7918", [11], 7717],
    // The same rank clue admits a prompt on us or a known connector in
    // the giver's hand. Later copy elimination breaks a private lock.
    ["rainbow-5p-4c-h1-s8118", [6, 7, 8, 11], 7717],
    ["rainbow-5p-4c-h3-s8118", [11], 7717],
    ["rainbow-5p-4c-h11-s8118", [7], 7717],
    // Rank clues retain visible prompts and finesses in the target hand.
    // Colour clues skip queued plays except when the card could be layered.
    ["rainbow-4p-4c-h4-s1501", [25, 34, 41]],
    ["rainbow-4p-4c-h2-s1501", [38]],
    ["rainbow-4p-4c-h13-s1501", [17, 36, 38, 41, 42]],
    ["rainbow-4p-4c-h14-s1501", [46, 62]],
    // Refusing a symmetric prompt can depend on a second connection
    // in the hand of the player who received the original rank clue.
    ["rainbow-5p-4c-h2-s1601", [22]],
    ["rainbow-5p-4c-h1-s1601", [36, 42, 43, 44, 45]],
    // Previously known plays advance the stacks used to find the next connector.
    ["rainbow-4p-4c-h5-s1501", [4, 8]], ["rainbow-5p-4c-h5-s1601", [12]],
    // Public reveals refine a bluff with a second, previously clued connector.
    ["rainbow-3p-4c-h11-s1301", [36, 39, 42, 43, 45, 50, 52, 53]],
  ]) {
    const pending = new Set(checkpoints);
    for (const row of tableCases({seed, filter:prefix, turns:Math.max(...checkpoints) + 1})) {
      const {id, observation} = row;
      if (!pending.delete(Number(id.split("-t").at(-1)))) continue;
      const expected = await expectedFor(row);
      const label = name + " " + id;
      if (id === "rainbow-5p-4c-h2-s1601-t22") {
        // #26 initially reads as purple/rainbow four. After the first
        // discard it can also be blue. The second discard leaves purple.
        for (const [prefix, inferred] of [[61, 276824064], [63, 277086208],
          [65, 277086208], [68, 277086208], [69, 8388608]]) {
          const partial = { ...observation, events: observation.events.slice(0, prefix) };
          assert.equal(replay(partial).common.thoughts[26].inferred.value, inferred, label);
          assert.equal(run({op:"inspect-views", observation:partial}).common[26].inferred, inferred, label);
        }
      }
      assert.deepEqual(run(observation), {action: expected.action, reason: expected.reason}, label);
      assert.deepEqual(run({op:"inspect",observation}).beliefs, expected.beliefs, label);
      assert.deepEqual(run({op:"inspect-conventions",observation}).chopMoved, expected.chopMoved, label);
    }
    assert.deepEqual([...pending], [], "missing checkpoints for " + prefix);
  }
  // Assigning the observer's hidden hand for an endgame search keeps the
  // other player models' original notes. Revealing those faces gives a
  // positional discard nine spurious winning arrangements and changes the vote.
  for await (const {id, observation} of tableCases({filter:"base-5p-4c-h8-s1600", turns:44})) {
    if (!id.endsWith("-t43")) continue;
    assert.deepEqual(run({op:"decide", observation, endgameBudgetMs:30000}),
      {action:{type:0, target:24}, reason:"endgame-search"}, name + " " + id);
  }
  // The observer can still be bluffed when a previously clued card is
  // refocused. Only the first card of a single-blind route has that status.
  for (const { id, observation } of tableCases({ filter: "rainbow-4p-4c-h11-s1501", turns: 53 })) {
    const order = id.endsWith("-t32") ? 26 : id.endsWith("-t52") ? 46 : undefined;
    if (order === undefined) continue;
    const { action, reason } = await reference(observation, 0);
    assert.deepEqual({ action, reason }, { action: { type: 0, target: order }, reason: "bluff" }, id);
    assert.deepEqual(run({ op: "decide", observation, endgameBudgetMs: 0 }), { action, reason }, name + " " + id);
  }
  // With search already expired, an important symmetric green clue can
  // preserve a finesse. Its genuine connector is still the best action.
  for (const level of [11, 13]) {
    const prefix = `rainbow-5p-4c-h${level}-s1601`;
    let found = false;
    for (const { id, observation } of tableCases({ filter: prefix, turns: 44 })) {
      if (!id.endsWith("-t43")) continue;
      const label = name + " " + id + " expired deadline";
      const { action, reason } = await reference(observation, 0);
      assert.deepEqual({ action, reason }, { action: { type: 0, target: 39 }, reason: "finesse-play" }, label);
      assert.deepEqual(run({ op: "decide", observation, endgameBudgetMs: 0 }), { action, reason }, label);
      found = true;
    }
    assert.ok(found, "missing " + prefix + " fallback");
  }
  // The recipient cannot be asked to layer blue 1 and red 1 on their own
  // hand to connect a rank-two focus. A subsequent legal rank-four clue
  // can layer through the recipient's visible cards.
  const layeredTurns = new Set([2, 3, 5, 6, 9, 10, 11, 13, 16, 19]);
  for (const row of tableCases({ seed:32602, filter:"base-3p-4c-h5-", turns:20})) {
    const turn = Number(row.id.split("-t").at(-1));
    if (!layeredTurns.delete(turn)) continue;
    const expected = await expectedFor(row);
    if (turn === 2) {
      const redTwo = 2 ** (2 - 1);
      const focused = expected.beliefs.find(card => card.order === 3);
      assert.ok((focused.possible & redTwo) !== 0 && (focused.inferred & redTwo) === 0, row.id);
      assert.deepEqual({action:expected.action,reason:expected.reason},
        {action:{type:3,target:1,value:4},reason:"efficient-clue"}, row.id);
    }
    assert.deepEqual(run({op:"inspect",observation:row.observation}).beliefs, expected.beliefs, name + " " + row.id);
    assert.deepEqual(run(row.observation), {action:expected.action,reason:expected.reason}, name + " " + row.id);
  }
  assert.equal(layeredTurns.size, 0, "missing H5 layered turns");
  // A demonstrated blue 2 cannot provide rainbow 1 as a private prompt.
  // Later the giver can see both alternative fours are already saved.
  const rainbowTurns = new Set([3, 43]);
  for (const row of tableCases({ seed:32602, filter:"rainbow-4p-4c-h11-", turns:44})) {
    if (!rainbowTurns.delete(Number(row.id.split("-t").at(-1)))) continue;
    const expected = await expectedFor(row);
    assert.deepEqual(run({op:"inspect",observation:row.observation}).beliefs, expected.beliefs, name + " " + row.id);
    assert.deepEqual(run(row.observation), {action:expected.action,reason:expected.reason}, name + " " + row.id);
  }
  assert.equal(rainbowTurns.size, 0, "missing H11 rainbow turns");
  // At turn 35 the newly inferred purple 1 is playable, but its literal
  // identity is still unknown. It cannot replace the save of the partner's 5.
  // At turn 38 a real red 4 save also allows the green 2 -> 3 -> 4 reading.
  // The red clue distinguishes it, so it wins over a rank 4 clue.
  //
  // Both blue clues in the two-player game touch 27 and 29. In H5 the
  // recipient can see that the giver's clued card is blue 4, so their own 27
  // must be blue 5. In H10 another card already supplies blue 5.
  for (const [prefix, turn, action, reason, blueRank] of [
    ["rainbow-3p-5c-h7-s1401", 35, {type:3,target:1,value:5}, "save"],
    ["rainbow-5p-4c-h7-s1601", 38, {type:2,target:4,value:0}, "generation-save"],
    ["base-2p-5c-h5-s1200", 37, {type:1,target:29}, "low-token-trash", 5],
    ["base-2p-5c-h10-s1200", 39, {type:1,target:27}, "sarcastic-discard", 4],
    ["base-5p-4c-h1-s1600", 23, {type:2,target:2,value:2}, "alternative-save"],
    // A trash push with eight tokens can be a locked-hand stall.
    ["rainbow-2p-5c-h14-s1201", 65, {type:2,target:0,value:1}, "full-tokens"],
    ["rainbow-2p-5c-h14-s1201", 68, {type:2,target:1,value:2}, "full-tokens"],
    // A visible bluff is simpler than a self-finesse; a duplicate chop can be moved.
    ["base-3p-4c-h11-s1300", 16, {type:2,target:2,value:1}, "efficient-clue"],
    ["base-3p-5c-h10-s1400", 37, {type:2,target:2,value:0}, "alternative-save"],
    // A replayed public reveal supplies the first layer of a gentleman's discard.
    ["base-2p-5c-h10-s1200", 34, {type:0,target:21}, "inferred-play"],
    // The prospective giver already sees the alternative yellow 2 saved.
    ["base-3p-4c-h5-s1300", 29, {type:3,target:1,value:2}, "efficient-clue"],
    // A third seat cannot distinguish the prompt in the alternative to this stall.
    ["base-3p-4c-h13-s1300", 19, {type:2,target:2,value:2}, "efficient-clue"],
    // Two visible external finesses keep the rank clue less precise than green.
    ["base-5p-4c-h2-s1600", 22, {type:2,target:1,value:2}, "finesse-clue"],
    // The same blue bluff can point to rainbow two or green three.
    ["rainbow-4p-4c-h11-s1501", 21, {type:2,target:3,value:0}, "finesse-clue"],
    // A critical rainbow four is already a chop save. It does not activate
    // the competing rainbow-three finesse or turn the clue into a play clue.
    ["rainbow-3p-4c-h2-s1301", 36, {type:2,target:2,value:1}, "save"],
    // Connecting the last red rank via a bluff cannot imply a red six.
    ["rainbow-4p-4c-h14-s1501", 26, {type:3,target:1,value:5}, "save"],
    // The rank-three trash focus promises our intervening green three.
    ["rainbow-4p-4c-h14-s1501", 53, {type:0,target:46}, "finesse-play"],
    // A visible prompt supplies rainbow 4 after the already known rainbow 3.
    ["rainbow-4p-4c-h2-s1501", 60, {type:3,target:3,value:4}, "efficient-clue"],
    // At H1 the other play has released the hypothetical purple finesse.
    // At H14 the genuine blue finesse still has three competing interpretations.
    ["rainbow-4p-4c-h1-s1501", 9, {type:3,target:0,value:5}, "early-save"],
    ["base-4p-4c-h14-s1500", 12, {type:3,target:1,value:5}, "save"],
    // The obvious duplicate is already needed by two symmetric prompt chains.
    ["rainbow-4p-4c-h5-s1501", 41, {type:3,target:2,value:5}, "save"],
  ]) {
    let checked = false;
    for (const row of tableCases({ filter:prefix, turns:turn + 1})) {
      if (row.id !== prefix + "-t" + turn) continue;
      const expected = await expectedFor(row);
      assert.deepEqual({action:expected.action, reason:expected.reason}, {action,reason}, "JS " + row.id);
      if (blueRank !== undefined) {
        const card = expected.beliefs.find(thought => thought.order === 27);
        assert.equal(card.inferred, 2 ** (3 * 5 + blueRank - 1), "JS " + row.id);
        assert.deepEqual(run({op:"inspect",observation:row.observation}).beliefs, expected.beliefs, name + " " + row.id);
      }
      assert.deepEqual(run(row.observation), {action,reason}, name + " " + row.id);
      checked = true;
    }
    assert.ok(checked, prefix + "-t" + turn);
  }
  for (const level of [5, 11]) {
    const observation = lowTokenSafety(level);
    const game = replay(observation);
    for (const [target, type, value, safe, discard] of [[1,1,3,false,6],[2,0,1,true,5],[2,1,3,true,5]]) {
      const expected = clue_safe(game, game.me, {target, type, value});
      assert.deepEqual(expected, {safe, discard}, "reference low-token safety H" + level);
      assert.deepEqual(run({op: "inspect-clue-safety", observation, target, clue:{type, value}}),
        expected, name + " low-token safety H" + level);
    }
  }
  console.log(name + " passed named upstream and local regressions");
}
