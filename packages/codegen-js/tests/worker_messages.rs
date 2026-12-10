//! A worker's message is walked by `faShare` and `faRevive` only when its
//! types hold what a structured clone loses (js-worker-message-walk): the
//! flag is the last argument of `new FaWorker`, `new FaWorkerPool`,
//! `faWorkerCall` and `faWorkerStart`.

use fa_analyzer::{CodebaseResolver, Session};
use fa_codegen_js::{EntryOptions, Options, Target, generate_program};

const SOURCES: [(&str, &str); 5] = [
	("package.fa", "export = { name = \"case\" }\n"),
	("library/Point.fa", "export type = { x: Integer }\n"),
	(
		"library/Lost.fa",
		"export type = Errors { Points = { points: Set<Point> } }\n",
	),
	(
		"library/Numbers.worker.fa",
		"export type = {
	items: Array<Integer>

	function all = (self): Array<Integer> => self.items

	function count = (self, points: Set<Point>): Integer => points.size

	function fail = (self, value: Integer): Integer throws Lost => {
		if value > 0 {
			throw Lost.Points { points = [] }
		}
		return value
	}
}
",
	),
	(
		"application/main.fa",
		"use { Numbers, Point } = library
use { WorkerPool } = std.concurrency

export async function = () => {
	mutable numbers = Numbers { items = [1, 2] }
	mutable pool = WorkerPool<Numbers> { count = 1, state = Numbers { items = [] } }
	let counted = start numbers.count([Point { x = 1 }])
	console.log((await numbers.all()).length, await counted)
	console.log(await numbers.fail(1) catch _ => 0)
	numbers.stop()
	pool.shutdown()
}
",
	),
];

#[test]
fn worker_messages_are_walked_only_when_their_types_need_it() {
	let files: Vec<(String, String)> = SOURCES
		.iter()
		.map(|(path, text)| (path.to_string(), text.to_string()))
		.collect();
	let mut session = Session::new();
	session.set_target("bun");
	session.set_resolver(Box::new(CodebaseResolver::from_texts(&files, None)));
	let program = session.analyze_package(Some("application/main"));
	let options = Options::new(Target::Bun, "main.fa");
	let output = generate_program(&mut session, &program, &options, &EntryOptions::default())
		.unwrap_or_else(|error| panic!("{error:?}"));
	let main = output
		.modules
		.iter()
		.find(|(path, _)| path == "application/main.js")
		.map(|(_, code)| code.as_str())
		.unwrap();
	// the first `, false)` or `, true)` after each call of `helper`
	let flags = |helper: &str| -> Vec<bool> {
		main.match_indices(helper)
			.map(|(start, _)| {
				let call = &main[start..];
				let find = |flag: &str| call.find(flag).unwrap_or(usize::MAX);
				find(", true)") < find(", false)")
			})
			.collect()
	};
	// the states: an array of integers
	assert_eq!(flags("new FaWorker("), [false], "{main}");
	assert_eq!(flags("new FaWorkerPool("), [false], "{main}");
	// `all` (an array of integers), `fail` (a `Set<Point>` in its error)
	assert_eq!(flags("faWorkerCall("), [false, true], "{main}");
	// `count` (a `Set<Point>` argument)
	assert_eq!(flags("faWorkerStart("), [true], "{main}");
}
