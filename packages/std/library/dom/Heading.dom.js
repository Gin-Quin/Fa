// A level chooses a tag, which an element keeps for ever: the box stays, and its heading changes.
export const create = () => {
	const box = document.createElement("div");
	box.style.display = "contents";
	box.append(document.createElement("h1"));
	return box;
};

export const value = (box, value) => {
	box.firstChild.textContent = value;
};

export const level = (box, level) => {
	const heading = document.createElement(`h${level}`);
	heading.textContent = box.textContent;
	box.replaceChildren(heading);
};
