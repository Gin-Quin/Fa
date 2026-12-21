function append(input) {
	const result = [...input];
	result.push(3);
	return result;
}

const items = [1];
const copy = [...items];
copy.push(2);
const changed = append(items);
console.log(`[${items.join(", ")}]`, `[${copy.join(", ")}]`, `[${changed.join(", ")}]`);
const box = {items: [...items]};
box.items.push(4);
const grid = [[...items]];
grid[0].splice(0, 0, grid[0][0]);
console.log(box === undefined ? "none" : `{ items = [${box.items.join(", ")}] }`, `[${grid.map(item => `[${item.join(", ")}]`).join(", ")}]`, `[${items.join(", ")}]`);
const point = {x: 1};
const points = [];
points.push({...point});
points.splice(0, 0, {...points[0]});
point.x = 2;
console.log(`[${points.map(item => `{ x = ${item.x} }`).join(", ")}]`, `{ x = ${point.x} }`);
const taken = points.splice(1, 1)[0];
taken.x = 3;
console.log(`[${points.map(item => `{ x = ${item.x} }`).join(", ")}]`, `{ x = ${taken.x} }`, `{ x = ${point.x} }`);
const tagged = {$t: 0, value: [...items]};
tagged.value.push(8);
console.log(`[${tagged.value.join(", ")}]`, `[${items.join(", ")}]`);
