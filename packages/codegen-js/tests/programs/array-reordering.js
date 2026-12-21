const items = [10, -1, 2];
const copy = [...items];
copy.sort((a, b) => a < b ? -1 : a > b ? 1 : Number.isNaN(a) - Number.isNaN(b));
items.reverse();
console.log(`[${items.join(", ")}]`, `[${copy.join(", ")}]`);
const grid = [[...copy]];
grid[0].reverse();
console.log(`[${grid.map(item => `[${item.join(", ")}]`).join(", ")}]`, `[${copy.join(", ")}]`);
