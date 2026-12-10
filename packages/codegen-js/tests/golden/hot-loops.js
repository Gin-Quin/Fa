// helpers: FaStop, faStop, faOverflow, faCheckInteger, faReactive, faExit, faIsError, faStopMessage, faIsStackOverflow, faWriteError, faReport, faRun

const limit = 4;

function inside(x) {
	return x * x <= limit;
}

function sieve(size) {
	let marks = new Uint8Array(size).fill(1);
	let count = 0;
	for (let i = 2, $t0 = marks.length; i < $t0; i++) {
		if (marks[i] === 1) {
			count = faCheckInteger(count + 1, "hot-loops.fa:15:4");
			if (i <= (marks.length - marks.length % i) / i) {
				let multiple = i * i;
				while (multiple < marks.length) {
					marks[multiple] = false;
					multiple += i;
				}
			}
		}
	}
	return count;
}

function checksum(values) {
	const modulus = 1000000007;
	let sum = 0;
	for (const value of values) {
		sum = (sum * 31 + value) % modulus;
	}
	return sum;
}

function halves(a, b) {
	return a / b | 0;
}

function mix(a, b) {
	return Math.imul((a ^ b) >>> 0, 16777619) >>> 0;
}

function main() {
	console.log(`${inside(1.5)} ${sieve(100)} ${checksum([1, 2, 3])} ${halves(7, 2)} ${mix(1, 2)}`);
}

faRun(main);
