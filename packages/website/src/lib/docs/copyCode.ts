/** The copy buttons of the code blocks are rendered from Markdown: their clicks are handled here. */
export async function copyCode(event: MouseEvent) {
	const button = (event.target as HTMLElement).closest<HTMLButtonElement>(".code-block-copy");
	const code = button?.closest(".code-block")?.querySelector("pre")?.textContent;
	if (!button || code == null) {
		return;
	}
	try {
		await navigator.clipboard.writeText(code);
		button.textContent = "Copied";
		button.dataset.copied = "";
	} catch {
		button.textContent = "Failed";
	}
	setTimeout(() => {
		button.textContent = "Copy";
		delete button.dataset.copied;
	}, 1600);
}
