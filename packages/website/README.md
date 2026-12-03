# Fa website

The website of Fa: a landing page, the documentation rendered from the Markdown files of the [`documentation/`](../../documentation) folder, and the articles of the [`articles/`](articles) folder.

It is a [SvelteKit](https://svelte.dev/docs/kit) site, prerendered into static files.

## Commands

```bash
bun install
bun run dev              # http://localhost:8000
bun run build            # prerenders the site into `build/`
bun run deploy           # builds and publishes the static site to Cloudflare Workers
bun run preview          # serves the build
bun run check            # type checks the TypeScript files and the Svelte components
bun run check:snippets   # checks that the Fa snippets of the landing page parse
bun run check:articles   # checks that the score tables of the syntax article match its code
```

## Deployment

The site is hosted as static assets on the `fa` Cloudflare Worker in the
**Matthieu Gindre** account (`gindre.matthieu@gmail.com`). Its deployment settings
are in `cloudflare.config.ts`.

The Worker is available at <https://fa.matthieu-gindre-985.workers.dev>. Its custom
domain is `fa-lang.dev`; DNS must use `kanye.ns.cloudflare.com` and
`sandra.ns.cloudflare.com` (configured at the Porkbun registrar).

Sign in once with `cf auth login`, then run `bun run deploy` from this directory.
The Cloudflare CLI requires Node.js 22.18 or later; the SvelteKit build uses Bun.
`cf deploy build --dry-run` validates the deployment without publishing it.

The entire site is prerendered: no SvelteKit server runs in production. Cloudflare
serves the generated HTML, assets, page data and search index from `build/`.

## How it works

- `src/lib/docs/navigation.ts` lists the pages of the documentation, in the order of the sidebar. Every Markdown file must be listed: the build fails otherwise.
- `src/lib/docs/markdown.server.ts` renders the Markdown at build time, with [unified](https://unifiedjs.com): GitHub-flavored Markdown, `:::tip` callouts, `:::tabs` containers that show one of their code blocks at a time (a tab per language, without JavaScript), `:::formula` containers for a formula (`:fraction[top / bottom]` draws a fraction), heading anchors, and code highlighted by [Shiki](https://shiki.style).
- `src/lib/highlight/fa.tmLanguage.json` is the grammar of Fa used for highlighting.
- `src/lib/styles/tokens.css` is the design system: every color, size, radius, shadow and duration is a CSS variable, with a dark and a light theme.
- `src/lib/landing/` holds the sections of the landing page. Their Fa code is in `snippets.ts`, checked by `bun run check:snippets`.
- `src/lib/articles/articles.ts` lists the articles, with their dates: they are sorted by date, the most recent first. An article is the Markdown file `articles/<slug>.md`, rendered like a documentation page at `/articles/<slug>`: its title is its first heading, its description its first paragraph, and its images are in `static/articles/<slug>/` (`cover.webp` is its cover, 16:9). The articles are not in the search index.
- `scripts/syntaxScore.ts` scores the code blocks of the article about the syntax with the formula of that article. `bun run check:articles` fails when a table of the article does not match its code, and `bun scripts/syntaxScore.ts --print` prints the tables to paste. Its list of operators is the only part counted by hand.
- `/search.json` is the search index, prerendered from every page and loaded the first time the search is opened (<kbd>⌘K</kbd> or <kbd>/</kbd>).
