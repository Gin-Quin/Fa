import { getArticles } from "#lib/articles/articles.server.ts";

import type { PageServerLoad } from "./$types";

export const load: PageServerLoad = async () => ({ articles: await getArticles() });
