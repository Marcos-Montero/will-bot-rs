# Upstream H-Group fixtures

The collector executes every Node test under `test/h-group` in Will-Bot revision
`7fe96649b09476ed6f5b8f5bd53004ced3b3b396`. A temporary Git archive supplies
the upstream source and tests. The collector instruments `setup` and `takeTurn`
and disables the two network catalogue fetches, since the tests supply their own
variants. The registered tests still execute their own assertions. The command
fails if an upstream assertion fails. It uses the test suite's default H level
of 1 clamped to each fixture's declared minimum and maximum. The original
synthetic scenarios are from [Will-Bot](https://github.com/will-hanabi-bot/hanabi-bot/tree/7fe96649b09476ed6f5b8f5bd53004ced3b3b396/test/h-group)
and covered by the repository's GPLv3 license.

## Reproduce

Run from the root of this port using Node 24 or later, Git and tar.

```sh
git clone https://github.com/will-hanabi-bot/hanabi-bot.git /tmp/will-upstream
cargo build --release --locked
node --test oracle/upstream-suite/legal.test.mjs
node oracle/upstream-suite/collect.mjs --upstream /tmp/will-upstream \
  --out /tmp/turns.ndjson --views /tmp/views.ndjson --report /tmp/inventory.json
node oracle/upstream-suite/reference.mjs --input /tmp/turns.ndjson --out /tmp/expected.ndjson
node oracle/compare.mjs --input /tmp/expected.ndjson --native target/release/will-bot
node oracle/upstream-suite/views.mjs --input /tmp/views.ndjson --native target/release/will-bot
```

CI fetches the pinned upstream Git object, reconstructs all 169 acting and 337
nonacting observations, and requires the complete JS, native and WASM results
to agree on every acting turn. The nonacting run requires native/WASM equality
for all views and reports differences from JS. The H10 layered finesse in `level-10.js:278`
and the H5 clandestine alternative in `clandestine-finesses.js:133` also
require exact JavaScript beliefs from every reconstructed seat.

The two comparison commands return nonzero for any mismatch. Each report gives
the fixture path and setup line, completed turns, observer, and a hash of the
observation. Use `--filter <substring>` on a comparison to replay a particular
case. The decisions include action, Finesse reason, private possible/inferred
identity bitsets for every held order, and commonly chop-moved orders. The
additional views compare beliefs and chop moves on other players' turns.

A strict regression set of 28 representative decisions covers saves, bluff and
finesse plays, finesse clues, sarcastic and gentleman's discards, and stalls.
It includes a five chop move at eight clue tokens after a discard ends the early game.
A neutral order chop move tests two unsaved duplicate cards of equal value.
Other cases check an ambiguous playable that connects to a visible receiver finesse
and an unlock while an older finesse is queued.
It can run directly against the two built artifacts. To verify the stored oracle
or update its results after a deliberate reference change, use the selection
and compare the resulting file.

```sh
node oracle/compare.mjs --input oracle/upstream-suite/gate.ndjson \
  --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
node oracle/upstream-suite/reference.mjs --input /tmp/turns.ndjson \
  --selection oracle/upstream-suite/gate.ndjson --out /tmp/gate.ndjson
cmp /tmp/gate.ndjson oracle/upstream-suite/gate.ndjson
```

## Extraction and coverage

* An acting seat must know each other player's draw at deal or replacement
  time. Its own draws always have identity `-1/-1`. The collector uses only
  the event prefix available at that turn. It also emits every reconstructible
  nonacting perspective to the separate views file.
* A possible physical deck must satisfy the clues, including untouched cards,
  all revealed identities, and each card's copy count. A bipartite matching
  checks that the orders can occupy distinct physical copies. Turn, draw,
  clue-token, play, strike and terminal-state constraints are also checked.
* Initial stacks, discards, clue-token or strike changes and custom
  initializers invalidate the setup. Changes to game state outside the two
  instrumented helpers invalidate subsequent prefixes. Unidentified visible
  draws, unsupported variants and unsupported hand sizes are excluded.
* `exact/` retains seating, order numbers and variant. In `adapted/`, rotating a
  nonzero starting seat puts the upstream starter at Finesse seat zero. The
  initial deal is renumbered in those seat blocks. Hand slots and subsequent
  replacement order are preserved. For five-suit upstream Rainbow, the fixture's
  Rainbow cards move to Finesse's sixth suit, with no known purple cards added.
  The JS oracle recomputes behavior under the Finesse rules. The
  `adaptations` array records each change.

At the pinned upstream revision, 493 of 494 registered tests passed and upstream
skipped one. Of 493 setups, 153 qualified. The first reason for each excluded
setup was preset stacks (206), custom initializer (61), preset clues or strikes
(37), preset discards (19), unsupported variant (14), or hand size (3).
At runtime 351 decision opportunities had an unidentified visible draw,
three histories were cut off after external mutations, and six duplicate
decision snapshots were merged. Twenty files contributed 169 distinct
decisions, 59 exact and 110 adapted. There are also 337 nonacting views.
The decisions include 168 base and one six-suit Rainbow case, at levels
1–6, 9–11 and 13. The seeded matrix covers the remaining supported levels.

At public engine `38bb26338fa87456199bba1317525ca824e0a9ac`, the native binary
and the compiled CI WASM agree on all four fields in all 169 decisions. Against
the JS reference, both agree on 107 actions, 121 reasons, 106 sets of private
beliefs, 169 lists of chop moves, and all four fields in 81 decisions. For the
337 nonacting views, native agrees with JS on 206 sets of beliefs and all 337
lists of chop moves. The strict 14-case gate passed on that release.

On `d82c6df1901f6f19fdb2a06ae8f91d36ff2fa7cc` the same 169 acting
positions agreed with JS on 151 actions, 154 reasons, 144 private belief
snapshots and 169 chop-move lists, with 133 exact across all four fields.
Native and WASM agreed on all 169. Native reproduced 282 of the 337
nonacting belief snapshots and all 337 chop-move lists.

At `23274e6a006219e8db89d19f75b2f7e00048e9a5`, native and WASM again
agree on every field in all 169 positions. Both agree with JS on 155 actions,
157 reasons, 149 private belief snapshots, 169 lists of chop moves and 142
complete comparisons. Across the 337 nonacting views, native agrees with JS
on 290 belief snapshots and 337 lists of chop moves.

At `4e28168b658fbe99dba57f09ee8d09449c7ad1ac`, both targets reproduced 166 JS actions, 168 reasons, 159 private snapshots and all 169 chop lists, with 157 complete comparisons. They matched JS on 312 of 337 nonacting private snapshots and every nonacting chop list. The compiled targets agreed on every field in both suites.

At `fc5170d865789b360de02ae619d58f4f612e3fd5`, the native binary and WASM
match JavaScript on every field in all 169 acting positions. In the 337
nonacting observations they match JS on 324 private belief snapshots and all
337 chop-move lists. Native and WASM agree on every field in both sets.


On every build CI fetches the pinned upstream revision, reconstructs all 169
decisions and 337 additional perspectives, and requires complete agreement
with JS on native and WASM. The smaller stored fixture set permits an offline
check without the upstream checkout.

## Whole-engine collection

Pass `--full` to collect the conventionless, H-Group, Playful Sieve and
Referential Sieve test directories together. This mode retains original suit
identities, table size, physical order and starting seat. It records
unavailable fixture state in the eligibility report. The default mode
reproduces the historical Finesse release corpus.

```sh
node oracle/upstream-suite/collect.mjs --full --upstream /tmp/will-upstream \
  --out /tmp/turns.ndjson --views /tmp/views.ndjson --report /tmp/eligibility.json
node oracle/upstream-suite/reference.mjs --input /tmp/turns.ndjson --budget 0 \
  --out /tmp/expected.ndjson --errors /tmp/reference-errors.ndjson
node oracle/compare.mjs --combined --input /tmp/expected.ndjson \
  --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
node oracle/upstream-suite/views.mjs --input /tmp/views.ndjson \
  --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
```

Generate separate seeded, legal games with `oracle/upstream-profiles.mjs`.
It accepts comma-separated `--seed`, `--players`, `--levels`, `--variant` and
`--convention` selections. `--turns 150 --budget 0` runs each game to its end
or the turn cap. With `--errors PATH`, a JavaScript exception is written
with its observation. Other games continue and the generator exits nonzero.
A reference exception supplies no move to compare. For Sieve the upstream
decision API returns only the action. The strict comparison checks the
action, every private mask and shared chop-moved orders. H-Group also checks
the reason from the Finesse JS adaptation. Native/WASM comparison includes
the reason for all conventions.

## Compare with original in-memory tests

`--presets` includes puzzles whose public board starts with played cards,
discards, strikes or spent clue tokens. `--direct` captures the actual
private possibility and inference masks from the original JavaScript game
object, its shared chop-moved orders, and the moves it returned when its own
tests called `take_action`. The output excludes original objects that were fed
a visible face when their own player drew. Each capture keeps the original
observer, public history and starting seat. Counts here include independently
instantiated upstream tests with the same opening.

```sh
node oracle/upstream-suite/collect.mjs --full --presets --upstream /tmp/will-upstream \
  --direct /tmp/direct.ndjson --out /tmp/turns.ndjson --views /tmp/views.ndjson --report /tmp/eligibility.json
node oracle/upstream-suite/direct.mjs --input /tmp/direct.ndjson --oracle \
  --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
```

The compiled engine accepts `opening: {stacks, discards, clueTokens, strikes}`
on an observation to reproduce these public boards. Discards are counts in
suit order with five entries per suit. Sampled decks omit spent table cards.

## Puzzle initializers and private test controls

The pinned suite executes 599 setup sites across 48 test files. Hashing the
canonical serialized initial game objects yields 558 distinct objects. The
ordinary observation protocol reproduces 581 of the 599 sites, including 67
custom initializers. For those 67 the collector reruns the original setup
using the recorded positive clues, early-game flag and chop-moved orders, then
compares its full object with the original after team elimination. A clue with
an empty hint list marks a card as clued. Positive hints constrain only the
designated order and spend no tokens.

The other 18 sites require the private test adapter. Nine edit shared
inferences, possibilities or mental-card flags. Six write literal card
properties outside the recorded clues. Three override the remaining stock
or final-round counter. One elimination test also assigns the starting turn
to Donald on a three-player table. The adapter can inspect that initial deal.
These inputs are marked `upstream/internal` in the output.

For every seat, the collector hides the entire observer hand before executing
the original initializer. It needs the printed faces of every other hand to
recreate that observer's information. The 67 ordinary initializers supply
67 such initial perspectives and omit 147. The 18 internal initializers
supply 18 and omit 38. The omitted perspectives have unidentified cards in
another player's hand. Captured observations also hide every subsequent own
draw. The internal adapter receives the changes made inside the test's
initializer before elimination, including card annotations, per-view belief
masks, shared patches and explicit counters. The comparator evaluates the
result after elimination and after the original test actions. Physical
identities of the observer's own draws are absent from this data.

| Distinct inputs at the pinned revision | Count |
| --- | ---: |
| Public observations of the acting seat | 696 |
| Public observations of nonacting seats | 1,144 |
| Public observations across both groups | 1,840 |
| In-memory upstream observations from tests with a redacted observer | 1,833 |
| In-memory observations including independently redacted initializers | 1,837 |
| Internal observations with an initializer delta | 31 |
| Public and internal observations combined | 1,871 |
| Original public decisions | 100 |
| Original internal decisions | 6 |
| Original public and internal decisions combined | 106 |
| Additional internal calls directly to `solve_game` | 5 |

The public in-memory rows overlap the public acting and nonacting groups.
The 1,924 capture rows from the live original include repeated setups, as
do their 103 decision calls. The table counts a public input once by its
canonical observation and an internal input by its canonical observation
and initializer delta. The full eligibility report includes raw counts,
distinct counts and the source locations of the 18 internal fixtures.

Native, WASM and the JS replay reproduce the original private belief masks,
shared chop moves and both projected stack arrays at all 31 internal
observations, plus all six original actions and five exact solver results.
The five solver calls use the upstream defaults with empty convention clue
and discard finders. In the fifth basic endgame in
`test/conventionless/endgame.js`, the reported winrate is **2/1**. The
original representative-deal search counts a group of arrangements without
trash twice. The diagnostic preserves the returned fraction. The original
tests and their independently redacted copies agree on all eleven calls.

From the repository root, set `upstream` to a checkout containing the pinned
revision. The collector reads it through `git archive`. These commands build
the ordinary artifacts and generate all input sets. They require the Node
and Rust versions used by CI, the `wasm32-unknown-unknown` target and the
matching `wasm-bindgen` CLI.

```sh
upstream=/tmp/will-upstream
puzzle_dir=$(mktemp -d)
cargo build --locked --release --bin will-bot
bash scripts/build-wasm.sh
cargo test --locked --test upstream-fixture
node oracle/upstream-suite/collect.mjs --full --presets --initializers \
  --upstream "$upstream" --out "$puzzle_dir/actors.ndjson" \
  --views "$puzzle_dir/views.ndjson" --direct "$puzzle_dir/direct.ndjson" \
  --perspectives "$puzzle_dir/perspectives.ndjson" \
  --diagnostics "$puzzle_dir/internal.ndjson" --report "$puzzle_dir/report.json"
node oracle/upstream-suite/direct.mjs --input "$puzzle_dir/perspectives.ndjson" \
  --oracle --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
```

With the same shell and corpus, these commands build and run the test-only
native executable and WASM module. Their Cargo output, WASM bindings and
loader are under the temporary directory. The ordinary production build
rejects the `upstream-fixture` operation.

```sh
cargo test --locked --features upstream-fixtures --test upstream-fixture
cargo build --locked --release --features upstream-fixtures --bin will-bot \
  --target-dir "$puzzle_dir/target"
cargo build --locked --release --features upstream-fixtures --lib \
  --target wasm32-unknown-unknown --target-dir "$puzzle_dir/target"
wasm-bindgen "$puzzle_dir/target/wasm32-unknown-unknown/release/will_bot_rs.wasm" \
  --target web --no-typescript --out-dir "$puzzle_dir/wasm"
cp web/loader.mjs "$puzzle_dir/wasm/"
printf '%s\n' '{"type":"module","private":true}' > "$puzzle_dir/wasm/package.json"
node oracle/upstream-suite/internal.mjs --input "$puzzle_dir/internal.ndjson" \
  --oracle --native "$puzzle_dir/target/release/will-bot" \
  --wasm "$puzzle_dir/wasm/will_bot_rs_bg.wasm"
```

### Table options and sampled final turns

The observation accepts the public fields from Will's `init` message. Supply
`events` together with `playerNames`, `ourPlayerIndex` and
`options.variantName`. Names determine the player count and are discarded
after parsing. The compact fields `playerCount`, `seat`, `variant` and
`handSize` take precedence when supplied. H-Group defaults to level 1.

| Setting in the pinned JS | Behaviour |
| --- | --- |
| `oneLessCard`, `oneExtraCard` | Apply an adjustment of −1 or +1 to the normal hand size. With both enabled, Will deals one fewer. Normal sizes are 5 for 2–3 players, 4 for 4–5, and 3 for 6. |
| `startingSeat` | The observation can identify the first actor independently of the observer and the order in which the initial hands were dealt. Original live State starts at seat 0 and consumes public turn events. |
| `numPlayers`, `startingPlayer`, `deckPlays`, `allOrNothing`, `detrimentalCharacters` | The upstream table typedef lists these settings. The convention engine reads the actual player list and event stream. It implements no independent changes to play from these flags. |
| `emptyClues` | All three clue finders require a touched card. An incoming empty list gives negative evidence for every card in the recipient's hand. H-Group and Playful Sieve interpret it. RefSieve may raise an error when its re-clue routine needs a target card. |
| `speedrun` | The upstream live client skips its note display and shortens the action-send delay. Move selection, number of clues, and final-turn count use the same rules. |
| Hints and the final round | A clue costs one of eight tokens. Drawing the last card gives each player one final action. Normal forecasts stop at three strikes, the end of the last round, or the maximum attainable score. Server-enforced table rules, online clocks, spectator controls and interface hints belong to the host application. |

For a native and WASM build of the same revision, run:

```sh
cargo test --locked --test table-options
node oracle/table-contract.mjs --native target/release/will-bot \
  --wasm dist/will_bot_rs_bg.wasm --deals 128
```

The audit compares 373 private inspections and decisions with JavaScript and
repeats them in reverse order in the same engine instance. It deals a six-suit
deck through order 59 and validates each seat's redacted sample. It compares
the exact and Monte Carlo solver on seven known endings, including all six
catalog variants in which two suits receive the same shorthand. Will uses this
shorthand for some deduction and solver maps. Each suit still has its own
physical copies and colour clue.

With 128 deals per table, the audit runs 768 forced and 768 unforced
forecasts per compiled engine. All forced scores have a physical prediction.
JavaScript also supplies the policy prediction for 640 unforced scores.
For the remaining RefSieve position (two players, seed 2934, six suits and
one fewer card), the original worker throws `ERR_ASSERTION: 4 == 0` while
counting the remaining deck. The audit checks native/WASM agreement and the
physically attainable score in that position, and reports the exception.
