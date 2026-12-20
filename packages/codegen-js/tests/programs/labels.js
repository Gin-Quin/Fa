let i = 0;
loop0: while (true) {
	while (true) {
		if (i === 3) {
			break loop0;
		}
		const j = 0;
		console.log(i, j);
		i = i + 1;
		continue loop0;
	}
}
