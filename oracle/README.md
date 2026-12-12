# Differential tests

The pinned engine under `reference/` reproduces the Will-Bot 1.12.0 decision worker adapted by Finesse. It uses no npm packages. Run these commands from the repository root with Node 24 or newer.

The recorded synthetic trajectories fix the history and order of each action even on
machines where the endgame search reaches a different deadline. They include the 130
full games at base seed 1200, 130 openings at 7717 and six independent full games at
30419, 32602 and 33106. Each line contains a game configuration and physical moves
between observations. Replaying a seed reconstructs the deck and masks the actor's
own draws. JS recomputes the expected decision, reason and beliefs at each checkpoint.

```sh
node oracle/compare.mjs --recorded --seed 32602 --turns 150 --combined --budget 0 \
  --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
node scripts/audit-full.mjs --recorded --seed 1200 --turns 150 --combined --budget 0 \
  --cache /tmp/will-recorded --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
```

To capture new histories, save the output of `oracle/compare.mjs --matrix --dump`
to NDJSON files with distinct games, then run `node oracle/trajectories.mjs --record
file1.ndjson file2.ndjson`. Recording verifies that each replay reproduces every
masked observation in the input. Omit `--recorded` when testing newly generated trajectories.


```sh
node --test tests/parity-oracle.test.mjs
cargo build --locked --release --bin will-bot
scripts/build-wasm.sh
node oracle/compare.mjs --matrix --seed 1200 --turns 2 \
  --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
```

The last command checks each combination of 13 supported levels, 2 variants, and 5 table configurations, including three-player hands of four and five. Each seed selects a shuffled physical deck. Each position is projected for the acting seat, then the JS move advances the test referee. Later comparisons stay on the same reference trajectory after the first disagreement. Use `--turns 150` to play complete games, `--seed` for another family of deals, or `--filter base-3p-5c-h1-` for a narrower run. Without `--matrix` the runner selects one level per variant and table configuration.

The CLI reports exact equality of the action including physical order, the explanation branch and the actor's possible and inferred masks for every live card, along with the common chop-moved orders. Mask bit `5*suitIndex + rank - 1` identifies one suit and rank. JS, native and WASM each receive the same input. A mismatch or engine error exits nonzero. Add `--equivalence` to require cross-target equivalence only. This still prints all JS disagreements and rejects errors on either compiled target. Use `--dump` to emit each observation together with its JS expectations as NDJSON. The suite compares the actual chosen move even in tied positions. A different move alone does not establish a tie. Search-budget-dependent decisions need a separate timing investigation before attributing the difference to a timeout.

A dump created with `--budget` stores that deadline on each observation. Passing the dump to `--input` reuses both the reference result and its recorded budget. Supplying `--budget` explicitly recomputes the JS reference. Older dumps without that field use the live deadline.

```sh
node oracle/compare.mjs --filter blue-four --dump
node oracle/compare.mjs --filter empty-deck --native target/release/will-bot
```

