const superHuman = {powers: "flight", name: "John"};
let human = {name: superHuman.name};
console.log(`{ name = ${$quote(human.name)} }`);
const same = human.name === superHuman.name;
const different = human.name !== superHuman.name;
console.log(same, different);
human.name = "Clark";
console.log(`${superHuman.name} ${human.name}`);
superHuman.name = "Sam";
console.log(`${superHuman.name} ${human.name}`);
human = {name: superHuman.name};
const text = `{ name = ${$quote(human.name)} }`;
console.log(text);
const box = {person: {name: superHuman.name}};
box.person = {name: superHuman.name};
superHuman.name = "Ana";
console.log(`{ name = ${$quote(box.person.name)} }`);

function $quote(text) {
	const escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"};
	return `"${text.replace(/[\\"\n\r\t\0]/g, character => escapes[character])}"`;
}
