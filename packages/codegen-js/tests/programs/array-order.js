function result() {
	return 0;
}

const items = [1, 2];
const $0 = items.pop();
console.log(`[${items.join(", ")}]`, $0);
items.push(2);
const $1 = items.pop();
items.push($1);
console.log(`[${items.join(", ")}]`);
const point = {x: 4};
const mixed = [7, {...point}];
{
	const result$ = mixed.splice(result(), 1)[0];
	mixed[0].x = result$;
}
console.log(`[${mixed.map(item => typeof item === "object" ? `{ x = ${item.x} }` : item).join(", ")}]`);
const points = [point];
const edited = points.slice(0, 1).map(item => ({...item}));
edited[0].x = 5;
console.log(`[${points.map(item => `{ x = ${item.x} }`).join(", ")}]`, `[${edited.map(item => `{ x = ${item.x} }`).join(", ")}]`);
const copy = [...items];
copy.pop();
console.log(`[${items.join(", ")}]`, `[${copy.join(", ")}]`);
