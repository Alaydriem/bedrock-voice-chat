/**
 * Fails the build when a wiki page is not part of the link graph:
 *   - orphan: no other page links it from its body (the sidebar does not count)
 *   - dead end: its body links no other wiki page
 *   - a redirect points at a missing page or at another redirect
 *   - a page is missing from the sidebar, or listed twice
 *
 * Run after `astro build`, against dist/.
 */
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { join, relative } from 'node:path';

import { analyzeGraph, contentLinks, isRedirectStub, sidebarLinks } from './lib/graph.mjs';

const DIST = fileURLToPath(new URL('../dist', import.meta.url));
const CONFIG = fileURLToPath(new URL('../astro.config.mjs', import.meta.url));
const EXEMPT = ['/wiki/'];

const files = [];
(function walk(dir) {
  for (const entry of readdirSync(dir)) {
    const full = join(dir, entry);
    if (statSync(full).isDirectory()) walk(full);
    else if (entry.endsWith('.html')) files.push(full);
  }
})(join(DIST, 'wiki'));

const pages = new Map();
for (const file of files) {
  const html = readFileSync(file, 'utf8');
  if (isRedirectStub(html)) continue;
  const url = '/' + relative(DIST, file).replace(/\\/g, '/').replace(/index\.html$/, '');
  pages.set(url, contentLinks(html));
}

// The config is read as text. Importing it would load Starlight and Astro.
const config = readFileSync(CONFIG, 'utf8');
const block = config.match(/redirects:\s*\{([\s\S]*?)\n\s*\}/);
const redirects = {};
for (const m of (block?.[1] ?? '').matchAll(/'([^']+)'\s*:\s*'([^']+)'/g)) redirects[m[1]] = m[2];

// A reformatted config (double quotes, another layout) would parse to nothing and
// pass silently. Every redirect entry in the block must be read.
const entries = (block?.[1] ?? '').split('\n').filter((l) => /^\s*['"][^'"]+['"]\s*:/.test(l)).length;
if (!block || entries === 0 || entries !== Object.keys(redirects).length) {
  console.error(`could not read the redirects in astro.config.mjs (${Object.keys(redirects).length} of ${entries} entries)`);
  process.exit(1);
}

const sidebar = sidebarLinks(readFileSync(join(DIST, 'wiki', 'index.html'), 'utf8'));

const r = analyzeGraph({ pages, redirects, sidebar, exempt: EXEMPT });

const report = [
  ['orphan (no inbound link from a page body)', r.orphans],
  ['dead end (no outbound wiki link in the body)', r.deadEnds],
  ['bad redirect', r.badRedirects.map((b) => `${b.from} -> ${b.to} (${b.reason})`)],
  ['not in the sidebar', r.sidebarMissing],
  ['in the sidebar twice', r.sidebarDuplicates],
];

let problems = 0;
for (const [label, items] of report) {
  if (!items.length) continue;
  problems += items.length;
  console.error(`\n${label}:`);
  for (const item of items) console.error(`  ${item}`);
}

if (problems) {
  console.error(`\n${problems} link graph problem(s)`);
  process.exit(1);
}

console.log(`graph ok — ${pages.size} pages, ${Object.keys(redirects).length} redirects`);
