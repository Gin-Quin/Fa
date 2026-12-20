function copy(items) {
	return items.map(item => ({...item}));
}

const point = {x: 1, y: 9};
const item = [point];
const view = item;
const edited = [{x: point.x}];
const same = edited.length === item.length && edited.every((item$, index) => item$.x === item[index].x);
edited[0].x = 2;
const other = copy(view);
other[0].x = 3;
console.log(same, `[${view.map(item$ => `{ x = ${item$.x} }`).join(", ")}]`, `[${edited.map(item$ => `{ x = ${item$.x} }`).join(", ")}]`, other === undefined ? "none" : `[${other.map(item$ => `{ x = ${item$.x} }`).join(", ")}]`, `[${item.map(item$ => `{ x = ${item$.x}, y = ${item$.y} }`).join(", ")}]`);
const numbers = [0, 1];
const colors = numbers;
console.log(`[${colors.map(item$ => ["red", "green"][item$]).join(", ")}]`, `[${numbers.join(", ")}]`);
