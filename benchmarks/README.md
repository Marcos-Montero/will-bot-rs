# Browser measurement, 12 December 2026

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
