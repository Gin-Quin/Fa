const counter = {value: 0};
let previous;
while (counter.value < 3) {
	previous = {...counter};
	counter.value = counter.value + 1;
	previous.value = previous.value + 2;
	console.log(counter.value, previous.value);
}
