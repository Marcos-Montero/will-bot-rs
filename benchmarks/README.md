# Browser measurement, 12 December 2026

The [full-game score and decision latency table](d40902d-score-matrix/README.md) covers 192 completed games on two to five seats across the four Finesse variants. It includes every measured turn, seeds and the two attempts excluded from the paired comparison.

## Released Ubuntu WASM on Android

On a physical Pixel 11 Pro running Android 17 and Chrome Mobile 158, median opening decisions took 185.6 ms with JS and 213.2 ms with WASM. The first populated Finesse histogram took 4067.4 ms with JS and 506.9 ms with WASM. Two ten-second opening trials returned 8 and 5 scores in JS and 72 and 72 in WASM. The four-seat final round took a median 881.0 ms to decide in JS and 282.4 ms in WASM. [Physical device, timing conditions and raw trials](d40902d-pixel-11-pro.md).

## Released Ubuntu WASM on desktop

Chromium 152 ran the published 0.2.0 module on macOS 26.5.2, Apple M3 Pro, with 12 logical CPUs. Its WASM SHA-256 was `be9fe32178c990bc26d3ab4b713ece725f240348bc9d300e60a3898a90feac56`. Workers used the same deals and alternated engine order. Conformance tests ran on this host during measurement.

| Position | Engine | Median decision (ms) | First completed score (ms) | Completed scores in ten seconds |
|---|---|---:|---|---|
| Base H1 opening, 2 seats | JS | 40.0 | 936.8, 1228.4 | 11, 9 |
| Base H1 opening, 2 seats | WASM | 26.2 | 97.7, 114.3 | 99, 88 |
| Base H5 final round, 4 seats | JS | 512.7 | 1692.4, 1627.8 | 6, 6 |
| Base H5 final round, 4 seats | WASM | 68.3 | 152.4, 125.3 | 89, 91 |

The first populated React histogram took 1125.7, 551.8, 650.4 ms with JS and 275.9, 31.3, 38.0 ms with WASM. The second opening deal scored 22 in JS and 23 in Rust with a 100 ms solver budget. All final-round forecasts scored 18. [Opening measurements](d40902d-desktop-opening.json) · [Final round](d40902d-desktop-last-round.json) · [React histogram](d40902d-desktop-react-histogram.json) · [Same-position deadline diagnosis](../oracle/reports/369b72a-live-forecast.md)

## Physical Android browser at 369b72a

Chrome Mobile 158 on a Google Pixel 11 Pro running Android 17 completed the same three benchmarks as desktop. Median opening decisions took 175.3 ms in JS and 1425.8 ms in WASM. In the final round those medians were 826.7 ms and 297.9 ms. The median time to the first nonempty React histogram was 1316.7 ms in JS and 209.7 ms in WASM. The complete trial results include ten-second intervals in which JS completed zero simulations. [Mobile measurements and trial conditions](369b72a-pixel-11-pro.md).

## Desktop browser at 369b72a

Chromium 152 ran the clean build on macOS 26.5.2, Apple M3 Pro, with 12 logical CPUs. Trials alternated engine order, used the same seeded deals and ran in fresh workers. Other conformance checks ran on this host. Each forecast trial ran for ten seconds.

| Position | Engine | Median decision (ms) | First completed score (ms) | Completed scores in ten seconds |
|---|---|---:|---|---|
| Base H1 opening, 2 seats | JS | 39.1 | 899.2, 984.8 | 11, 10 |
| Base H1 opening, 2 seats | WASM | 24.9 | 94.8, 69.7 | 100, 100 |
| Base H5 final round, 4 seats | JS | 499.0 | 1652.6, 2013.8 | 6, 5 |
| Base H5 final round, 4 seats | WASM | 65.8 | 151.2, 133.9 | 87, 85 |

