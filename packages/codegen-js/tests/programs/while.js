let i = 0;
while (i < 3) {
	console.log(i);
	i = i + 1;
}
while (true) {
	console.log("done", i);
	if (i === 3) {
		break;
	}
}
loop2: while (true) {
	while (true) {
		if (true) {
			break loop2;
		}
	}
}
