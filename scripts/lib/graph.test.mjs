import { test } from 'node:test';
import assert from 'node:assert/strict';

import { analyzeGraph, contentLinks, isRedirectStub, sidebarLinks } from './graph.mjs';

const page = (body, extra = '') => `<html><body>
<nav class="sidebar" aria-label="Main"><ul><li><a href="/wiki/side/">S</a></li></ul></nav>
<div class="main-pane"><div class="sl-markdown-content"><p><a href="/wiki/body/#anchor">B</a></p><div><a href="/wiki/nested">N</a></div>${body}</div>
<div class="pagination-links"><a href="/wiki/next/">Next</a></div>${extra}</div></body></html>`;

const run = (pages, extra = {}) =>
  analyzeGraph({ pages: new Map(Object.entries(pages)), redirects: {}, sidebar: Object.keys(pages), exempt: [], ...extra });

test('ignores redirect stubs', () => {
  assert.equal(isRedirectStub('<meta http-equiv="refresh" content="0;url=/wiki/x/">'), true);
  assert.equal(isRedirectStub(page('')), false);
});

test('counts only markdown content links', () => {
  assert.deepEqual(contentLinks(page('')), ['/wiki/body/', '/wiki/nested/']);
});

test('reads sidebar links', () => {
  assert.deepEqual(sidebarLinks(page('')), ['/wiki/side/']);
});

test('finds orphans', () => {
  const r = run({ '/wiki/a/': ['/wiki/b/'], '/wiki/b/': ['/wiki/a/'], '/wiki/c/': ['/wiki/a/'] });
  assert.deepEqual(r.orphans, ['/wiki/c/']);
});

test('self link is not inbound', () => {
  const r = run({ '/wiki/a/': ['/wiki/a/', '/wiki/b/'], '/wiki/b/': ['/wiki/c/'], '/wiki/c/': ['/wiki/b/'] });
  assert.deepEqual(r.orphans, ['/wiki/a/']);
});

test('exempt root', () => {
  const r = run({ '/wiki/': ['/wiki/a/'], '/wiki/a/': ['/wiki/b/'], '/wiki/b/': ['/wiki/a/'] }, { exempt: ['/wiki/'] });
  assert.deepEqual(r.orphans, []);
});

test('finds dead ends', () => {
  const r = run({ '/wiki/a/': ['/wiki/b/'], '/wiki/b/': ['/wiki/b/'] });
  assert.deepEqual(r.deadEnds, ['/wiki/b/']);
});

test('link to a non-page does not count as outbound', () => {
  const r = run({ '/wiki/a/': ['/wiki/b/'], '/wiki/b/': ['/wiki/old/'] });
  assert.deepEqual(r.deadEnds, ['/wiki/b/']);
});

test('redirect to missing page', () => {
  const r = run({ '/wiki/a/': [] }, { redirects: { '/wiki/old': '/wiki/gone/' } });
  assert.deepEqual(r.badRedirects, [{ from: '/wiki/old', to: '/wiki/gone/', reason: 'missing' }]);
});

test('redirect chain', () => {
  const r = run({ '/wiki/a/': [] }, { redirects: { '/wiki/one': '/wiki/two/', '/wiki/two/': '/wiki/a/' } });
  assert.deepEqual(r.badRedirects, [{ from: '/wiki/one', to: '/wiki/two/', reason: 'chain' }]);
});

test('redirect with anchor resolves', () => {
  const r = run({ '/wiki/a/': [] }, { redirects: { '/wiki/old': '/wiki/a/#x' } });
  assert.deepEqual(r.badRedirects, []);
});

test('sidebar missing and duplicates', () => {
  const r = run({ '/wiki/a/': [], '/wiki/b/': [] }, { sidebar: ['/wiki/a/', '/wiki/a/'] });
  assert.deepEqual(r.sidebarMissing, ['/wiki/b/']);
  assert.deepEqual(r.sidebarDuplicates, ['/wiki/a/']);
});
