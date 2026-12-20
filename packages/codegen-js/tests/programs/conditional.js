function pick(flag) {
	let $0;
	if (flag) {
		$0 = 1;
	} else {
		return 2;
	}
	return $0;
}

function is_big(value) {
	return value > 10;
}

console.log(1 < 2 ? "yes" : "no");
console.log(pick(false));
console.log(is_big(20) ? 20 : 0);
