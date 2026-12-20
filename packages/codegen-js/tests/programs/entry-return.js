function $entry() {
	console.log("before");
	if (true) {
		return;
	}
	console.log("after");
}

$entry();
