function number() {
	console.log("called");
	return 42;
}

const line = {start: {x: 1}, end: {x: 2}};
console.log(line.start.x, line.end.x);
const $2 = {["__proto__"]: {...line.start}};
const copy = {...$2, ["__proto__"]: {...$2.__proto__}};
$2.__proto__.x = 3;
copy.__proto__.x = 4;
console.log($2.__proto__.x, copy.__proto__.x);
({value: number()});
