const high = "😀"[0];
const half = {half: high};
const text = `{ half = ${$quote(half.half)} }`;
const count = text.length;
const unit = text.charCodeAt(10);
console.log(`${text} ${count} ${unit}`);
const low = "😀"[1];
const joined = text[10] + low;
const whole = joined === "😀";
console.log(whole);

function $quote(text) {
	const escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"};
	return `"${text.replace(/[\\"\n\r\t\0]/g, character => escapes[character])}"`;
}
