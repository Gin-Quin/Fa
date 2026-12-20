function check(value) {
	console.log("check", value);
	return true;
}

const both = !check(1) && check(9);
console.log(both);
const either = false || check(2);
console.log(either);
let $3 = !check(3);
if ($3) {
	console.log("never");
	$3 = true;
}
console.log($3);
let flag = true;
if (flag) {
	flag = !flag;
}
console.log(flag);
