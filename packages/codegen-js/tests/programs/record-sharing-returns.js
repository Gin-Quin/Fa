function identity(point) {
	return {...point};
}

function wrapped(point) {
	const wrapper = {inner: {...point}};
	return wrapper;
}

function kept(point) {
	const same = {...point};
	return same;
}

function placed(point) {
	const result = {inner: {x: 0}};
	result.inner = {...point};
	return result;
}

const source = {x: 1};
const returned = identity(source);
returned.x = 2;
console.log(source.x, returned.x);
const box = wrapped(source);
box.inner.x = 3;
console.log(source.x, box.inner.x);
const other = kept(source);
other.x = 4;
console.log(source.x, other.x);
const moved = placed(source);
moved.inner.x = 5;
console.log(source.x, moved.inner.x);
