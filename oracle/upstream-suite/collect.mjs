// SPDX-License-Identifier: GPL-3.0-only
import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { closeSync, existsSync, mkdtempSync, openSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { isDeepStrictEqual, parseArgs } from 'node:util';
import { legal } from './legal.mjs';

export const revision = '7fe96649b09476ed6f5b8f5bd53004ced3b3b396';
const { values } = parseArgs({ options: {
  initializers: { type: 'boolean' }, perspectives: {type:'string'}, diagnostics: {type:'string'}, direct: { type: 'string' }, presets: { type: 'boolean' }, full: { type: 'boolean' }, upstream: { type: 'string' }, out: { type: 'string' }, report: { type: 'string' }, views: { type: 'string' },
} });
if (values.diagnostics && !values.initializers) throw Error('--diagnostics requires --initializers');
if (values.perspectives && !values.initializers) throw Error('--perspectives requires --initializers');
if (values.initializers && !values.presets) throw Error('--initializers requires --presets');
if (values.presets && !values.full) throw Error('--presets requires --full');
if (!values.upstream || !values.out) throw Error('Specify --upstream <git checkout> --out <observations.ndjson>');
const temp = mkdtempSync(join(tmpdir(), 'will-upstream-suite-'));

function patch(path, before, after) {
  const file = join(temp, path), source = readFileSync(file, 'utf8');
  if (source.split(before).length !== 2) throw Error('Expected exactly one instrumentation site in ' + path);
  writeFileSync(file, source.replace(before, () => after));
}

try {
  const archive = execFileSync('git', ['-C', resolve(values.upstream), 'archive', revision, 'src', 'test', 'package.json'], { maxBuffer: 8 * 1024 * 1024 });
  execFileSync('tar', ['-x', '-C', temp], { input: archive });
  // These tests define every variant inline. Block upstream's two import-time
  // catalogue fetches so collection also works offline.
  const variants = join(temp, 'src/variants.js');
  const src = readFileSync(variants, 'utf8');
  const a = src.indexOf('const variants_promise ='), b = src.indexOf('export async function getVariant', a);
  if (a < 0 || b < 0) throw Error('Variant catalog declarations moved');
  writeFileSync(variants, src.slice(0, a) + 'const variants_promise = Promise.resolve([]), colours_promise = Promise.resolve([]);\n' + src.slice(b));

  const helper = 'test/test-utils.js';
  const file = join(temp, helper);
  writeFileSync(file, 'import * as capture from ' + JSON.stringify(new URL('./capture.mjs', import.meta.url).href) + ';\n' + readFileSync(file, 'utf8'));
  if (values.initializers) {
    patch(helper, 'test_options.init(game);', 'capture.initialize(game, test_options.init);');
    patch(helper, 'export function preClue(game, order, clues, fully_known = false) {',
      'export function preClue(game, order, clues, fully_known = false) {\n\tcapture.recordPreClue(game, order, clues);');
  }
  patch(helper, '\n\treturn game;', '\n\tcapture.start(game, hands, test_options, (masked, seat, initialize) => setup(GameClass, masked, {...test_options, ourPlayerIndex:seat, init:initialize ? g => initialize(g, preClue) : test_options.init}), Utils.globals);\n\treturn game;');
  patch(helper, "export function takeTurn(game, rawAction, draw = 'xx') {", "export function takeTurn(game, rawAction, draw = 'xx') {\n\tcapture.before(game);");
  for (const arg of ['action', "{ type: 'draw', playerIndex: state.currentPlayerIndex, order: state.cardOrder + 1, ...identity }",
    "{ type: 'turn', num: state.turn_count, currentPlayerIndex: nextPlayerIndex }"]) {
    patch(helper, 'Object.assign(game, game.handle_action(' + arg + '));', 'capture.act(game, ' + arg + ');');
  }
  patch(helper, 'game.catchup = false;', 'game.catchup = false;\n\tcapture.finish(game);');
  if (values.direct || values.diagnostics) {
    if (!values.full) throw Error('--direct requires --full');
    for (const name of ['h-group', 'playful-sieve', 'ref-sieve']) {
      const file = 'src/conventions/' + name + '.js';
      patch(file, 'return take_action(this);', 'return capture.take(this, () => take_action(this));');
      writeFileSync(join(temp,file), 'import * as capture from ' + JSON.stringify(new URL('./capture.mjs', import.meta.url).href) +
        ';\n' + readFileSync(join(temp,file), 'utf8'));
    }
  }
  if (values.diagnostics) {
    // These five tests directly supply no convention clue/discard callbacks.
    const file = 'test/conventionless/endgame.js', source = readFileSync(join(temp,file), 'utf8');
    const before = 'solve_game(game, PLAYER.ALICE);';
    if (source.split(before).length !== 6) throw Error('Expected five plain solver calls');
    writeFileSync(join(temp,file), 'import * as capture from ' + JSON.stringify(new URL('./capture.mjs', import.meta.url).href) +
      ';' + source.replaceAll(before, 'capture.solve(game, g => solve_game(g, PLAYER.ALICE));'));
  }
  const suites = values.full ? ['h-group', 'playful-sieve', 'ref-sieve', 'conventionless'] : ['h-group'];
  const files = suites.flatMap(suite => readdirSync(join(temp, 'test', suite), { recursive: true })
    .filter(f => f.endsWith('.js')).sort().map(f => 'test/' + suite + '/' + f));
  const raw = join(temp, 'calls.ndjson'), log = openSync(join(temp, 'suite.tap'), 'w');
  const res = spawnSync(process.execPath, ['--test', '--test-reporter=tap', '--test-concurrency=2', ...files], {
    cwd: temp, env: { ...process.env, NO_COLOR: '1', HANABI_LEVEL: '1', WILL_SUITE_CAPTURE: raw, WILL_SUITE_FULL: values.full ? '1' : '0', WILL_SUITE_PRESETS: values.presets ? '1' : '0', WILL_SUITE_INITIALIZERS: values.initializers ? '1' : '0', WILL_SUITE_DIAGNOSTICS: values.diagnostics ? '1' : '0', WILL_SUITE_PERSPECTIVES: values.perspectives ? '1' : '0', WILL_SUITE_DIRECT: values.direct ? '1' : '0' },
    stdio: ['ignore', log, log],
  });
  closeSync(log);
  const tap = readFileSync(join(temp, 'suite.tap'), 'utf8');
  if (res.error || res.status !== 0 || !existsSync(raw)) {
    console.error(tap.split('\n').filter(l => /not ok|error:|failureType:/.test(l)).slice(0, 40).join('\n'));
    throw res.error ?? Error('Upstream suite exited ' + res.status);
  }
  const rejected = {}, setupReasons = {}, output = new Map(), views = new Map(), levels = {}, variantsCount = {};
  const direct = new Map(), perspectives = new Map(), diagnostics = new Map();
  const diagnosticSetups = {}, setupSites = new Set(), setupStates = new Set();
  const initializers = {included:0, excluded:{}, sites:[]};
  const perspectiveSetups = {};
  let setups = 0, eligibleSetups = 0, duplicates = 0;
  const bump = (category, key) => category[key] = (category[key] ?? 0) + 1;
  for (const line of readFileSync(raw, 'utf8').trim().split('\n')) {
    const row = JSON.parse(line);
    if (row.diagnosticSetup) { bump(diagnosticSetups, row.reason); continue; }
    if (row.diagnostic) {
      const o = row.observation;
      const key = row.origin + '/' + row.turn + '/' + o.seat;
      const saved = diagnostics.get(key) ?? {id:'upstream/internal/' + row.origin + '/t' + row.turn + '/s' + o.seat,
        observation:o, fixture:row.fixture, limitation:row.limitation, expected:{}};
      Object.assign(saved.expected, row.expected);
      if (row.originalAction || row.originalSolve) {
        saved.original ??= {};
        if (row.originalAction) saved.original.action = row.originalAction;
        if (row.originalSolve) saved.original.solve = row.originalSolve;
      }
      diagnostics.set(key, saved);
      continue;
    }
    if (row.perspectiveSetup) { bump(perspectiveSetups, row.reason); continue; }
    if (row.setup) {
      setups++;
      setupSites.add(row.origin);
      if (row.setupDigest) setupStates.add(row.setupDigest);
      if (row.excluded) bump(setupReasons, row.excluded); else eligibleSetups++;
      if (row.initializer) {
        if (row.excluded) {
          bump(initializers.excluded, row.excluded);
          initializers.sites.push({origin:row.origin, reason:row.excluded});
        } else initializers.included++;
      }
      continue;
    }
    if (row.excluded) { bump(rejected, row.excluded); continue; }
    const observation = row.observation;
    const problem = legal(observation, row.actor);
    if (problem) { bump(rejected, problem); continue; }
    if (row.direct || row.perspective) {
      const target = row.perspective ? perspectives : direct;
      const key = row.origin + '/' + row.turn + '/' + JSON.stringify(observation);
      const id = 'upstream/' + (row.perspective ? 'perspective/' : 'direct/') + row.origin + '/t' + row.turn + '/s' + observation.seat;
      const saved = target.get(key) ?? { id, observation, expected:{} };
      Object.assign(saved.expected, row.expected);
      target.set(key, saved);
      continue;
    }
    const dest = row.decision ? output : views;
    const hash = createHash('sha256').update(JSON.stringify(observation)).digest('hex');
    const kind = row.adaptations.length ? 'adapted' : 'exact';
    const id = 'upstream/' + kind + '/' + row.origin + '/t' + row.turn + '/s' + observation.seat + '/' + hash.slice(0, 10);
    if (dest.has(hash)) {
      if (row.decision) duplicates++;
      const saved = dest.get(hash);
      if (row.adaptations.length < saved.adaptations.length || row.adaptations.length === saved.adaptations.length && id < saved.id)
        Object.assign(saved, { id, origin: row.origin, turn: row.turn, adaptations: row.adaptations });
      continue;
    }
    dest.set(hash, { id, origin: row.origin, turn: row.turn, actor: row.actor, adaptations: row.adaptations, observation });
  }
  const sorted = set => [...set.values()].sort((a,b) => a.id < b.id ? -1 : a.id > b.id ? 1 : 0);
  const rows = sorted(output);
  const writeRows = (path, records) => writeFileSync(path, records.map(r => JSON.stringify(r)).join('\n') + '\n');
  writeRows(values.out, rows);
  if (values.diagnostics) writeRows(values.diagnostics, sorted(diagnostics));
  if (values.perspectives) writeRows(values.perspectives, sorted(perspectives));
  if (values.direct) writeRows(values.direct, sorted(direct));
  if (values.views) writeRows(values.views, sorted(views));
  for (const { observation } of rows) { bump(levels, observation.level); bump(variantsCount, observation.variant); }
  const fileset = new Set(rows.map(r => r.origin.split(':')[0]));
  initializers.sites.sort((a,b) => a.origin.localeCompare(b.origin));
  const keyOf = row => JSON.stringify([row.observation,row.fixture ?? null], (_,value) =>
    value && typeof value === 'object' && !Array.isArray(value) ?
      Object.fromEntries(Object.keys(value).sort().map(k => [k, value[k]])) : value);
  const unique = (entries, includes = () => true) =>
    new Set([...entries].filter(includes).map(keyOf)).size;
  const literal = [...direct.values(), ...perspectives.values()];
  const synthetic = [...diagnostics.values()];
  const uniqueCounts = {
    upstreamSetupSites:setupSites.size, upstreamInitialObjects:setupStates.size,
    physicalActors:unique(rows), physicalNonactors:unique(views.values()),
    physicalObservations:unique([...rows,...views.values()]),
    originalInMemory:unique(direct.values()), originalActions:unique(direct.values(), r => !!r.expected.action),
    originalWithRedactedInitializers:unique(literal), redactedInitializerViews:unique(perspectives.values()),
    internalViews:unique(synthetic), internalActions:unique(synthetic,r => !!r.expected.action),
    internalSolves:unique(synthetic,r => !!r.expected.solve),
    publicOrInternalObservations:unique([...rows,...views.values(),...synthetic]),
    publicOrInternalOriginalActions:unique([...direct.values(),...synthetic], r => !!r.expected.action),
  };
  const rawChecks = {};
  for (const row of synthetic) for (const [k,v] of Object.entries(row.original ?? {})) {
    const stat = rawChecks[k] ??= {compared:0, same:0};
    stat.compared++;
    if (isDeepStrictEqual(v,row.expected[k])) stat.same++;
  }
  const report = { ...(values.initializers ? {uniqueCounts} : {}), ...(values.diagnostics ? {internalDiagnosticViews:diagnostics.size, diagnosticSetups, rawChecks} : {}), ...(values.perspectives ? {initializerPerspectives:perspectives.size, perspectiveSetups} : {}), ...(values.initializers ? {initializers} : {}), revision, upstreamTestFiles: files.length, upstreamResults: tap.split('\n').filter(l => /^# (tests|pass|fail|skipped|todo) /.test(l)),
    setups, eligibleSetups, setupReasons, excludedSnapshots: rejected, duplicateSnapshots: duplicates, observations: rows.length, levels, variants: variantsCount,
    exact: rows.filter(r => !r.adaptations.length).length, adapted: rows.filter(r => r.adaptations.length).length, filesContributing: fileset.size, otherSeatViews: views.size, directViews: direct.size,
    directActions: [...direct.values()].filter(r => r.expected.action).length };
  if (values.report) writeFileSync(values.report, JSON.stringify(report, null, 2) + '\n');
  console.error(JSON.stringify(report, null, 2));
} finally { rmSync(temp, { recursive: true, force: true }); }