The H5 blue-four fixture contains only seat-scoped event fields. The actor can see two blue threes, the blue stack is at two, and a symmetric finesse demonstration causes Will to identify its freshly clued order 34 as blue three. Will chooses that card with reason `priority-play`. Its actual identity, revealed by the subsequent failed play, is blue four. The fixture ends before the misplay. Its hidden draws all remain unknown. The four-seat empty-deck fixture replays a synthetic 51-move prefix and then asks the oracle for each remaining turn. Additional fixtures cover order, trash, five and tempo chop moves, a hidden layer, and H11/H13 bluffs. The three basic color-clue cases come from the upstream level-1 suite. Their original red-one focus assertions run independently of the generated decision expectations. [Upstream play clue tests](https://github.com/will-hanabi-bot/hanabi-bot/blob/7fe96649b09476ed6f5b8f5bd53004ced3b3b396/test/h-group/level-1/play-clues.js)


A diagnostic replay compares a specific recorded turn with the search deadline
expired and with a chosen wall-clock budget. It prints each engine's selected
branch, wall time and scored play/save clues. Competing actions with the same
score can still differ by clue eligibility, urgency, seat order or a reserved
giver. The raw scores and both selections are retained for review.

```sh
node oracle/diagnose.mjs --input corpus.ndjson --id rainbow-3p-5c-h5-s1401-t4 \
  --budget 100 --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
node oracle/signal-cases.mjs --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
node oracle/fix-cases.mjs --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
```

[Measured complete-game groups at revision 687daad](reports/687daad-full-games.json)
include per-level turn counts and independent comparisons of decisions,
reason codes, private belief snapshots and common chop moves.

[All 130 complete games at revision 2fbce8f](reports/2fbce8f-full-games.json) cover 8,203 acting-seat observations. JS and WASM agreed on 7,658 actions, 7,691 reasons, 6,603 complete private-belief snapshots, and 7,892 chop-move lists. Both compiled targets agreed on 8,202 actions, 8,200 reasons, and every belief and chop-move snapshot. The report identifies the first disagreement in each game, includes the engine hashes and preserves each compiled-target discrepancy separately. All three positions with a compiled-target difference reproduced the same action and reason on JS, native and WASM when rerun with the deadline expired and again with a 1,000 ms budget. The audit used a 30,000 ms wall-clock budget.

[Revision d82c6df on all 130 games](reports/d82c6df-full-games.json) recorded 7,884 matching WASM actions, 7,919 reasons, 7,298 full private-belief snapshots and 8,024 common chop-move lists against JS. Native and WASM agreed on 8,202 physical actions. The table-level results include each game's first discrepancy.

[Revision 23274e6 on the same 130 games](reports/23274e6-full-games.json) recorded 7,971 matching actions, 7,938 matching reasons, 7,554 complete private-belief snapshots, 8,037 common chop-move lists, and 7,392 observations matching all four fields against JS. Native and WASM agreed on all 8,203 physical actions, private beliefs and chop moves. In Rainbow H14 at five seats, turn 55, they gave the same clue with different reasons after live endgame search. Across 31 complete games every field on every turn matched between all three engines.

[Revision d5183e5 on all 130 games](reports/d5183e5-full-games.json) matched the JS reference on 8,097 of 8,203 actions, 8,050 explanations, 7,813 complete sets of private beliefs, and 8,060 chop-move lists. Native and WASM agreed on all four fields in all 8,203 observations. The [independent second-seed audit](reports/d5183e5-second-seed.json) covers another 2,043 observations.

[Revision fc94818 on all 130 games](reports/fc94818-full-games.json) reproduced 8,141 JS actions, 8,078 explanations, 7,959 private belief snapshots, and 8,142 chop-move lists on native. WASM reproduced 8,141 actions and 8,078 explanations. In 47 complete games, every field matched for every turn on all three engines.

[Revision 6d6bcfe on all 130 complete games](reports/6d6bcfe-full-games.json) reproduced 8,160 of 8,203 JS physical actions on both targets, with 8,031 private belief snapshots and 8,185 chop-move lists. Native reproduced 8,096 JS explanations and WASM reproduced 8,100. Both compiled targets selected the same action and formed the same beliefs in every turn. Their live search reasons differed on four turns.

[Revision 4e28168 on the second seed](reports/4e28168-second-seed.json) reproduced all 2,043 JS actions, reasons and chop lists on both targets. Twenty-three Rainbow observations retained a private inference discrepancy. The two compiled targets agreed on all fields for every observation.

[Replaying the 137 affected turns](reports/fc94818-deadline-rerun.json) with an expired endgame deadline reproduced the same action and reason on both compiled targets for every turn. Of the 62 live JS action differences, seven disappeared and 55 persisted. Of the 125 live JS explanation differences, 74 disappeared and 51 persisted. All observed belief and chop differences persisted. The report lists each synthetic turn ID. For example, to replay these IDs from a combined seed-1200 NDJSON cache:

```sh
jq -c --slurpfile audit oracle/reports/fc94818-deadline-rerun.json \
  'select(.id as $id | $audit[0].observationIds | index($id))' /tmp/turns-1200.ndjson > /tmp/selected.ndjson
node oracle/compare.mjs --combined --budget 0 --input /tmp/selected.ndjson \
  --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
```


A [second set of deals at seed 7717](reports/23274e6-second-seed.json) includes up to 16 turns per game. Run `node oracle/compare.mjs --matrix --seed 7717 --turns 16 --combined --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm`. Revision 23274e6 matched JS on 1,961 of 2,043 actions and 1,847 complete belief snapshots. The two compiled targets matched on every field in all 2,043 observations.

[Revision fc94818 on seed 7717](reports/fc94818-second-seed.json) reproduced all 2,043 JS actions, 2,041 explanations and 1,917 private belief snapshots on native and WASM. The two compiled targets matched one another on every field.

For a turn-by-turn audit of the benchmark's opening, run
`node oracle/forecast-parity.mjs 5 100`. The two engines see the same seat
observation on each reference move. The report also runs a complete native
continuation on the same physical deck. Add `--wasm dist/will_bot_rs_bg.wasm`
to include the browser binary, and `--strict` to fail on a different action,
reason or final score. The second argument is the endgame
budget in milliseconds. At zero the solver still returns a provable final-round
play immediately and otherwise takes the deterministic fallback.

The complete-game cache at seed 1200 contains 8,203 pre-turn observations
from 130 games. Each of the 13 H-Group levels is run in both variants, at
each of the five supported table configurations. The corpus is generated
from the public oracle with `scripts/audit-full.mjs`. Its `--combined` flag
compares decision, beliefs and chop moves from one Rust reconstruction per
actor and target. Omit the flag for binaries predating the analyze operation.

For a controlled comparison along the same recorded histories, add
`--budget 0` to `oracle/compare.mjs` or `scripts/audit-full.mjs`.
The harness recomputes the JS expectation at each observation, then sends
the same search budget to the native and WASM decisions. At zero the solver
checks for a provable final-round play before taking the H-Group fallback.
A positive budget allows further search. Both options preserve the recorded
history and reference draws.

On [two Rainbow H7 turns at fc94818](reports/fc94818-search-deadlines.json), all three engines used the same fallback with 0 ms and 100 ms. At 30 seconds JS expired in both positions. Native and WASM completed the search and selected a clue. On turn 76 JS discarded order 46. On turn 79 all three gave rank 4 to seat 0, with different reasons. The timings include observation reconstruction. Reproduce each observation with `oracle/diagnose.mjs`, passing the table cache, turn ID and `--budget 0`, `100` or `30000`.

Four [deadline trials at revision 52a6d61](reports/52a6d61-search-budgets.json) replay three positions with a different move and one with only a different explanation. JS, native and WASM agreed on all four moves and explanations at 0, 100 and 1,000 ms. At 30 seconds both compiled engines completed a search. The JS solver reported `timed out` in a separate call for every position. It also timed out at 120 seconds in the two positions rerun with the extended deadline. These four cases were selected because the live results differed.

To capture both the selected move and the underlying JS solver result, run the diagnostic on a cached observation. It runs the direct solver separately and records its winning probability or the precise fallback exception.

```sh
node oracle/diagnose.mjs --input target/oracle-cache/table.ndjson \
  --id base-2p-5c-h3-s1200-t57 --budgets 0,100,1000,30000 --trace-solver \
  --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
```

### Endgame decisions on complete games

Generate the 130 seeded JS trajectories and audit the endgame decisions from
their pre-turn observations. The first command also records any differences
from its full-game comparison. Its cache remains usable when that comparison
finds a disagreement.

```sh
cargo build --locked --release
node scripts/audit-full.mjs --cache target/oracle-cache --combined
node oracle/endgame-audit.mjs --corpus target/oracle-cache --budget 30000 \
  --output target/endgame-audit.json
```

Add `--wasm dist/will_bot_rs_bg.wasm` to audit the built WebAssembly module
and `--strict` to return a failure on any difference. The audit reports the
source and binary digests, the number of unique games and turns, and each
differing synthetic turn. The generated JS observations use the live 30-second
search budget. The audit's `--budget` sets the target budget.

The [five-seat H8, H9 and H10 search regression](reports/95fc257-search-branch.json) records a disagreement at turn 43 of Base seed 1600. All 42 hypothetical hands had the same identities and weights. In nine, a yellow five assigned to the observer's hidden hand also entered the model of player 2. That player then treated order 47 as safe for a positional discard. Preserving each player's original notes restores the upstream discard of order 32 and the root play of order 24. Exercise that branch directly with `cargo test --locked hidden_yellow_five_does_not_make_another_seats_slot_discardable`.

The `endgame-search` category contains physical plays and discards chosen by
the solver. In `endgame-clue`, the solver chooses to spend a clue and the
normal H-Group clue ranking supplies its target and value. The
`endgame-stall` category is the ordinary stall rule after a search fallback.
The per-reason counts distinguish a disagreement about the selected branch
from a disagreement about which physical clue to give.

In the [clean d5183e5 audit](reports/d5183e5-endgames.json), all 505 reference endgame decisions matched on the physical action and reason on both native and WASM. These comprised 339 solver plays or discards, 126 solver-selected clues and 40 endgame stalls. The denominator counts the turns where the JavaScript reference selected one of these reasons.
