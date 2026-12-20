function change(items) {
	const copy = [...items];
	copy[0] = 9;
	return copy;
}

const items = [1, 2];
const changed = change(items);
const box = {items: [...items]};
box.items[1] = 5;
console.log(`[${items.join(", ")}]`, `[${changed.join(", ")}]`, `{ items = [${box.items.join(", ")}] }`);
const grid = [items, items];
const next = grid.map(item => [...item]);
next[1][0] = 3;
console.log(`[${grid.map(item => `[${item.join(", ")}]`).join(", ")}]`, `[${next.map(item => `[${item.join(", ")}]`).join(", ")}]`);
const point = {x: 1, y: 2};
const points = [point];
const view = points.map(item => ({x: item.x}));
const copy = points.map(item => ({...item}));
view[0].x = 6;
copy[0].x = 4;
console.log(`[${points.map(item => `{ x = ${item.x}, y = ${item.y} }`).join(", ")}]`, `[${view.map(item => `{ x = ${item.x} }`).join(", ")}]`, `[${copy.map(item => `{ x = ${item.x}, y = ${item.y} }`).join(", ")}]`);
