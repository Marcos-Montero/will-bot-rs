# will-bot-rs

Independent native and WebAssembly port of the Will-Bot 1.12.0 Hanabi
decision engine. The pinned behavior reference is the upstream revision in NOTICE
plus Finesse's browser changes. The JavaScript in oracle/ runs only in tests
and comparison benchmarks. The native CLI and browser worker call Rust.

[Release 0.2.0](https://github.com/Marcos-Montero/will-bot-rs/releases/tag/v0.2.0) includes the versioned browser worker and loader, standalone WASM, Linux CLI, corresponding source with vendored dependencies, and SHA-256 checksums. The canonical binary is built on Ubuntu 24.04 in [public CI](https://github.com/Marcos-Montero/will-bot-rs/actions/runs/49014893559).

## Build and exercise the engine

Install Rust through rustup and Node 24 or later. This repository pins Rust,
Cargo dependencies and the wasm-bindgen generator version.

```sh
cargo test --locked
cargo build --release --locked
cargo install --locked wasm-bindgen-cli --version 0.2.130
scripts/build-wasm.sh
node scripts/browser-smoke.mjs
node --test tests/parity-oracle.test.mjs
node oracle/compare.mjs --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm --matrix --turns 2
```

The final command checks actions, selected reason codes and private inference
masks against identical JS histories. Differences give a failing exit code.
A clean build puts the matching source archive and Git revision in dist/.
CI publishes that directory as a downloadable artifact on each successful run.

The CLI reads one JSON request per line and writes one response per line.
A raw observation contains variant, level, playerCount, handSize, seat and
events. The response contains action and reason. Physical card orders survive
draws and removals. Each seat receives -1 for both fields of its own draws.
The browser equivalent is a module worker created from dist/worker.mjs.

| Request | Additional input | Output |
|---|---|---|
| Raw observation | — | action, reason |
| op=analyze | observation, optional endgameBudgetMs | action, reason, beliefs and chopMoved in one replay |
| op=inspect | observation | beliefs by live order, with possible and inferred bitmasks |
| op=candidates | observation | distinct candidate actions, including eligible stalls |
| op=sample | observation, integer seed | compatible ordered deck |
| op=simulate | observation, sampled deck, optional firstAction and endgameBudgetMs | final score |

Forecasting replays one independently masked observation per seat. The sampled
deck is a referee input and is never passed to the decision function. The
same deck can be reused with different forced first actions for paired reviews.
Live decisions allow 30 seconds for an endgame search. Forecast continuations
use the reference's 100 ms wall-clock budget. Tests can pass
`endgameBudgetMs: 0` on a simulation for a deterministic deadline. A forced
finish with a fully known hand and empty deck is resolved immediately. The bounded solver evaluates hidden arrangements in other eligible endgames and uses the convention decision when its search deadline expires. Run `node scripts/check-rollouts.mjs` to
compare complete forced and unforced continuations and the last winning play.
A real deadline can expire at a different search node on another machine.

## Whole-engine parity

Version 0.2.0 implements H-Group, Referential Sieve and Playful Sieve at
upstream revision `7fe96649b09476ed6f5b8f5bd53004ced3b3b396`. Decisions,
beliefs, forecasts and endgame searches run in Rust. Each observation can name
`HGroup`, `RefSieve` or `PlayfulSieve` in its `convention` field. Playful
Sieve requires two players. The optional `startingSeat` defaults to zero.
`variant` accepts a Finesse key, an exact catalog name or numeric ID, or the upstream variant descriptor, including
its ordered `suits` and special-rank properties. The model accepts the upstream
two- through six-player hand sizes and the one-extra/one-less-card options.

Finesse also has a separately named `FinesseGunpowder` convention for its descending gunpowder suit, including the seven-suit Rainbow/Gunpowder combination. It has its own policy and uses the same worker API.

The [whole-engine parity record](PARITY.md) describes the checked behavior and commands, including all 599 exercised original setup sites, 2,428 catalog openings and the [independent ordered-candidate review](oracle/reports/633e258-independent-seed-review.md). The 8,203-turn results below apply to the original Finesse
H-Group scope of release 0.1.0.

## Release 0.1.0 tables and verification

Base and Rainbow support 2 players with 5 cards, 3 with either 4 or 5 cards,
and 4 or 5 players with 4 cards. H-Group levels are 1–11, 13 and 14.

| Area | Verification and remaining work |
|---|---|
| State, events and observations | Physical orders, initial and replacement draws, touched orders, rainbow negatives, turn rotation, empty deck, malformed events and seat-local projection have regression tests. |
| Sampling and simulation | Samples respect visible faces, clue evidence and the physical copy counts. Every simulated actor has a separate replay. Forced first actions share a referee deck. CI requires identical actions, reasons and final scores for five full paired forecasts with the search deadline expired. Live search can finish at different times on each target. |
| H-Group | The port includes public and private elimination, links, projected stacks, finesses, bluffs, chop moves, discard signals, rewinds, clue search and urgent actions. The complete-game and upstream differential suites cover waiting connections and subsequent move selection. |
| Final round | The bounded solver evaluates weighted hidden arrangements from the acting observer, with an optimistic bound and a deadline fallback. Fixtures cover three differently weighted arrangements and last-draw ordering. Strict checks include the final winning play. |
| Browser | Public CI rebuilds the WASM offline from its source archive, exercises a real Chrome worker and compares both compiled targets. See the [benchmark report](benchmarks/README.md) for measured environments, revisions and trial data. |

The [browser releases](https://github.com/Marcos-Montero/will-bot-rs/releases) include the worker, loader and corresponding offline-buildable source archive. CI checks the original upstream suite at its pinned revision, then replays its 169 reconstructible decisions and the 337 additional observers through both compiled targets. See the [fixture eligibility rules](oracle/upstream-suite/README.md).

Release `5e4dc19` uses the same Rust engine and worker as `b9d5de1`. Its
build script resolves a checkout's physical path when rebuilding from vendored
dependencies. A clean clone and an offline build of the source archive produced
identical WASM on macOS, and CI independently checked the same property on
Linux. The release's clean-clone run repeated all 8,203 comparisons. Chrome 159 also ran the official Linux artifact in its module worker and matched every field on those 8,203 turns.
[Linux release artifact, 8,203 pre-turns](oracle/reports/5e4dc19-linux-release-parity.json) · [Local clean build audit](oracle/reports/5e4dc19-expired-deadline.json) · [Linux CI](https://github.com/Marcos-Montero/will-bot-rs/actions/runs/48977535010)

With the endgame deadline expired, the JS reference, native Rust and WASM at
`b9d5de1` agree on all **8,203 pre-turn observations** in the 130 recorded
games, across every supported level, table size and variant. Each comparison
requires an identical physical action, reason code, private possibility and
inference masks, and chop-moved orders. They also agree on **2,043** opening
observations and fixtures, **169** decisions from the upstream suite and
**337** additional nonacting views. Five unforced forecasts on matching deals
finish with the same 347 actions, reasons and final scores. [Full-game audit](oracle/reports/b9d5de1-expired-deadline.json) · [Second seed](oracle/reports/b9d5de1-second-seed.json) · [Upstream results](oracle/reports/b9d5de1-upstream.json) · [Forecast traces](oracle/reports/b9d5de1-paired-forecasts.json)

Six further, independently selected full games contribute **409/409** turns
with all fields matching at the controlled deadline. Two alternative compatible
deals produced identical decisions at every turn, and both compiled targets
rejected all 409 observations containing a hidden face. At the live 30-second
deadline JS returned two different moves and four additional different reasons.
For every one of these six turns the direct JS solver timed out. Raising its
deadline recovered the same move and reason as both Rust targets. The longest
completed JS search took 263 seconds. [Independent review and seat privacy](oracle/reports/b9d5de1-independent-games.json)

At a live 30-second budget, the two compiled targets agreed on every field on
all 8,203 turns. JS matched 8,195 actions, 8,125 reasons and every belief and
chop-move set. On the eight different actions and 70 additional changes of
reason, Rust completed a search and JS used the H-Group fallback. Direct
solver calls confirmed a timeout on all eight different moves and seven of
the 70 reason-only changes. The other 63 were classified by their recorded
reason. [Live comparison](oracle/reports/b9d5de1-full-games.json) · [Deadline classification](oracle/reports/b9d5de1-live-interpretation.json)

When the reference completed its live endgame search, native and WASM
reproduced its physical choice and explanation on all **505** positions in
this corpus. With an actual clock, one engine can finish while another takes
the deadline fallback. See the [solver audit](oracle/reports/b9d5de1-endgames.json), [deadline measurements](oracle/reports/52a6d61-search-budgets.json), and [weighted five-player regression](oracle/reports/95fc257-search-branch.json).

To audit complete games at all supported tables, run the following command after building the CLI and WASM. The script replays the recorded physical histories, caches oracle observations by table, and writes per-field counts and the first disagreement to `audit.json`. Any difference fails the run. Use `--filter base-2p-5c-` to run a single table. Timing figures and sample counts are tied to the revision that produced them.

```sh
node scripts/audit-full.mjs --recorded --combined --budget 0 --cache /tmp/will-bot-audit --seed 1200 --turns 150 \
  --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
```

See LICENSE and NOTICE for upstream credit and the GPLv3 license.
