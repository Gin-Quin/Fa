const text = "a😀é";
let index = 0;
while (index < text.length) {
	const unit = text.charCodeAt(index);
	console.log(unit);
	index = index + 1;
}
