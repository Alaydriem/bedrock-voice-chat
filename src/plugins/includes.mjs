/**
 * Wiki fragments: one markdown file pulled into several pages.
 *
 *   <!-- include:server/java-mod/integrations/_geyser-floodgate.md -->
 *
 * The path is relative to src/content/docs/wiki/. A fragment's file name starts
 * with `_`, so Starlight does not build it as a page of its own.
 *
 * Astro caches a rendered page by its own file's digest, so a fragment edit alone
 * does not re-render the pages that include it. `npm run build` and `npm run dev`
 * pass `--force` to clear that cache. In a running dev server, restart it after
 * editing a fragment.
 *
 * The rendered page gets the fragment through `remarkIncludes`. The raw markdown
 * twins (/wiki/<page>.md and llms-full.txt) serve `entry.body`, which still holds
 * the directive, so they call `expandIncludes` on it.
 */
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

// Resolved from the project root, not import.meta.url: the prerender bundle
// runs this module from dist/.prerender/, where the source tree is not.
// `astro dev` and `astro build` both run from the project root.
const WIKI = join(process.cwd(), 'src', 'content', 'docs', 'wiki') + '/';
const DIRECTIVE = /^<!--\s*include:([\w./-]+)\s*-->$/;
const DIRECTIVE_LINE = /^[ \t]*<!--\s*include:([\w./-]+)\s*-->[ \t]*$/gm;

export function readFragment(path) {
  if (path.includes('..') || !path.split('/').pop().startsWith('_')) {
    throw new Error(`include:${path} must name a fragment file whose name starts with "_"`);
  }
  const text = readFileSync(WIKI + path, 'utf8').replace(/\r\n/g, '\n').trim();
  if (DIRECTIVE_LINE.test(text)) throw new Error(`include:${path} contains an include; fragments do not nest`);
  DIRECTIVE_LINE.lastIndex = 0;
  return text;
}

/** Replaces each directive line in raw markdown with the fragment's text. */
export function expandIncludes(markdown) {
  return markdown.replace(DIRECTIVE_LINE, (_line, path) => readFragment(path));
}

/** Remark plugin: replaces a directive html node with the parsed fragment. */
export function remarkIncludes() {
  const processor = this;
  const walk = (node) => {
    if (!node.children) return;
    node.children = node.children.flatMap((child) => {
      const match = child.type === 'html' && child.value.trim().match(DIRECTIVE);
      if (!match) {
        walk(child);
        return [child];
      }
      return processor.parse(readFragment(match[1])).children;
    });
  };
  return (tree) => walk(tree);
}
