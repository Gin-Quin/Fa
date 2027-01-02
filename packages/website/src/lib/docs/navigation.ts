/** A part of the sidebar: a title and its pages. */
export type NavigationGroup = { title: string; pages: string[] };

/**
 * The parts of the website reached from the header, each with its own sidebar and its own chain of
 * previous and next pages, in the order of the header.
 * Every Markdown file of the `documentation/` folder must be listed in one of them: the build fails
 * otherwise. Page titles come from the first heading of each Markdown file.
 */
export const books: Array<{ label: string; sections: NavigationGroup[] }> = [
	{
		label: "Docs",
		sections: [
			{
				title: "Getting started",
				pages: [
					"getting-started/introduction",
					"getting-started/installation",
					"getting-started/syntax-basics",
				],
			},
			{
				title: "Values",
				pages: [
					"values/declaring-values",
					"values/numbers",
					"values/booleans",
					"values/strings",
					"values/bytes",
					"values/objects",
					"values/tuples",
					"values/optionals",
					"values/ranges",
					"values/errors",
				],
			},
			{
				title: "Operations",
				pages: [
					"operations/arithmetic",
					"operations/logical",
					"operations/string",
					"operations/json",
					"operations/files",
					"operations/processes",
					"operations/http",
					"operations/destructuring",
				],
			},
			{
				title: "Control flow",
				pages: ["control-flow/conditionals", "control-flow/loops", "control-flow/do"],
			},
			{
				title: "Collections",
				pages: [
					"collections/arrays",
					"collections/inline-arrays",
					"collections/sets",
					"collections/maps",
					"collections/pools",
					"collections/columnars",
					"collections/growing-collections",
					"collections/priority-queues",
				],
			},
			{
				title: "Functions",
				pages: [
					"functions/defining-functions",
					"functions/contracts",
					"functions/function-composition",
				],
			},
			{
				title: "Types",
				pages: [
					"types/declaring-types",
					"types/generics",
					"types/enumerations",
					"types/fields",
					"types/unions",
					"types/operations",
					"types/type-functions",
					"types/type-conversion",
					"types/types-at-runtime",
				],
			},
			{
				title: "Project structure",
				pages: [
					"architecture/overview",
					"architecture/modules",
					"architecture/packages",
					"architecture/workspaces",
					"architecture/configuration",
					"architecture/dependencies",
					"architecture/testing",
					"architecture/hot-reloading",
				],
			},
			{
				title: "Advanced",
				pages: [
					"advanced/memory-management",
					"advanced/owned-references",
					"advanced/relations",
					"advanced/reference-checking",
					"advanced/requirements",
					"advanced/reactivity",
					"advanced/components",
					"advanced/concurrency",
					"advanced/metaprogramming",
					"advanced/structural-typing",
					"advanced/foreign-code",
				],
			},
			{
				title: "Fa for…",
				pages: [
					"fa-for/fa-for-typescript-developers",
					"fa-for/fa-for-rust-developers",
					"fa-for/fa-for-go-developers",
					"fa-for/fa-for-python-developers",
					"fa-for/fa-for-c-developers",
					"fa-for/fa-for-java-developers",
					"fa-for/fa-for-csharp-developers",
				],
			},
		],
	},
	{
		label: "Reference",
		sections: [
			{
				title: "Reference",
				pages: ["reference/language-reference"],
			},
		],
	},
	{
		label: "Guides",
		sections: [
			{
				title: "Guides",
				pages: [
					"guides/hello-world",
					"guides/build-your-application",
					"guides/performance",
					"guides/web-server",
					"guides/build-an-orm",
					"guides/deploy-a-library",
				],
			},
		],
	},
];

/** Every section, in the order of the website. */
export const navigation: NavigationGroup[] = books.flatMap((book) => book.sections);
