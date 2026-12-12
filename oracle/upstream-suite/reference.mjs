// SPDX-License-Identifier: GPL-3.0-only
// Produce input for ../compare.mjs by replaying the browser-adapted JS oracle.
import { createReadStream, createWriteStream, readFileSync } from 'node:fs';
import { once } from 'node:events';
import { createInterface } from 'node:readline';
import { parseArgs } from 'node:util';
import { reference } from '../reference.mjs';

const { values } = parseArgs({ options: {
  input: { type: 'string' }, out: { type: 'string' }, filter: { type: 'string', default: '' }, selection: { type: 'string' },
} });
if (!values.input || !values.out) throw Error('Specify --input observations.ndjson --out expected.ndjson');
const selection = values.selection && new Set(readFileSync(values.selection, 'utf8').trim().split('\n').map(l => JSON.parse(l).id));
const lines = createInterface({ input: createReadStream(values.input), crlfDelay: Infinity });
const output = createWriteStream(values.out);
let count = 0;
for await (const line of lines) {
  if (!line.trim()) continue;
  const row = JSON.parse(line);
  if (!row.id.includes(values.filter) || selection && !selection.has(row.id)) continue;
  selection?.delete(row.id);
  try {
    row.expected = await reference(row.observation);
  } catch (error) {
    throw Error('JS replay of ' + row.id + ' failed', { cause: error });
  }
  if (!output.write(JSON.stringify(row) + '\n')) await once(output, 'drain');
  count++;
}
output.end();
await once(output, 'finish');
if (selection?.size) throw Error('Missing selected cases: ' + [...selection].join(', '));
if (!count) throw Error('No matching cases');
console.error('Replayed ' + count + ' observations using the Finesse JS reference.');
