const first = {item: undefined};
const $0 = first;
const second = {item: $0.item};
console.log(`{ item = ${second.item === undefined ? "none" : `{ nested = { y = ${second.item.nested.y} } }`} }`);
second.item = undefined;
