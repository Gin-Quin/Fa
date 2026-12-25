const numbers = [3, 5];
let $index$1$0 = 0;
const $index$2$0 = $index$1$0;
let index = 1;
if (true) {
	$index$1$0 = index;
}
index = 0;
numbers[$index$1$0] = 10;
console.log(`[${numbers.join(", ")}]`, numbers[$index$2$0], numbers[$index$1$0]);
$index$1$0 = $index$2$0;
numbers[$index$1$0] = 7;
console.log(`[${numbers.join(", ")}]`, numbers[$index$2$0], numbers[$index$1$0]);
