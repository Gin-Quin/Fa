import { getNavigation } from "#lib/docs/pages.server.ts";

import type { LayoutServerLoad } from "./$types";

export const load: LayoutServerLoad = ({ url }) => ({
	navigation: getNavigation(url.pathname.slice(1)),
});
