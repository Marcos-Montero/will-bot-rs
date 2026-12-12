# Will-Bot 1.12.0 behavioral parity

The reference is the engine in upstream commit
`7fe96649b09476ed6f5b8f5bd53004ced3b3b396`, with the Finesse H-Group
reason callback and its browser endgame budget. New conventions, table
options, or changes in playing strength require separate verification.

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

Finesse's Gunpowder rule plays 5 through 1 with inverted physical
multiplicities. At the reference revision Will-Bot uses ascending play stacks
and ordinary multiplicities for White Reversed. A Finesse Gunpowder policy
would be an explicit extension to the upstream behavior.
