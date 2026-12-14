/**
 * Fails the build when two copies of one shared block differ.
 * See scripts/lib/shared.mjs for the marker format.
 */
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { join, relative } from 'node:path';

import { compareShared, extractShared } from './lib/shared.mjs';

const ROOT = fileURLToPath(new URL('../src/content/docs/wiki', import.meta.url));

const files = [];
(function walk(dir) {
  for (const entry of readdirSync(dir)) {
    const full = join(dir, entry);
    if (statSync(full).isDirectory()) walk(full);
    else if (entry.endsWith('.md')) files.push(full);
  }
})(ROOT);

const blocks = files.flatMap((f) =>
  extractShared(readFileSync(f, 'utf8'), relative(ROOT, f).replace(/\\/g, '/')),
);
const mismatches = compareShared(blocks);

if (mismatches.length) {
  console.error(`\n${mismatches.length} shared block(s) differ between copies:\n`);
  for (const m of mismatches) console.error(`  shared:${m.name}  in ${m.files.join(', ')}`);
  process.exit(1);
}

console.log(`shared ok — ${blocks.length} blocks`);
