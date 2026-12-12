# Two new full games and seat privacy at 95fc257

A clean public clone of `95fc2578344adeb42583a65f41ed79402ba3a6f3` produced a native release binary and a browser WASM module. The independent JS trajectories were chosen before comparing the engines. Both reached the end of the last round. Rainbow H10, two players with five cards, seed 33107, scored 22 with two strikes in 89 turns. Base H6, five players with four cards, seed 33506, scored 24 with no strikes in 53 turns. The reference chose every move. Each comparison uses the acting seat's observation just before the move.

| Game and search budget | JS/native and JS/WASM actions | Reasons | All held cards' belief masks | Chop-moved orders | Complete observations |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rainbow H10, expired | 89/89 | 88/89 | 85/89 | 88/89 | 85/89 |
| Rainbow H10, 30 s | 88/89 | 86/89 | 85/89 | 88/89 | 83/89 |
| Base H6, expired | 53/53 | 53/53 | 50/53 | 53/53 | 50/53 |
| Base H6, 30 s | 52/53 | 51/53 | 50/53 | 53/53 | 48/53 |

Native and WASM agreed on every field in all 142 turns at both budgets. In the separate reconstructed upstream suite all three engines agreed on the actions, reasons, beliefs and chop lists in 169 acting positions and on beliefs and chop lists in all 337 nonacting positions.

## Reproducible differences

* **H10 T65, T67, T69 and T71.** On T64 the first player clues rank 4 to order 17. JS interprets a fill-in stall, retains green 4 in common inference, and leaves the private inference empty after its literal intersection establishes purple 4. Rust writes purple 4 into both views. At T67 both discard order 37. JS reports `alternative-save` and marks orders 36 and 40 chop moved. Rust reports `locked-discard` and also marks order 43. The later private snapshots still differ on order 36. These differences persisted with the search deadline already expired.
* **H6 T18, T23 and T25.** After order 24 plays green 3, JS rewinds to identify order 21 privately as red 4 on the earlier turn. At T18 seat 3 eliminates red 4 from the possible cards in orders 5 and 6. Rust still allows it. At T25 JS infers red 4 for order 21 and Rust retains red 3 and red 4. All three of these moves and explanations agreed at both budgets.
* **Live endgame.** At H6 T44 and H10 T78 the standard-budget Rust and WASM calls finish the search and choose a rank-4 clue. The reference plays orders 20 and 54 respectively. All three return the same priority play with 0 ms and 1,000 ms budgets. The H6 T43 action also agrees, with `five` in JS and `endgame-search` in Rust. On H10 T79 all give rank 1 to seat 0. JS calls it `endgame-stall` while the standard-budget Rust search returns `endgame-clue`. Both variants of the explanation refer to the same legal clue.

One timed replay of each disputed late position gave the following elapsed times in milliseconds. Each JS call included reference replay and extraction, the native CLI included process launch, and the WASM instance was already loaded. These measurements explain the selected deadline branch on this machine.

| Turn | Budget (ms) | JS (ms) | Native (ms) | WASM (ms) |
| --- | ---: | ---: | ---: | ---: |
| Base H6 T44 | 1000 | 1835 | 1027 | 1041 |
| Base H6 T44 | 30000 | 30948 | 2047 | 3163 |
| Rainbow H10 T78 | 1000 | 1432 | 1023 | 1045 |
| Rainbow H10 T78 | 30000 | 30385 | 10632 | 13848 |
| Rainbow H10 T79 | 1000 | 2344 | 1028 | 1073 |
| Rainbow H10 T79 | 30000 | 31087 | 1189 | 1692 |

## Seat privacy

The public decision API constructs its game from the observation. It reads a physical deal only for an explicitly requested simulation. Restoring a rollout constructs a separate game for each seat, replaces the owner's historical draw faces with `-1/-1`, and includes only already observed draws. On each turn the referee selects with that actor's game. It resolves a play or discard against the sampled deal afterwards. Each replacement is masked for its owner. The final-round planner enumerates compatible hand and draw hypotheses using the acting observer's information. [API dispatch](../../src/engine.rs) · [Seat observations](../../src/model.rs) · [Rollout and sampler](../../src/engine/simulation.rs) · [Final-round search](../../src/engine/endgame.rs)

The public-API check used two compatible sampled decks per turn. They differed in the actor's still-held cards on 141/142 turns and in the remaining draw order on 135/142. Supplying either deck as extra input to the decision operation left the action, reason and all belief fields unchanged on both compiled targets. Both rejected every attempt to put the physical face of a draw into its owner's observation. The separate Rust test inspected the internal states during two complete rollouts. Every seat's hand and draw history stayed redacted at every step. Swapping one of the actor's cards with a future card and reversing the future preserved the first decision of each seat. The paired native/WASM forced-action rollout check also passed. [Public API check](../../scripts/check-seat-privacy.mjs) · [Internal rollout test](../../src/engine/simulation.rs)

## Reproduce

Run from the public repository. Rust 1.96.1, wasm-bindgen 0.2.130, Node 26.5.1 and arm64 macOS 26.5.2 on an Apple M3 Pro were used here. The real module worker in HeadlessChrome 159.0.8154.58 returned the same opening action and reason as native. In a live comparison elapsed time may change whether an endgame search finishes.

```sh
git checkout --detach 95fc2578344adeb42583a65f41ed79402ba3a6f3
cargo build --release --locked
scripts/build-wasm.sh
node scripts/browser-smoke.mjs
cargo test --release --locked --lib full_rollouts_hide_own_cards_and_undrawn_replacements_at_every_turn
node --test tests/parity-oracle.test.mjs
node scripts/check-rollouts.mjs
for game in rainbow-2p-5c-h10 base-5p-4c-h6; do
  node oracle/compare.mjs --matrix --seed 33106 --turns 150 --filter "$game-" --dump > "/tmp/$game.ndjson"
  node oracle/compare.mjs --input "/tmp/$game.ndjson" --combined --budget 0 \
    --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
  node oracle/compare.mjs --input "/tmp/$game.ndjson" --combined \
    --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
done
node scripts/check-seat-privacy.mjs --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm \
  --input /tmp/rainbow-2p-5c-h10.ndjson --input /tmp/base-5p-4c-h6.ndjson
```

The two differential commands in the loop report each difference and exit nonzero. Run a specific case with `--filter s33506-t44` or `--filter s33107-t78` on its input and explicitly set `--budget` to compare deadlines. The trajectories generated in this run and the local binaries had the following SHA-256 digests.

| Artifact | SHA-256 |
| --- | --- |
| Native release | `f2a43de96ac74b434923b9d1127057209a65e7091fac233e488205be9c9c10a5` |
| Browser WASM | `179f4179479e1ec9dcdfb87bc2d0670d50380b3250b863da36feaeba1bea6466` |
| H10 JS trajectory | `03800d27efe751cbedd8b88ad2ea024da793673ace32ff259677fcde470196c3` |
| H6 JS trajectory | `463802a2366d96e78d51274b2a89531617e1173a0cf9eb0ed7bd57044107da7d` |
