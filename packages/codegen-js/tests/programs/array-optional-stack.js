const items = [1, undefined];
let last = items.pop();
console.log(last ?? "none", items === undefined ? "none" : `[${items.map(item => item ?? "none").join(", ")}]`);
const first = items.pop();
console.log(first, items === undefined ? "none" : `[${items.map(item => item ?? "none").join(", ")}]`);
last = items.pop();
console.log(last ?? "none", items === undefined ? "none" : `[${items.map(item => item ?? "none").join(", ")}]`);
