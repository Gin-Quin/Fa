function integer(value) {
	console.log(value ?? "none");
	console.log(`integer ${value ?? "none"} ${value ?? "none"} none`);
}

function float(value) {
	console.log(String(value ?? "none"));
	console.log(`float ${value ?? "none"} ${value ?? "none"} none`);
}

function boolean(value) {
	console.log(value ?? "none");
	console.log(`Boolean ${value ?? "none"} ${value ?? "none"} none`);
}

function string(value) {
	console.log(value ?? "none");
	console.log(`string ${value ?? "none"} ${value ?? "none"} none`);
	console.log(`${value ?? "none"} 1`);
}

function nothing(value) {
	console.log(value ?? "none");
	console.log(`nothing ${value ?? "none"} ${value ?? "none"} none`);
}

integer(42);
integer(undefined);
float(-0.0);
float(NaN);
float(undefined);
boolean(true);
boolean(undefined);
string("%s");
string(undefined);
nothing(undefined);
console.log("none");
console.log("none none");
