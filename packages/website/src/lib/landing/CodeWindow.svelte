<script lang="ts">
	import InlineCode from "./InlineCode.svelte";

	type File = {
		name: string;
		/** Why the example matters, shown in the title bar. */
		pitch: string;
		html: string;
		diagnostic: { kind: "error" | "success"; message: string; location: string; help: string };
	};

	let { files }: { files: File[] } = $props();

	let active = $state(0);

	const file = $derived(files[active]);

	// the editor is as tall as the longest example, so that the window keeps its height
	const longest = $derived(
		Math.max(...files.map((item) => item.html.split('class="line"').length - 1)),
	);
</script>

<div class="window" role="region" aria-label="Examples of Fa code">
	<div class="chrome">
		<div class="lights" aria-hidden="true"><span></span><span></span><span></span></div>
		{#key active}
			<p class="pitch">{file.pitch}</p>
		{/key}
	</div>

	<div class="body">
		<div class="tabs" role="tablist" aria-orientation="vertical">
			{#each files as item, index (item.name)}
				<button
					type="button"
					role="tab"
					class="tab"
					aria-selected={index === active}
					onclick={() => (active = index)}
				>
					<span class="file-icon" aria-hidden="true"></span>
					{item.name}
				</button>
			{/each}
		</div>

		<div class="panel">
			<div class="editor with-line-numbers" role="tabpanel" style:--lines={longest}>
				{#key active}
					<div class="code">{@html file.html}</div>
				{/key}
			</div>

			<div class="diagnostic">
				{#key active}
					<div class="diagnostic-content">
						<p>
							<span class="prompt">$</span> fa check
						</p>
						<p>
							<span class="kind-{file.diagnostic.kind}"
								>{file.diagnostic.kind === "error" ? "error:" : "✓"}</span
							>
							<InlineCode text={file.diagnostic.message} />
						</p>
						<p class="location">&nbsp;&nbsp;--> {file.diagnostic.location}</p>
						<p>
							&nbsp;&nbsp;<span class="help"
								>{file.diagnostic.kind === "error" ? "help:" : "note:"}</span
							>
							<InlineCode text={file.diagnostic.help} />
						</p>
					</div>
				{/key}
			</div>
		</div>
	</div>
</div>

<style>
	.window {
		position: relative;
		border: 1px solid rgb(255 255 255 / 0.1);
		border-radius: var(--radius-xl);
		background: color-mix(in srgb, var(--code-background) 92%, transparent);
		box-shadow:
			0 50px 120px -30px rgb(0 0 0 / 0.75),
			0 0 0 1px rgb(0 0 0 / 0.3),
			inset 0 1px 0 rgb(255 255 255 / 0.06);
		backdrop-filter: blur(20px);
		overflow: hidden;
		text-align: left;
	}

	/* the lights, then the pitch centered like the title of a window */
	.chrome {
		display: grid;
		grid-template-columns: 4rem minmax(0, 1fr) 4rem;
		align-items: center;
		height: 2.75rem;
		padding-inline: var(--space-4);
		border-bottom: 1px solid var(--code-border);
		background: var(--code-header);
	}

	.lights {
		display: flex;
		gap: 7px;
		flex-shrink: 0;
	}

	.lights span {
		width: 11px;
		height: 11px;
		border-radius: 50%;
		background: #2a2a38;
	}

	.lights span:nth-child(1) {
		background: #ff5f57;
	}

	.lights span:nth-child(2) {
		background: #febc2e;
	}

	.lights span:nth-child(3) {
		background: #28c840;
	}

	.body {
		display: grid;
		grid-template-columns: 10rem minmax(0, 1fr);
	}

	.tabs {
		display: flex;
		flex-direction: column;
		gap: 2px;
		padding-block: var(--space-3);
		border-right: 1px solid var(--code-border);
		background: var(--code-header);
		scrollbar-width: none;
	}

	.tab {
		position: relative;
		display: flex;
		align-items: center;
		gap: var(--space-2);
		height: 2.25rem;
		padding-inline: var(--space-4);
		text-align: left;
		font-family: var(--font-mono);
		font-size: var(--text-xs);
		color: var(--code-muted);
		white-space: nowrap;
		transition:
			color var(--duration-fast),
			background-color var(--duration-fast);
	}

	.tab:hover {
		color: var(--code-text);
	}

	/* inside the tab: the tab list would clip an outline drawn around it */
	.tab:focus-visible {
		outline: none;
		border-radius: 0;
		color: var(--code-text);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--code-text) 45%, transparent);
	}

	.tab[aria-selected="true"] {
		color: var(--code-text);
		background: var(--code-background);
	}

	.tab[aria-selected="true"]::after {
		content: "";
		position: absolute;
		inset: 0 auto 0 0;
		width: 2px;
		background: var(--gradient-brand-vertical);
	}

	.file-icon {
		width: 8px;
		height: 8px;
		border-radius: 2px;
		background: var(--gradient-brand);
		transform: rotate(45deg);
		opacity: 0.5;
	}

	.tab[aria-selected="true"] .file-icon {
		opacity: 1;
	}

	.pitch {
		margin: 0;
		font-size: var(--text-sm);
		font-weight: 500;
		line-height: 1.45;
		text-align: center;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		color: color-mix(in srgb, var(--code-text) 80%, transparent);
		animation: code-in 0.5s var(--ease-out);
	}

	.panel {
		display: flex;
		flex-direction: column;
		min-width: 0;
	}

	.editor {
		flex: 1;
		/* `--lines` lines of code, and the padding of the editor and of the code */
		min-height: calc(var(--lines) * 0.875rem * 1.8 + 4 * var(--space-3));
		padding-block: var(--space-3);
	}

	.code {
		animation: code-in 0.5s var(--ease-out);
	}

	.code :global(pre.shiki) {
		padding: var(--space-3) var(--space-5);
		font-size: 0.875rem;
		line-height: 1.8;
	}

	.diagnostic-content {
		animation: code-in 0.5s var(--ease-out) 0.15s both;
	}

	.prompt {
		color: var(--brand-pink);
	}

	@keyframes code-in {
		from {
			opacity: 0;
			transform: translateY(6px);
			filter: blur(3px);
		}
	}

	/* on a phone, the tabs go back above the code, in a strip that scrolls */
	@media (max-width: 720px) {
		.chrome {
			grid-template-columns: minmax(0, 1fr);
		}

		.lights {
			display: none;
		}

		.body {
			grid-template-columns: minmax(0, 1fr);
		}

		.tabs {
			flex-direction: row;
			padding-block: 0;
			border-right: none;
			border-bottom: 1px solid var(--code-border);
			overflow-x: auto;
		}

		.tab {
			flex-shrink: 0;
			height: 2.75rem;
		}

		.tab[aria-selected="true"]::after {
			inset: 0 0 auto;
			width: auto;
			height: 2px;
			background: var(--gradient-brand);
		}

		.editor {
			min-height: 0;
		}

		.code :global(pre.shiki) {
			font-size: 0.75rem;
		}
	}
</style>
