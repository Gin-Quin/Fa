import { error } from "@sveltejs/kit";

import { getArticle } from "#lib/articles/articles.server.ts";
import { articles } from "#lib/articles/articles.ts";

import type { EntryGenerator, PageServerLoad } from "./$types";

export const entries: EntryGenerator = () => articles.map(({ slug }) => ({ slug }));

export const load: PageServerLoad = async ({ params }) => {
	const article = await getArticle(params.slug);
	if (!article) {
		error(404, "This article does not exist");
	}
	return { article };
};
