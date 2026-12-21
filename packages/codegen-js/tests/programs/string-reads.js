const first = "ab";
const second = "😀";
const count = (first + second).length;
const index = 0;
const $1 = index + 1;
const unit = (first + second)[$1];
const code = (first + second).charCodeAt($1);
const character = String.fromCodePoint((first + second).codePointAt(2));
console.log(`${count} ${unit} ${code} ${character} ${String.fromCodePoint(second.codePointAt(index))}`);
