let shown;

export const start = (open, close) => {
	addEventListener("pagehide", (event) => {
		// The page can come back as it was.
		if (!event.persisted) close();
	});
	open();
};

export const display = (element) => {
	if (shown) shown.replaceWith(element);
	else document.body.append(element);
	shown = element;
};
