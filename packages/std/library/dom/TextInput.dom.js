export const create = () => document.createElement("input");

export const text = (input, text, set) => {
	// Writing the same text would move the cursor.
	if (input.value !== text) input.value = text;
	input.oninput = () => set(input.value);
};

export const onSubmit = (input, onSubmit) => {
	input.onkeydown = (event) => {
		if (event.key === "Enter" && !event.isComposing) onSubmit();
	};
};
