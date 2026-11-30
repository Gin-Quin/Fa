<script lang="ts">
	import { formatDate } from "#lib/articles/formatDate.ts";
	import Footer from "#lib/components/Footer.svelte";
	import Header from "#lib/components/Header.svelte";

	import type { PageData } from "./$types";

	let { data }: { data: PageData } = $props();
</script>

<svelte:head>
	<title>Articles · Fa</title>
	<meta
		name="description"
		content="Articles about the design of Fa: the choices behind the language, and how they were made."
	/>
	<meta property="og:title" content="Articles · Fa" />
</svelte:head>

<Header />

<main>
	<div class="backdrop" aria-hidden="true">
		<div class="glow glow-orange"></div>
		<div class="glow glow-pink"></div>
		<div class="glow glow-purple"></div>
		<div class="grid"></div>
	</div>

	<div class="container">
		<header>
			<p class="eyebrow"><span class="dot"></span>Articles</p>
			<h1>The choices behind the language, <span>and how they were made.</span></h1>
		</header>

		<ul>
			{#each data.articles as article, index (article.slug)}
				<li class:featured={index === 0} style:animation-delay="{120 + index * 90}ms">
					<a class="card" href="/articles/{article.slug}">
						<div class="cover">
							<img src={article.cover} alt="" width="1600" height="900" />
							<span class="number">{String(data.articles.length - index).padStart(2, "0")}</span>
						</div>
						<div class="text">
							{#if index === 0}<p class="badge">Latest</p>{/if}
							{#if article.series}<p class="series">{article.series}</p>{/if}
							<h2>{article.title}</h2>
							<p class="description">{article.description}</p>
							<p class="meta">
								<time datetime={article.date}>{formatDate(article.date)}</time>
								<span aria-hidden="true">·</span>
								{article.minutes} min read
							</p>
							<span class="read">Read the article <span class="arrow">→</span></span>
						</div>
					</a>
				</li>
			{/each}
		</ul>
	</div>
</main>

<Footer />

<style>
	main {
		position: relative;
		isolation: isolate;
		overflow-x: clip;
		min-height: calc(100vh - var(--height-header));
		padding-block: var(--space-9);
	}

	/* ─── Background, as on the landing page ───────────── */

	.backdrop {
		position: absolute;
		inset: 0 0 auto;
		height: 44rem;
		z-index: -1;
		pointer-events: none;
	}

	.glow {
		position: absolute;
		border-radius: 50%;
		filter: blur(90px);
	}

	.glow-orange {
		top: -14rem;
		left: -6%;
		width: 34rem;
		height: 26rem;
		background: var(--glow-orange);
	}

	.glow-pink {
		top: -8rem;
		left: 30%;
		width: 30rem;
		height: 24rem;
		background: var(--glow-pink);
	}

	.glow-purple {
		top: -12rem;
		right: -4%;
		width: 34rem;
		height: 28rem;
		background: var(--glow-purple);
	}

	.grid {
		position: absolute;
		inset: 0;
		background-image:
			linear-gradient(var(--color-grid) 1px, transparent 1px),
			linear-gradient(90deg, var(--color-grid) 1px, transparent 1px);
		background-size: 64px 64px;
		mask-image: radial-gradient(ellipse 70% 60% at 50% 0%, black 25%, transparent 75%);
	}

	/* ─── Header ───────────────────────────────────────── */

	header {
		display: flex;
		flex-direction: column;
		gap: var(--space-4);
		max-width: 52rem;
		margin-bottom: var(--space-8);
	}

	.eyebrow {
		display: inline-flex;
		align-items: center;
		gap: var(--space-2);
		font-family: var(--font-mono);
		font-size: var(--text-xs);
		font-weight: var(--weight-medium);
		letter-spacing: var(--tracking-wide);
		text-transform: uppercase;
		color: var(--color-accent-text);
	}

	.dot {
		width: 6px;
		height: 6px;
		border-radius: 1px;
		background: var(--gradient-brand);
		transform: rotate(45deg);
	}

	h1 {
		font-family: var(--font-display);
		font-size: var(--text-3xl);
		font-weight: var(--weight-bold);
		letter-spacing: var(--tracking-tight);
		line-height: var(--leading-tight);
		text-wrap: balance;
	}

	h1 span {
		background: var(--gradient-brand);
		-webkit-background-clip: text;
		background-clip: text;
		color: transparent;
	}

	/* ─── Cards ────────────────────────────────────────── */

	ul {
		list-style: none;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 28rem), 1fr));
		gap: var(--space-6);
	}

	.card {
		position: relative;
		display: flex;
		flex-direction: column;
		height: 100%;
		overflow: hidden;
		border: 1px solid var(--color-border);
		border-radius: var(--radius-xl);
		background: var(--color-surface);
		box-shadow: var(--shadow-md);
		transition:
			box-shadow var(--duration-normal),
			border-color var(--duration-normal),
			transform var(--duration-normal) var(--ease-out);
	}

	.card:hover,
	.card:focus-visible {
		border-color: transparent;
		box-shadow: var(--shadow-glow);
		transform: translateY(-4px);
	}

	.cover {
		position: relative;
		overflow: hidden;
		background: #07070c;
	}

	img {
		display: block;
		width: 100%;
		height: 100%;
		aspect-ratio: 16 / 9;
		object-fit: cover;
		transition: transform var(--duration-slow) var(--ease-out);
	}

	.card:hover img {
		transform: scale(1.06);
	}

	/* the issue number, in the corner of the cover */
	.number {
		position: absolute;
		top: var(--space-4);
		left: var(--space-4);
		padding: var(--space-1) var(--space-3);
		border: 1px solid rgb(255 255 255 / 0.16);
		border-radius: var(--radius-full);
		background: rgb(7 7 12 / 0.55);
		backdrop-filter: blur(8px);
		font-family: var(--font-mono);
		font-size: var(--text-xs);
		color: #ededf3;
	}

	.text {
		display: flex;
		flex: 1;
		flex-direction: column;
		gap: var(--space-3);
		padding: var(--space-5) var(--space-6) var(--space-6);
	}

	.badge {
		width: fit-content;
		padding: 0.125rem var(--space-3);
		border-radius: var(--radius-full);
		background: var(--gradient-brand);
		font-size: var(--text-xs);
		font-weight: var(--weight-semibold);
		letter-spacing: var(--tracking-wide);
		text-transform: uppercase;
		color: #fff;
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

	h2 {
		font-family: var(--font-display);
		font-size: var(--text-xl);
		font-weight: var(--weight-semibold);
		letter-spacing: var(--tracking-snug);
		line-height: var(--leading-snug);
		text-wrap: balance;
	}

	.description {
		display: -webkit-box;
		-webkit-box-orient: vertical;
		-webkit-line-clamp: 3;
		line-clamp: 3;
		overflow: hidden;
		color: var(--color-text-muted);
	}

	.meta {
		display: flex;
		gap: var(--space-2);
		margin-top: auto;
		padding-top: var(--space-2);
		font-size: var(--text-sm);
		color: var(--color-text-subtle);
	}

	.read {
		font-size: var(--text-sm);
		font-weight: var(--weight-semibold);
		color: var(--color-accent-text);
	}

	.arrow {
		display: inline-block;
		transition: transform var(--duration-normal) var(--ease-out);
	}

	.card:hover .arrow {
		transform: translateX(4px);
	}

	/* the latest article takes the whole row, its cover beside its text */
	.featured {
		grid-column: 1 / -1;
	}

	@media (min-width: 900px) {
		.featured .card {
			display: grid;
			grid-template-columns: 1.4fr 1fr;
		}

		.featured .text {
			justify-content: center;
			padding: var(--space-6) var(--space-7);
		}

		.featured h2 {
			font-size: clamp(1.75rem, 0.75rem + 1.6vw, 2.5rem);
			line-height: var(--leading-tight);
			letter-spacing: var(--tracking-tight);
		}

		.featured .description {
			-webkit-line-clamp: 5;
			line-clamp: 5;
			font-size: var(--text-md);
		}

		.featured .meta {
			margin-top: var(--space-2);
		}
	}

	@media (prefers-reduced-motion: no-preference) {
		header,
		li {
			animation: rise var(--duration-slow) var(--ease-out) both;
		}

		.glow {
			animation: drift 18s var(--ease-in-out) infinite alternate;
		}

		.glow-pink {
			animation-delay: -6s;
		}

		.glow-purple {
			animation-delay: -12s;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.card,
		img,
		.arrow {
			transition: none;
		}

		.card:hover,
		.card:hover img,
		.card:hover .arrow {
			transform: none;
		}
	}

	@keyframes rise {
		from {
			opacity: 0;
			transform: translateY(18px);
		}
	}

	@keyframes drift {
		to {
			transform: translate(3rem, 2rem) scale(1.1);
		}
	}
</style>
