function flag(value) {
	console.log(value);
	return value;
}

let i = 0;
const $0 = flag(true);
while ($0) {
	i = i + 1;
	if (i === 2) {
		break;
	}
	continue;
}
console.log(i);
