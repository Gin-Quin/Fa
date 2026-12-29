export const create = () => {
	const box = document.createElement("div");
	box.style.display = "flex";
	box.style.flexDirection = "column";
	return box;
};

export const gap = (box, gap) => {
	box.style.gap = `${gap}px`;
};

export const insert = (box, child, before) => box.insertBefore(child, before ?? null);

export const remove = (_box, child) => child.remove();
