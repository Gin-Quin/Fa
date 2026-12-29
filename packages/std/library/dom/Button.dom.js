export const create = () => {
	const button = document.createElement("button");
	button.type = "button";
	return button;
};

export const text = (button, text) => {
	button.textContent = text;
};

export const onClick = (button, onClick) => {
	button.onclick = () => onClick();
};
