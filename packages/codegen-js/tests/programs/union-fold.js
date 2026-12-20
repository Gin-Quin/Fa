function show(flag) {
	const copy = {item: flag ? {x: 1} : undefined};
	console.log(`{ item = ${copy.item === undefined ? "none" : `{ y = ${copy.item.y} }`} }`);
	copy.item = undefined;
}

show(false);
