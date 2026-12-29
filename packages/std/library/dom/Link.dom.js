export const create = () => document.createElement("a");

export const text = (link, text) => {
	link.textContent = text;
};

export const url = (link, url) => {
	link.href = url;
};
