const items = [];
let index = 1;
while (true) {
	const done = index > 4;
	if (done) {
		break;
	}
	items.push(index);
	index = index + 1;
}
console.log(`[${items.join(", ")}]`);
let total = 0;
index = 0;
const count = items.length;
while (true) {
	const end = index === count;
	if (end) {
		break;
	}
	total = total + items[index];
	index = index + 1;
}
console.log(total);
while (true) {
	const last = items.pop();
	console.log(last ?? "none", `[${items.join(", ")}]`);
	const empty = last === undefined;
	if (empty) {
		break;
	}
}
