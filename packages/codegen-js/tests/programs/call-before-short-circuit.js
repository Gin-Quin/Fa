function flag(value) {
	console.log(value);
	return value;
}

const $0 = flag(true);
console.log(false && $0);
const $2 = flag(false);
console.log(true || $2);
