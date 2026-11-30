<script lang="ts">
	import "#lib/styles/prose.css";

	import { formatDate } from "#lib/articles/formatDate.ts";
	import Footer from "#lib/components/Footer.svelte";
	import Header from "#lib/components/Header.svelte";
	import Icon from "#lib/components/Icon.svelte";
	import { copyCode } from "#lib/docs/copyCode.ts";
	import TableOfContents from "#lib/docs/TableOfContents.svelte";

	import type { PageData } from "./$types";

	let { data }: { data: PageData } = $props();

	const article = $derived(data.article);
</script>

<svelte:head>
	<title>{article.title} · Fa</title>
	<meta name="description" content={article.description} />
	<meta property="og:type" content="article" />
	<meta property="og:title" content={article.title} />
	<meta property="og:description" content={article.description} />
	<meta property="og:image" content={article.cover} />
	<meta property="article:published_time" content={article.date} />
</svelte:head>

<Header />

<main class="page">
	<article>
		<header>
			<a class="back" href="/articles"><Icon name="arrowLeft" size={14} /> Articles</a>
			{#if article.series}<p class="series">{article.series}</p>{/if}
			<h1>{article.title}</h1>
			<time datetime={article.date}>{formatDate(article.date)}</time>
			<img class="cover" src={article.cover} alt="" width="1600" height="900" />
		</header>

		<!-- the HTML is rendered at build time from the Markdown file of the article -->
		<div class="prose" role="presentation" onclick={copyCode}>{@html article.html}</div>
	</article>

	<aside class="toc">
		<TableOfContents entries={article.toc} />
	</aside>
</main>

<Footer />

<style>
	.page {
		display: grid;
		grid-template-columns: minmax(0, var(--width-prose)) var(--width-toc);
		justify-content: center;
		gap: var(--space-8);
		padding: var(--space-7) var(--gutter) var(--space-9);
	}

	header {
		display: grid;
		gap: var(--space-3);
		margin-bottom: var(--space-6);
	}

	.back {
		display: inline-flex;
		align-items: center;
		gap: var(--space-1);
		width: fit-content;
		margin-bottom: var(--space-3);
		font-size: var(--text-sm);
		color: var(--color-text-subtle);
		transition: color var(--duration-fast);
	}

	.back:hover {
		color: var(--color-text);
	}

	.series {
		width: fit-content;
		font-size: var(--text-sm);
		font-weight: var(--weight-semibold);
		background: var(--gradient-brand);
		-webkit-background-clip: text;
		background-clip: text;
		color: transparent;
	}

	h1 {
		font-family: var(--font-display);
		font-size: var(--text-3xl);
		font-weight: var(--weight-bold);
		letter-spacing: var(--tracking-tight);
		line-height: 1.1;
		color: var(--color-text);
	}

	time {
		font-size: var(--text-sm);
		color: var(--color-text-subtle);
	}

	.cover {
		width: 100%;
		height: auto;
		margin-top: var(--space-4);
		border: 1px solid var(--color-border);
		border-radius: var(--radius-lg);
	}

	.toc {
		position: sticky;
		top: calc(var(--height-header) + var(--space-7));
		align-self: start;
		max-height: calc(100vh - var(--height-header) - var(--space-8));
		overflow-y: auto;
		scrollbar-width: thin;
	}

	@media (max-width: 1240px) {
		.page {
			grid-template-columns: minmax(0, var(--width-prose));
		}

		.toc {
			display: none;
		}
	}
</style>
