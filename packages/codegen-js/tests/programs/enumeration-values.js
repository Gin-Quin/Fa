function pass(color) {
	return color;
}

let color = 2;
const other = pass(color);
const same = color === other;
const matches = 2 === color;
const different = color !== 2;
console.log(["red", "green", "blue"][other], same, matches, different);
let number = color;
const next = number + 1;
console.log(number, next);
number = 1;
color = number;
const changed = color !== other;
console.log(["red", "green", "blue"][color], number, changed);
