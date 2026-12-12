// SPDX-License-Identifier: GPL-3.0-only
// Produce input for ../compare.mjs by replaying the browser-adapted JS oracle.
import { appendFileSync, createReadStream, createWriteStream, readFileSync, writeFileSync } from 'node:fs';
import { once } from 'node:events';
import { createInterface } from 'node:readline';
import { parseArgs } from 'node:util';
import { reference } from '../reference.mjs';

const { values } = parseArgs({ options: {
  input: { type: 'string' }, out: { type: 'string' }, errors: { type: 'string' }, budget: { type: 'string' }, filter: { type: 'string', default: '' }, selection: { type: 'string' },
} });
if (!values.input || !values.out) throw Error('Specify --input observations.ndjson --out expected.ndjson');
const selection = values.selection && new Set(readFileSync(values.selection, 'utf8').trim().split('\n').map(l => JSON.parse(l).id));
const lines = createInterface({ input: createReadStream(values.input), crlfDelay: Infinity });
const output = createWriteStream(values.out);
const budget = values.budget === undefined ? undefined : Number(values.budget);
if (budget !== undefined && (!Number.isSafeInteger(budget) || budget < 0)) throw Error('Invalid search budget');
if (values.errors) writeFileSync(values.errors, '');
let count = 0, failures = 0;
for await (const line of lines) {
  if (!line.trim()) continue;
  const row = JSON.parse(line);
  if (!row.id.includes(values.filter) || selection && !selection.has(row.id)) continue;
  selection?.delete(row.id);
  try {
    row.expected = await reference(row.observation, budget);
    if (budget !== undefined) row.endgameBudgetMs = budget;
  } catch (error) {
    if (!values.errors) throw Error('JS replay of ' + row.id + ' failed', { cause: error });
    appendFileSync(values.errors, JSON.stringify({ ...row, endgameBudgetMs:budget, error:error.message }) + '\n');
    failures++;
    continue;
  }
  if (!output.write(JSON.stringify(row) + '\n')) await once(output, 'drain');
  count++;
}
output.end();
await once(output, 'finish');
if (selection?.size) throw Error('Missing selected cases: ' + [...selection].join(', '));
if (failures) {
  console.error(failures + ' JavaScript reference exceptions; see ' + values.errors);
  process.exitCode = 1;
}
if (!count) throw Error('No matching cases');
console.error('Replayed ' + count + ' observations using the Finesse JS reference.');
