// SPDX-License-Identifier: GPL-3.0-only
// Replay the endgame branches on the pre-turn observations of complete JS games.
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { createReadStream } from "node:fs";
import { readFile, readdir, writeFile } from "node:fs/promises";
import { arch, cpus, platform, release } from "node:os";
import { basename, dirname, join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { pathToFileURL } from "node:url";
import { isDeepStrictEqual, parseArgs } from "node:util";

const { values } = parseArgs({ options: {
  corpus: { type: "string" },
  native: { type: "string", default: "target/release/will-bot" },
  wasm: { type: "string" },
  budget: { type: "string", default: "30000" },
  output: { type: "string" },
  strict: { type: "boolean" },
} });
if (!values.corpus) throw Error("Supply the JS trajectory cache from scripts/audit-full.mjs with --corpus DIR.");
const targetBudgetMs = Number(values.budget);
if (!Number.isSafeInteger(targetBudgetMs) || targetBudgetMs < 0) {
  throw Error("Expected a nonnegative integer for --budget.");
}

const git = (...args) => execFileSync("git", args, { encoding: "utf8" }).trim();
const sha256 = bytes => createHash("sha256").update(bytes).digest("hex");
const sources = ["src", "Cargo.toml", "Cargo.lock", "rust-toolchain.toml"];
const source = createHash("sha256");
for (const name of git("ls-files", ...sources).split("\n").sort()) {
  source.update(name).update("\0").update(await readFile(name)).update("\0");
}

const native = resolve(values.native);
const targets = [{
  name: "native", file: native,
  run: request => JSON.parse(execFileSync(native, [], { input: JSON.stringify(request), encoding: "utf8" })),
}];
if (values.wasm) {
  const wasm = resolve(values.wasm);
  const { loadEngine } = await import(pathToFileURL(join(dirname(wasm), "loader.mjs")));
  const engine = await loadEngine(await readFile(wasm));
  targets.push({ name: "wasm", file: wasm, run: request => engine.decide(request) });
}

const reasons = ["endgame-search", "endgame-clue", "endgame-stall"];
const seeded = /^((?:base|rainbow)-[2-5]p-[45]c-h\d+-s\d+)-t\d+$/;
const games = new Set();
const snapshots = new Map();
const endgames = [];
const files = (await readdir(values.corpus)).filter(name => name.endsWith(".ndjson")).sort();
for (const file of files) {
  const input = createReadStream(join(values.corpus, file));
  for await (const line of createInterface({ input, crlfDelay: Infinity })) {
    if (!line.trim()) continue;
    const { id, observation, expected } = JSON.parse(line);
    const match = seeded.exec(id);
    if (!match) continue;
    const digest = sha256(JSON.stringify([observation, expected.action, expected.reason]));
    if (snapshots.has(id)) {
      if (snapshots.get(id) !== digest) throw Error(`Conflicting reference snapshots for ${id}`);
      continue;
    }
    games.add(match[1]);
    snapshots.set(id, digest);
    if (reasons.includes(expected.reason)) endgames.push({ id, observation, expected });
  }
}
if (!snapshots.size) throw Error("No seeded pre-turn observations in the supplied directory.");
const corpus = createHash("sha256");
for (const id of [...snapshots.keys()].sort()) corpus.update(id).update("\0").update(snapshots.get(id));

const report = {
  revision: git("rev-parse", "HEAD"),
  sourceSha256: source.digest("hex"),
  sourceModified: Boolean(git("status", "--porcelain", "--", ...sources)),
  oracleTree: git("rev-parse", "HEAD:oracle/reference"),
  corpusSha256: corpus.digest("hex"),
  environment: { os: platform(), release: release(), arch: arch(), cpu: cpus()[0]?.model, node: process.version },
  referenceBudgetMs: 30000,
  targetBudgetMs,
  trajectories: games.size,
  observations: snapshots.size,
  endgameObservations: endgames.length,
  targets: {},
};
for (const { name, file, run } of targets) {
  const byReferenceReason = Object.fromEntries(reasons.map(reason => [reason, { turns: 0, actions: 0, reasons: 0, both: 0 }]));
  const differences = [];
  for (const { id, observation, expected } of endgames) {
    const actual = run({ op: "decide", observation, endgameBudgetMs: targetBudgetMs });
    if (actual.error || !actual.action) throw Error(`${id}: ${actual.error ?? "missing action"}`);
    const action = isDeepStrictEqual(expected.action, actual.action);
    const reason = expected.reason === actual.reason;
    const count = byReferenceReason[expected.reason];
    count.turns++;
    count.actions += Number(action);
    count.reasons += Number(reason);
    count.both += Number(action && reason);
    if (!action || !reason) differences.push({ id, expected: { action: expected.action, reason: expected.reason }, actual });
  }
  report.targets[name] = { file: basename(file), sha256: sha256(await readFile(file)), byReferenceReason, differences };
  if (values.strict && differences.length) process.exitCode = 1;
}
const json = JSON.stringify(report, null, 2) + "\n";
if (values.output) await writeFile(values.output, json);
else process.stdout.write(json);
