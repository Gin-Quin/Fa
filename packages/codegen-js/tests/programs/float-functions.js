function show(value) {
	const floor = Math.floor(value);
	const ceiling = Math.ceil(value);
	const truncate = Math.trunc(value);
	const round = $round(value);
	const absolute = Math.abs(value);
	console.log(String(value), String(floor), String(ceiling), String(truncate), String(round), String(absolute));
}

function signs(value) {
	const floor = Math.floor(value);
	const ceiling = Math.ceil(value);
	const truncate = Math.trunc(value);
	const round = $round(value);
	const absolute = Math.abs(value);
	const floor_sign = 1.0 / floor;
	const ceiling_sign = 1.0 / ceiling;
	const truncate_sign = 1.0 / truncate;
	const round_sign = 1.0 / round;
	const absolute_sign = 1.0 / absolute;
	console.log(String(value), String(floor_sign), String(ceiling_sign), String(truncate_sign), String(round_sign), String(absolute_sign));
}

function test(value) {
	const nan = Number.isNaN(value);
	const finite = Number.isFinite(value);
	console.log(String(value), nan, finite);
}

show(2.5);
show(-2.5);
show(1.5);
show(-1.5);
show(0.5);
show(-0.5);
show(2.7);
show(-2.7);
show(0.49999999999999994);
show(4503599627370497.0);
show(-4503599627370497.0);
show(1.7976931348623157e308);
show(-1.7976931348623157e308);
show(NaN);
show(Infinity);
show(-Infinity);
signs(0.0);
signs(-0.0);
signs(0.2);
signs(-0.2);
signs(0.49999999999999994);
signs(-0.49999999999999994);
signs(-0.5);
test(0.0);
test(-1.5);
test(1.7976931348623157e308);
test(NaN);
test(Infinity);
test(-Infinity);

function $round(value) {
	return value < 0 ? -Math.round(-value) : Math.round(value);
}
