import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { renderMarkdown } from "#lib/docs/markdown.server.ts";

import { articles } from "./articles.ts";

/** Renders an article. The website is built from `packages/website`. */
export async function getArticle(slug: string) {
	const article = articles.find((candidate) => candidate.slug === slug);
	if (!article) {
		return undefined;
	}
	const source = readFileSync(resolve(process.cwd(), "articles", `${slug}.md`), "utf-8");
	const { sections: _, ...rendered } = await renderMarkdown(source);
	return { ...article, ...rendered, cover: `/articles/${slug}/cover.webp` };
}

/** The articles without their content, for the list. */
export async function getArticles() {
	const all = await Promise.all(articles.map((article) => getArticle(article.slug)));
	return all.map((article) => {
		const { html, toc: _toc, ...summary } = article!;
		// ponytail: 230 words a minute, code blocks included
		const words = html
			.replace(/<[^>]*>/g, " ")
			.split(/\s+/)
			.filter(Boolean).length;
		return { ...summary, minutes: Math.max(1, Math.round(words / 230)) };
	});
}
