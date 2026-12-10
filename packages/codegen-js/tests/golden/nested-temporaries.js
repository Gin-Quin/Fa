// helpers: FaStop, faStop, faOverflow, faCheckInteger, faQuote, faFormatError, FaError, IndexError, faNormalizeIndex, faReactive, faExit, faIsError, faStopMessage, faIsStackOverflow, faWriteError, faReport, faRun

function run(numbers) {
	const $t0 = faNormalizeIndex(numbers.length, 0);
	function middle() {
		const $t1 = faNormalizeIndex(numbers.length, 1);
		function inner() {
			const $t2 = faNormalizeIndex(numbers.length, 2);
			return faCheckInteger(faCheckInteger(numbers[$t0] + numbers[$t1], "nested-temporaries.fa:8:4") + numbers[$t2], "nested-temporaries.fa:8:4");
		}
		return inner();
	}
	const $t3 = faNormalizeIndex(numbers.length, 2);
	return faCheckInteger(numbers[$t3] + middle(), "nested-temporaries.fa:13:2");
}

function main() {
	console.log(String(run([1, 2, 3])));
}

faRun(main);
