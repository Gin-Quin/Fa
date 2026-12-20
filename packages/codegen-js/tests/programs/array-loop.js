function sum(items) {
	let total = 0;
	let index = 0;
	while (index < items.length) {
		total = total + items[index];
		index = index + 1;
	}
	return total;
}

function numbers() {
	const items = [1, 2, 3];
	return items;
}

const items = numbers();
const $0 = 1;
items[$0] = 7;
const total = sum(items);
console.log(`[${items.join(", ")}]`, total);
