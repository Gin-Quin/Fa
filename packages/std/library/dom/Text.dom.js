export const create = () => document.createElement("span");

export const value = (span, value) => {
	span.textContent = value;
};

export const fontWeight = (span, fontWeight) => {
	span.style.fontWeight = fontWeight === "bold" ? "bold" : "";
};
