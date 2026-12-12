# Will-Bot 1.12.0 behavioral parity

The reference is the engine in upstream commit
`7fe96649b09476ed6f5b8f5bd53004ced3b3b396`, with the Finesse H-Group
reason callback and its browser endgame budget. New conventions, table
options, or changes in playing strength require separate verification.

Release 0.2.0 ships the Ubuntu artifact from `d40902d70663378eeb13368f5e3526dd554ce5b2`. For the released bytes, read the [three-target totals](oracle/reports/0.2.0-ci-wasm-parity.md), [Sieve and observer privacy checks](oracle/reports/d40902d-sieve-and-observer-privacy.md), [ordered human review comparison](oracle/reports/633e258-independent-seed-review.md), and [live endgame deadline diagnosis](oracle/reports/369b72a-live-forecast.md). The corpus covers all exercised original test setups and specific seeded trajectories. Real-time results depend on which searches complete within the supplied budget.

| Scope | Verification |
|---|---|
| Physical variants | The catalog regression compares copy counts, every rank and colour clue mask, all valid clues and direct clues for all 2,428 upstream catalog descriptors. |
| H-Group | The deterministic Finesse audit covers 8,203 pre-turns in 130 Base/Rainbow games. The broader suite also compares each observer’s inferred and literal identities, actions, reasons, and chop moves on H-Group levels 1–14. |
| Playful and Referential Sieve | The original fixture suite compares held identities and acting decisions under both conventions. Seeded trajectories also record positions at which the original returns an illegal action or raises an exception. |
| Search and forecast | The bounded endgame solver accepts convention-specific policies. Every acting seat receives its own redacted draw history. Compare identical deadlines separately from wall-clock races. |
| Compiled targets | The browser smoke test compares all fields for four cases spanning three conventions in a real module worker. The strict comparison reports JavaScript/native, JavaScript/WASM and native/WASM separately. |

The full collector executes all 48 original test files. At the pinned revision
600 tests pass and three are skipped in JavaScript. The Rust comparisons below
replay the recorded observations and separately contrast decisions taken by
the original games in memory.

The clean commit `5e4bb29` matched all four fields on all 8,203 pre-turns
from 130 Finesse games. A real Chromium module worker matched the native
output on four tables spanning all three conventions. Both compiled targets
passed the named regressions. [Revisions, scopes and counts](oracle/reports/5e4bb29-finesse-and-worker.json).

The complete audit reconstructs all 599 setup sites exercised upstream,
including 18 that directly mutate internal state. Production builds accept
redacted observations. Only the diagnostic builds enable those 18 original
initializers. The collector produces 696 distinct acting observations and
1,144 nonacting public observations. It separately records in-memory results
from the actual upstream tests. The 31 additional private test states cover
six actual decisions and five solver calls. See the [original-suite
methodology](oracle/upstream-suite/README.md) for deduplication and setup.

At the clean revision `9f27470`, both compiled engines agreed on every compared field in all 696 actor observations, 1,144 nonacting observations, 1,924 in-memory captures and 181 additional perspective captures. See the [machine-readable comparison](oracle/reports/9f27470-original-suite.json).

The public CI publishes the production build and corresponding source after
its offline rebuild and browser-worker test. It then scores the original
fixtures, full seeded games and Finesse integration regressions in separate
jobs. A failing behavioral comparison remains visible on the commit.
Exact search covers win fractions as well as action identity. One contrived
upstream test produces a raw solver weight of 2/1, which is preserved by the
diagnostic regression. The ordinary Finesse score bars use observed rollout
frequencies.

## Reproduce

Run the build and worker commands in README. To exercise the expanded physical
model and seeded H-Group comparison, run the following from the checkout.

```sh
curl -fsSL https://raw.githubusercontent.com/Hanabi-Live/hanabi-live/d3151f30e4a844aa3fb7d04f852de729bc337ad0/packages/game/src/json/variants.json -o /tmp/will-variants.json
WILL_VARIANT_CATALOG=/tmp/will-variants.json cargo test --locked --test variant-model complete_upstream_catalog -- --ignored
node oracle/upstream-profiles.mjs --turns 10 --levels 1,5 --players 2,4,6 \
  --variant base6,black5,white5,rainbow5,prism5,pink5,brown5,black6,white6,prism6,pink6,brown6 >/tmp/hgroup.ndjson
node oracle/compare.mjs --combined --input /tmp/hgroup.ndjson --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
node oracle/upstream-profiles.mjs --turns 16 --seed 4187,50793 --players 2,3,5 \
  --variant base,rainbow5 --convention PlayfulSieve,RefSieve --errors /tmp/sieve-js-errors.ndjson >/tmp/sieve.ndjson
node oracle/compare.mjs --combined --input /tmp/sieve.ndjson --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
```

[Original-suite collection and comparison](oracle/upstream-suite/README.md)
covers the independent setup corpus. For example, Playful Sieve JS raises a
read-only Card assignment in the two-player Base opening with seed 81001
at turn 8. The generator records the exact input and continues with the next
game when an errors path is supplied. The paired comparisons count only turns
where the reference returned an action.

## Finesse Gunpowder

The Finesse extension accepts `variant: "gunpowder"` for six suits and
`variant: "rainbow-gunpowder"` for seven. Set `convention: "FinesseGunpowder"`
or omit the convention. The policy plays cards proven playable by clues and
remaining copies, gives clues that identify playable cards, and prefers
demonstrably safe discards. Its decisions are independent of H-Group level.

Indices 0–4 are red, yellow, green, blue and white. Gunpowder occupies the last
suit. Rainbow occupies index 5 when present. Gunpowder receives printed rank
clues and plays 5, 4, 3, 2, 1, with three copies of 5 and one copy of 1.
Completing the run refunds one clue. Only the five ordinary colours can be
given as colour clues. Rainbow matches each of them and Gunpowder matches none.

`decide`, `candidates`, `inspect`, `inspect-conventions`, `analyze`, `sample` and
`simulate` use the standard event and action shapes. Belief masks use up to 35
bits and serialize as exact JSON numbers. JavaScript consumers can use
`BigInt(mask)` for bit operations. Seven-suit draw orders run from 0 to 69.
Rollouts rebuild each seat's redacted history from the same sampled deck.

At engine revision `369b72a`, the native binary and WASM agreed on actions and
reasons for 1,397 turns and matched the Finesse referee's final scores on all
16 full games, including eight forced opening plays, at tables of 2, 3, 5 and
6. Four Rust regressions cover printed rank and colour clues, the final clue
refund, perfect scores of 30 and 35, and order 69. To repeat the physical
comparison, supply a Finesse web checkout with its npm dependencies installed.

```sh
cargo test --locked --test finesse-gunpowder
node oracle/finesse-gunpowder.mjs --finesse /path/to/finesse-web \
  --native target/release/will-bot --wasm dist/will_bot_rs_bg.wasm
```