The first populated React histogram took 1145.8, 563.8, 660.2 ms with JS and 274.6, 31.8, 45.0 ms with WASM. The Finesse integration used the same clean Rust revision. With the live 100 ms search budget, the second opening deal produced 22 in JS and 23 in WASM. Both returned 18 on every sampled final round. [Opening measurements](369b72a-opening.json) · [Final round](369b72a-last-round.json) · [React histogram](369b72a-react-histogram.json)

## Browser results at 26fd2fe

Chromium 152 ran the clean macOS build in module workers on an Apple M3 Pro
with 12 logical CPUs. These runs used the upstream-profile development branch.
Each decision started in a fresh worker. The two ten-second trials used the same
compatible deals and alternated engine order. Other conformance jobs ran
on this host during the measurement.

| Position | Engine | Median decision | First completed score | Simulations in ten seconds |
|---|---|---:|---:|---:|
| Base H1 opening, 2 seats | JS | 42.0 ms | 937.6 ms, 916.4 ms | 11, 11 |
| Base H1 opening, 2 seats | WASM | 26.4 ms | 92.4 ms, 69.3 ms | 100, 100 |
| Base H5 final round, 4 seats | JS | 505.0 ms | 1613.8 ms, 1616.4 ms | 6, 6 |
| Base H5 final round, 4 seats | WASM | 67.9 ms | 156.8 ms, 128.9 ms | 89, 90 |

The first populated React histogram appeared after 1138.8 ms, 562.5 ms, 619.2 ms on
JS and 272.9 ms, 33.7 ms, 38.1 ms on WASM. The Finesse app used revision `847be0d`
with the clean `26fd2fe` package staged locally. The second opening deal scored 22 in JS and 23 in WASM with the
100 ms live search deadline. Both returned 18 on every sampled final
round. Individual seeds, decisions,
scores and browser information appear in the
[opening](26fd2fe-opening.json), [final round](26fd2fe-last-round.json)
and [React histogram](26fd2fe-react-histogram.json) measurements. No physical
mobile device was connected. The Android emulator was in an existing session
and the iOS simulator was reserved for another project.

## Browser results at 5e4dc19

Chromium 152 on macOS 26.5.2, Apple M3 Pro, 12 logical CPUs, loaded the Linux release in a browser worker. Each engine saw the same position and physical decks, with a 30-second decision budget and 100 ms per simulated turn. Engine order alternated. Decision trials used fresh workers. Other verification jobs ran on this host.

| Position | Engine | Median decision | First completed score, two trials | Completed in ten seconds |
|---|---|---:|---:|---:|
| Base H1 opening, 2 seats | JS | 33.5 ms | 929.8, 921.7 ms | 11, 11 |
| Base H1 opening, 2 seats | WASM | 22.3 ms | 85.6, 59.7 ms | 114, 116 |
| Base H5 empty deck, 4 seats | JS | 487.1 ms | 1,625.2, 1,628.0 ms | 6, 6 |
| Base H5 empty deck, 4 seats | WASM | 50.5 ms | 114.8, 93.0 ms | 125, 126 |

With the live 100 ms forecast budget, the first five opening scores were 16, 22, 12, 20, 17 in JS and 16, 23, 12, 20, 17 in WASM. All sampled final-round forecasts scored 18. The first populated React histogram appeared after 1,135.3, 539.6, 603.8 ms for JS and 243.9, 25.0, 32.1 ms for WASM. Each paired trial used the production sampler with the same seed and physical deal in both engines. Seat privacy in six independent games and the paired-action tests are described in the engine's [differential reports](../oracle/README.md).

