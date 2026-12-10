use fa_analyzer::Severity;
use fa_codegen_js::{Options, Target, generate};

fn generate_js(source: &str) -> String {
	let (mut session, file) = fa_analyzer::analyze_source(source);
	let errors: Vec<_> = session
		.diagnostics(file)
		.iter()
		.filter(|diagnostic| diagnostic.severity == Severity::Error)
		.collect();
	assert!(errors.is_empty(), "{errors:?}");
	generate(&mut session, file, &Options::new(Target::Bun, "main.fa"))
		.expect("JS codegen")
		.program
}

fn fn_body<'a>(program: &'a str, name: &str) -> &'a str {
	let after = program
		.split(&format!("function {name}("))
		.nth(1)
		.unwrap_or_else(|| panic!("missing function {name}:\n{program}"));
	after.split("\n}").next().unwrap_or(after)
}

#[test]
fn js_shares_immutable_bindings_and_copies_on_later_mutation() {
	let js = generate_js(
		r#"
type OptionalBox = { items: Array<Integer>? }
type Child = { items: Array<Integer> }
type Parent = { child: Child? }
type Box = { items: Array<Integer> }

function shareThenMove = () => {
	let values = [1, 2]
	let saved = values
	mutable changed = values
	changed.push(3)
	console.log(saved, changed)
}

function unsharedMove = () => {
	let values = [1, 2]
	mutable changed = values
	changed.push(3)
	console.log(changed)
}

function defaultPresentCopy = () => {
	mutable box = OptionalBox { items = [1, 2] }
	let { items = [0] } = box
	mutable changed = items
	changed.push(3)
	console.log(box.items, changed)
}

function nestedDefaultCopy = () => {
	let fallback = Child { items = [1, 2] }
	mutable { child { items } = fallback } = Parent { child = none }
	items.push(3)
	console.log(fallback.items, items)
}

function whenAsCopy = () => {
	let box = Box { items = [1, 2] }
	when box is { Box as { items } => {
		mutable changed = box
		changed.items.push(3)
		console.log(items.length, changed.items.length)
	} }
}

function returnCapturedCopy = (readers: GrowingArray<() => Integer>): Array<Integer> mutates readers => {
	let xs = [1, 2]
	readers.push(() => xs.length)
	xs
}

-- a local: a module-level value holding functions would be unknown code
function capturedCopy = () => {
	mutable readers: GrowingArray<() => Integer> = []
	console.log(returnCapturedCopy(readers))
}
shareThenMove()
unsharedMove()
defaultPresentCopy()
nestedDefaultCopy()
whenAsCopy()
capturedCopy()
"#,
	);

	// `shareThenMove`: `saved = values` shares (no eager copy), `changed = values.slice()` copies once.
	let share_body = fn_body(&js, "shareThenMove");
	assert_eq!(share_body.matches(".slice()").count(), 1, "{share_body}");

	// `unsharedMove`: `values` is not shared, so `mutable changed = values` moves without `.slice()`.
	let unshared_body = fn_body(&js, "unsharedMove");
	assert!(
		!unshared_body.contains(".slice()") && !unshared_body.contains("faCopy("),
		"{unshared_body}"
	);

	// `defaultPresentCopy` (F3): copies the present branch of `mutable box` when destructuring with a default.
	let def_body = fn_body(&js, "defaultPresentCopy");
	assert!(
		def_body.contains("faCopy(") || def_body.contains(".slice()"),
		"{def_body}"
	);

	// `nestedDefaultCopy` (R1): copies `fallback` on the absent branch of a nested destructuring default.
	let nested_body = fn_body(&js, "nestedDefaultCopy");
	assert!(
		nested_body.contains("copy") || nested_body.contains(".slice()"),
		"{nested_body}"
	);

	// `whenAsCopy` (F2): `box` is shared with `items`, so `mutable changed = box` copies `box`.
	let when_body = fn_body(&js, "whenAsCopy");
	assert!(
		when_body.contains("copy") || when_body.contains(".slice()"),
		"{when_body}"
	);

	// `returnCapturedCopy`: `xs` is captured by an escaping lambda (in `shared_bindings`),
	// so `is_owned_local` is false and the returned local is copied on `return`.
	let ret_body = fn_body(&js, "returnCapturedCopy");
	assert!(ret_body.contains(".slice()"), "{ret_body}");
}
