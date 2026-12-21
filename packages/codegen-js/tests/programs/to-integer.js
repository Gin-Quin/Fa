const rounded = $round(-2.5);
const signed = rounded + 0;
const zero = -0.0 + 0;
const wide = BigInt(1.844674407370955e19);
const high = BigInt(3.4028236692093843e38);
console.log(signed, zero, String(wide), String(high));

function $round(value) {
	return value < 0 ? -Math.round(-value) : Math.round(value);
}
