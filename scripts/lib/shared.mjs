/**
 * Shared blocks are plain markdown copied into several pages, wrapped in
 *   <!-- shared:<name> --> … <!-- /shared:<name> -->
 * Every copy of one name must be identical. The wiki serves raw markdown twins,
 * so an imported partial is not an option.
 */

const OPEN = /^<!--\s*shared:([\w-]+)\s*-->\s*$/;
const CLOSE = /^<!--\s*\/shared:([\w-]+)\s*-->\s*$/;

/** @returns {{name: string, body: string, file: string, line: number}[]} */
export function extractShared(text, file) {
  const lines = text.replace(/\r\n/g, '\n').split('\n');
  const blocks = [];
  let open = null;

  lines.forEach((line, index) => {
    const start = line.match(OPEN);
    const end = line.match(CLOSE);
    if (start) {
      if (open) throw new Error(`${file}:${index + 1}: shared:${start[1]} opened inside shared:${open.name}`);
      open = { name: start[1], file, line: index + 1, body: [] };
    } else if (end) {
      if (!open || open.name !== end[1]) throw new Error(`${file}:${index + 1}: /shared:${end[1]} has no matching open`);
      blocks.push({ name: open.name, body: open.body.join('\n'), file, line: open.line });
      open = null;
    } else if (open) {
      open.body.push(line);
    }
  });

  if (open) throw new Error(`${file}:${open.line}: shared:${open.name} is never closed`);
  return blocks;
}

/** One entry for each name whose copies differ, listing every file that holds it. */
export function compareShared(blocks) {
  const byName = new Map();
  for (const b of blocks) {
    if (!byName.has(b.name)) byName.set(b.name, []);
    byName.get(b.name).push(b);
  }
  const mismatches = [];
  for (const [name, copies] of byName) {
    if (new Set(copies.map((c) => c.body)).size > 1) {
      mismatches.push({ name, files: copies.map((c) => c.file) });
    }
  }
  return mismatches;
}
