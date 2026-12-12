/**
 * Pure functions behind check-graph.mjs. They take HTML strings and plain data,
 * never the file system, so the tests can feed them small fixtures.
 */

const WIKI_HREF = /href="(\/wiki\/[^"#?]*)(?:[#?][^"]*)?"/g;

/** Trailing slash, no fragment. `/wiki/a` and `/wiki/a/#x` both become `/wiki/a/`. */
export function normalize(href) {
  return href.endsWith('/') ? href : `${href}/`;
}

function hrefs(html) {
  return [...html.matchAll(WIKI_HREF)].map((m) => normalize(m[1]));
}

/** Astro writes each redirect as a tiny page with a meta refresh. It is not a page. */
export function isRedirectStub(html) {
  return /http-equiv="refresh"/i.test(html);
}

/**
 * The inner HTML of the first element whose opening tag matches `open`, found by
 * counting nested tags of the same name. Returns '' when there is no match.
 */
function element(html, open, tag) {
  const start = html.search(open);
  if (start === -1) return '';
  const tags = new RegExp(`<${tag}\\b|</${tag}>`, 'g');
  tags.lastIndex = start;
  let depth = 0;
  for (let m = tags.exec(html); m; m = tags.exec(html)) {
    depth += m[0].startsWith('</') ? -1 : 1;
    if (depth === 0) return html.slice(start, m.index);
  }
  return html.slice(start);
}

/**
 * Wiki links in the page body only. The sidebar, the table of contents and the
 * prev/next pagination sit outside `.sl-markdown-content`, and counting them would
 * make every page look linked.
 */
export function contentLinks(html) {
  return hrefs(element(html, /<div class="sl-markdown-content"/, 'div'));
}

/** Wiki links in Starlight's main sidebar, in order. */
export function sidebarLinks(html) {
  return hrefs(element(html, /<nav[^>]*aria-label="Main"/, 'nav'));
}

/**
 * @param {{ pages: Map<string, string[]>, redirects: Record<string, string>,
 *           sidebar: string[], exempt: string[] }} input
 *   `pages` maps every real page URL to the wiki links in its body.
 */
export function analyzeGraph({ pages, redirects, sidebar, exempt }) {
  const inbound = new Map([...pages.keys()].map((url) => [url, 0]));
  const deadEnds = [];

  for (const [url, links] of pages) {
    // Only links that reach a real page count. A link to a redirect or a missing
    // page leaves the reader at a dead end too.
    const out = links.filter((l) => l !== url && pages.has(l));
    if (out.length === 0) deadEnds.push(url);
    for (const link of new Set(out)) {
      if (inbound.has(link)) inbound.set(link, inbound.get(link) + 1);
    }
  }

  const orphans = [...inbound]
    .filter(([url, n]) => n === 0 && !exempt.includes(url))
    .map(([url]) => url);

  const sources = new Set(Object.keys(redirects).map(normalize));
  const badRedirects = [];
  for (const [from, rawTo] of Object.entries(redirects)) {
    if (!rawTo.startsWith('/wiki/')) continue;
    const to = normalize(rawTo.split('#')[0]);
    if (sources.has(to)) badRedirects.push({ from, to, reason: 'chain' });
    else if (!pages.has(to)) badRedirects.push({ from, to, reason: 'missing' });
  }

  const seen = new Map();
  for (const link of sidebar) seen.set(link, (seen.get(link) ?? 0) + 1);
  const sidebarMissing = [...pages.keys()].filter((url) => !seen.has(url));
  const sidebarDuplicates = [...seen].filter(([, n]) => n > 1).map(([url]) => url);

  return {
    orphans: orphans.sort(),
    deadEnds: deadEnds.sort(),
    badRedirects,
    sidebarMissing: sidebarMissing.sort(),
    sidebarDuplicates: sidebarDuplicates.sort(),
  };
}
