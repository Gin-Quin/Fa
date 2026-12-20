function inspect(value) {
	const number = typeof value === "number";
	const flag = typeof value === "boolean";
	const text = typeof value === "string";
	const pair = Array.isArray(value);
	const point = typeof value === "object" && !Array.isArray(value);
	const absent = value === undefined;
	console.log(number, flag, text, pair, point, absent);
}

const pair = ["a", 1];
const point = {x: 1};
inspect(0);
inspect(false);
inspect("");
inspect(pair);
inspect(point);
inspect(undefined);
