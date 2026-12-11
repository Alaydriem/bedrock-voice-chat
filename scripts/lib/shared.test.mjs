import { test } from 'node:test';
import assert from 'node:assert/strict';

import { compareShared, extractShared } from './shared.mjs';

const doc = (body) => `# Page\n\n<!-- shared:docker -->\n${body}\n<!-- /shared:docker -->\n\nAfter.\n`;

test('extracts named block', () => {
  const [block] = extractShared(doc('run it'), 'a.md');
  assert.equal(block.name, 'docker');
  assert.equal(block.body, 'run it');
  assert.equal(block.file, 'a.md');
  assert.equal(block.line, 3);
});

test('identical copies pass', () => {
  const blocks = [...extractShared(doc('run it'), 'a.md'), ...extractShared(doc('run it'), 'b.md')];
  assert.deepEqual(compareShared(blocks), []);
});

test('different copies fail', () => {
  const blocks = [...extractShared(doc('run it'), 'a.md'), ...extractShared(doc('run that'), 'b.md')];
  assert.deepEqual(compareShared(blocks), [{ name: 'docker', files: ['a.md', 'b.md'] }]);
});

test('unclosed block throws', () => {
  assert.throws(() => extractShared('<!-- shared:docker -->\nrun it\n', 'a.md'), /a\.md:1.*docker/);
});

test('CRLF equals LF', () => {
  const blocks = [
    ...extractShared(doc('line one\nline two'), 'a.md'),
    ...extractShared(doc('line one\nline two').replace(/\n/g, '\r\n'), 'b.md'),
  ];
  assert.deepEqual(compareShared(blocks), []);
});