[Opening measurements](5e4dc19-opening.json) · [Final-round measurements](5e4dc19-last-round.json) · [First React histogram](5e4dc19-react-histogram.json) · [Downloadable build and corresponding source](https://github.com/Marcos-Montero/will-bot-rs/releases/tag/v0.1.0)

The Android 16 emulator was in use during acquisition. The iOS simulator was reserved for another project. Mobile-browser measurements remain open.

## Browser results at fc94818

Chromium 152 ran the Linux CI WASM and the JS 1.12.0 worker on macOS 26.5.2, Apple M3 Pro, 12 logical CPUs. Trials alternated worker order, used the same seeded deals and ran while differential tests were active. The decision column gives the median of three fresh workers. The other columns retain both ten-second trials.

| Position | Engine | Decision | First simulated score | Completed in ten seconds |
| --- | --- | ---: | ---: | ---: |
| Base H1 opening, 2 seats | JS | 35.0 ms | 935.3, 936.4 ms | 11, 11 |
| Base H1 opening, 2 seats | WASM | 20.3 ms | 84.1, 60.7 ms | 114, 115 |
| Base H5 empty deck, 4 seats | JS | 533.8 ms | 1,736.5, 1,674.2 ms | 6, 6 |
| Base H5 empty deck, 4 seats | WASM | 53.8 ms | 116.0, 94.7 ms | 121, 122 |

On the second of the first five opening deals, JS scored 22 and WASM 23 with the live 100 ms search budget. The other four scores matched, and all final-round forecasts scored 18. The first populated React histogram appeared after 1,165.1, 565.4 and 727.0 ms in JS and 249.2, 31.8 and 89.0 ms in WASM. The forecast worker and the component reports measure different entry points. [Opening trials](fc94818-opening.json) · [Final-round trials](fc94818-last-round.json) · [React trials](fc94818-react-histogram.json) · [CI browser build and source](https://github.com/Marcos-Montero/will-bot-rs/releases/tag/v0.1.0-preview.6)

## Browser results at 23274e6

Chromium 152 on macOS 26.5.2 (Apple M3 Pro, 12 logical CPUs) ran the Linux
CI WASM in a module worker. The JS worker used Will-Bot 1.12.0. Both engines
received the same observations and sampled deck sequence. Other migration
tests were active on the machine. Each decision is the median of three fresh
workers. Each forecast trial ran for ten seconds.

| Position | Engine | Decision | First full score, two trials | Completed games, two trials |
|---|---|---:|---:|---:|
| H1 base, 2 seats, opening | JS | 37.4 ms | 938.9, 971.6 ms | 11, 11 |
| H1 base, 2 seats, opening | WASM | 20.6 ms | 69.0, 52.8 ms | 103, 104 |
| H5 base, 4 seats, empty deck | JS | 525.1 ms | 1,736.0, 1,753.6 ms | 6, 6 |
| H5 base, 4 seats, empty deck | WASM | 61.4 ms | 166.1, 89.8 ms | 141, 142 |

Opening scores for the first five deals were 16, 22, 12, 20, 17 in JS and
16, 23, 12, 20, 17 in WASM. At the second deal's turn 61 the 100 ms search
in JS fell back to a chop discard while WASM completed its clue search. With
the deterministic fallback the five complete trajectories and scores matched
in both compiled targets. Every measured last-round continuation scored 18.
[Opening trials](23274e6-opening.json) · [Final-round trials](23274e6-last-round.json) · [Forecast traces](../oracle/reports/23274e6-paired-forecasts.json)

In the Finesse React component, the first nonempty histogram appeared at
755.4, 1,424.9 and 989.7 ms in JS and 49.1, 45.9 and 55.0 ms in WASM.
The same three seeds were used for each engine. This includes worker loading,
a complete simulation, message delivery and the React DOM update. The
available Android emulator remained occupied during the mobile measurement
attempt. [React trials](23274e6-react-histogram.json) · [Matching downloadable binaries and source](https://github.com/Marcos-Montero/will-bot-rs/releases/tag/v0.1.0-preview.4)

## Browser results at 2fbce8f

Measured on 2026-12-12 on an Apple M3 Pro running macOS 26.5.2, with Chromium
152 reporting 12 logical CPUs. The browser loaded the Linux CI WASM into a
module worker. Each decision cell is the median of three new workers. Each
forecast cell shows two trials with the same physical deal sequence and a
10-second window. Other migration tests were running on the host.

| Position | Engine | Decision | First full score | Completed games / 10 s |
|---|---|---:|---:|---:|
| H1 base, 2 seats, opening | JS | 34.1 ms | 931.9, 919.9 ms | 11, 11 |
| H1 base, 2 seats, opening | WASM | 18.2 ms | 92.0, 80.4 ms | 59, 59 |
| H5 base, 4 seats, empty deck | JS | 502.6 ms | 1661.9, 1684.0 ms | 6, 6 |
| H5 base, 4 seats, empty deck | WASM | 43.3 ms | 99.1, 83.2 ms | 141, 142 |

Both engines chose the same opening action. The first five opening
continuations scored 16, 22, 12, 20, 17 in JS and 16, 23, 12, 20, 21 in WASM.
Every measured final-round continuation scored 18. These counts describe the
two implementations at this revision and include their search fallbacks.
[Opening trials](2fbce8f-opening.json) · [Final-round trials](2fbce8f-last-round.json)

In the Finesse React component, the first histogram appeared after 572.8,
1082.3 and 267.0 ms for JS and 36.6, 34.1 and 37.5 ms for WASM. This exercised
the normal sampler and component commit, with separate deals per trial.
The Android 16 emulator remained occupied after an additional 60-second
acquisition attempt. [React trials](2fbce8f-react-histogram.json) ·
[Downloadable artifact and matching source](https://github.com/Marcos-Montero/will-bot-rs/releases/tag/v0.1.0-preview.2)


## Revision 38bb263

Chromium 152 ran in T3 on an Apple M3 Pro with macOS 26.5.2. Each engine had
a fresh worker and the same deterministic sequence of referee deals. Timing
starts before worker creation. Decision latency is the median of three trials.
Each first-score and throughput column gives both trials in measurement order.

| Position | Engine | Decision | First score | Complete games in 10 s |
| --- | --- | ---: | ---: | ---: |
| H1 base, 2 seats, opening | JS | 31.1 ms | 891.7, 881.1 ms | 12, 12 |
| H1 base, 2 seats, opening | WASM | 14.9 ms | 32.8, 23.4 ms | 67, 67 |
| H5 base, 4 seats, empty deck | JS | 472.7 ms | 1,566.3, 1,610.6 ms | 6, 6 |
| H5 base, 4 seats, empty deck | WASM | 20.7 ms | 42.3, 32.3 ms | 491, 492 |

Both engines opened with a rank-two clue, reason `full-tokens`. Their first
five opening rollouts scored 16, 22, 12, 20, 17 in JS and 8, 22, 23, 23, 20 in
WASM, so throughput still reflects different continuation policies. The final
round begins at score 17 with four turns left and a fully dealt 50-card deck.
Both selected physical order 46, reason `last-turn-risk`, and scored 18 in
each reported rollout of the same synthetic deal. Timings include the
production per-turn endgame budgets of 30 seconds for decisions and 100 ms
for simulated continuations. [Opening trials](38bb263-opening.json) ·
[Final-round trials](38bb263-last-round.json)

A separate Finesse test mounted the production React histogram component and
measured the first DOM commit showing a completed simulation. It used the
same visible H1 opening, the normal sampler in each engine, and the Linux CI
WASM. JS took 676.5, 402.3 and 605.6 ms (median 605.6 ms). WASM took 701.8,
110.8 and 188.8 ms (median 188.8 ms). These trials include variation from
different sampled hidden hands. From the integration checkout, run
`npm run build:will` and `node scripts/bench-will-first-frame.mjs`, then open
the printed URL. [Component trials](38bb263-react-histogram.json)

Build a clean checkout of `38bb26338fa87456199bba1317525ca824e0a9ac` using
the commands below. Run the current benchmark harness with `WILL_BOT_DIST`
set to that checkout's absolute `dist` directory. Run
`node scripts/benchmark/serve.mjs` for the opening and
`node scripts/benchmark/serve.mjs --last-round` for the empty deck.
The macOS build's WASM SHA-256 is
`2ae92bc3658b3ee598438f8767d5e42f6a34cf437acb429436ff97780c0e6af6`.
The archived Linux artifact's WASM SHA-256 is
`dbf235dd9817d531d5617a76f6b49247e87e4cd3d18cb7bb8676d2fd1e2e4e0a`.
The native and WASM results agreed on all 281 observations in the clean
checkout's two-turn matrix. JS matched 203 actions, 230 reasons, 253 belief
snapshots and 281 chop-move sets. All comparisons matched together on 188
observations. [CI run and artifacts](https://github.com/Marcos-Montero/will-bot-rs/actions/runs/48954330537)

## Revision 6238b2a

Built from a clean public checkout of `6238b2a7fa3cab759c1166c2b6632a2ad2cded07`.
Chromium 152 ran in T3 on an Apple M3 Pro with macOS 26.5.2 (build 25F84).
The browser reported 12 hardware threads. Each engine ran alone, in a fresh
module worker, over loopback HTTP. Bundling used esbuild 0.28.2 for the
reference and wasm-bindgen 0.2.130 for the release-mode Rust build.

| Engine | Decision latency, median of three | First completed score, two trials | Complete simulations received within 10 seconds |
| --- | ---: | ---: | ---: |
| Adapted JS 1.12.0 | 32.3 ms | 921.3 ms, 897.9 ms | 11, 11 |
| Rust 0.1.0 WASM at 6238b2a | 13.0 ms | 19.4 ms, 14.2 ms | 132, 132 |

Time starts when the page creates each worker. The first score is when
the page receives the first histogram sample. Painting the game UI is outside
this measurement. The test uses a synthetic H1 base opening with two seats,
five cards per hand and a fixed visible hand. A shared deterministic shuffle
produces the same compatible deals in the same order, starting at seed
122506. The worker runs each deal through to its final score, with a 100 ms
search budget per simulated turn. Runs alternate engine order, retaining the
browser's normal module and compiler caches.

The engines took different actions. JS clued rank two to seat one with
`full-tokens`. Rust clued rank five with `save`. Scores for the first five
matched deals were 16, 22, 12, 20, 17 in JS and 21, 23, 23, 23, 21 in Rust.
The decision and throughput figures include the effect of this behavioral difference. Changes to convention
interpretation and search can change both speed and scores. The raw action,
reason, timings and score samples are in [the trial log](6238b2a-chromium-macos.json).

## Reproduce

From the repository root with the pinned Rust toolchain, Node 24+, Python 3,
and wasm-bindgen-cli 0.2.130 installed.

```sh
git checkout 6238b2a7fa3cab759c1166c2b6632a2ad2cded07
cargo test --locked
cargo build --locked --release --bin will-bot
scripts/build-wasm.sh
node scripts/browser-smoke.mjs
node scripts/benchmark/serve.mjs
```

Open the loopback URL printed by the server, keep the page foregrounded until
the JSON report appears, and stop the server. The first serve run needs npm
access for pinned esbuild. The native/worker smoke check also passed in
headless Chrome 159 on the same host. The clean-checkout WASM's SHA-256
was `99c76dfff795a4862800d73373a00a44d707f9e10bf2b61eab75b3f355a8684b`.

Rebuilding from the bundled source on macOS with `CARGO_NET_OFFLINE=true`
produced that same WASM digest. The Linux CI build uses host-dependent
Rust code generation and has SHA-256
`6c340bbb96ad29fdf788bd87868be675b0eada4405bf0b4ebcc32ef5a489a0ed`.
Both builds packaged identical source archives, SHA-256
`8c6f6223ac6f7b671c6ac1d5d864d4863fa066bd89d7b885a1e1f881b6b7ce40`.
The actual CI module worker was also exercised in desktop Chromium 152.
[CI artifact](https://github.com/Marcos-Montero/will-bot-rs/actions/runs/48953068352/artifacts/16607847225)

Mobile figures are pending. The Android 16 emulator was held by another
session throughout the 30-second acquisition attempt. The only other local
device was an iOS simulator labeled for another project's exclusive tests.
