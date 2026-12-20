function name(user) {
	return user?.name ?? "nobody";
}

function city(user) {
	return user?.home?.city;
}

function first(pair) {
	return pair?.[0];
}

function homeCity(user) {
	return user.home?.city;
}

function resident(user) {
	return user?.home.city;
}

function distinct(user, other) {
	const different = user === undefined ? undefined : other.city;
	const fallback = user === undefined ? "unknown" : user.home.city;
	console.log(`${different ?? "none"} ${fallback}`);
}

function find() {
	console.log("called");
	const user = {name: "Ada"};
	return user;
}

const user = {name: "Ada"};
console.log(`${name(user)} ${name(undefined)}`);
const home = {city: "Paris"};
const housed = {home};
const away = {home: undefined};
console.log(`${city(housed) ?? "none"} ${city(away) ?? "none"} ${city(undefined) ?? "none"}`);
const pair = [7, 8];
console.log(first(pair) ?? "none", first(undefined) ?? "none");
console.log(`${homeCity(housed) ?? "none"} ${homeCity(away) ?? "none"}`);
console.log(`${resident(housed) ?? "none"} ${resident(undefined) ?? "none"}`);
const other = {city: "other"};
distinct(housed, other);
console.log(find()?.name ?? "none");
