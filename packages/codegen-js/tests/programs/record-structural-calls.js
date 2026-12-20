function show(person) {
	console.log(`${person.name} ${person.age}`);
}

function nameOnly(user) {
	return {name: user.name};
}

function create() {
	const user = {name: "Ana", id: 1, age: 25};
	return user;
}

const user = {age: 25, id: 2, name: "John"};
const person = user;
console.log(`{ name = ${$quote(person.name)}, age = ${person.age} }`);
show(user);
const name = nameOnly(user);
const age = create();
console.log(`{ name = ${$quote(name.name)} }`);
console.log(`{ age = ${age.age} }`);

function $quote(text) {
	const escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"};
	return `"${text.replace(/[\\"\n\r\t\0]/g, character => escapes[character])}"`;
}
