//! The runtime of the observers: section 3.8 of `design/javascript-output.md`. It does what the
//! graph of `packages/operations/src/observers.rs` does. A program without them holds none of it.

use std::collections::BTreeSet;

use crate::{Host, tasks};

/// The helpers that a program calls, then those that they need, in the order of [`HELPERS`].
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Helper {
	Source,
	Part,
	Among,
	Key,
	IsObserver,
	Read,
	Change,
	Observer,
	Watch,
	Derive,
	Refresh,
	Dispose,
	Flush,
	/// Reads a field that a worker shows.
	Look,
}

/// What decides the lines of the helpers.
#[derive(Clone, Copy, Default)]
pub struct Uses {
	/// A path has steps, or a source can stand for a part.
	pub parts: bool,
	/// A source stands for other ones.
	pub among: bool,
	pub observers: bool,
	pub derived: bool,
	pub watch: bool,
	/// Someone looks at what a worker shows.
	pub shown: bool,
	/// The observers and the tasks share `$tasks.current`, which says for whom the code runs.
	pub tasks: bool,
	pub detached: bool,
	/// A task can wait for ever.
	pub parks: bool,
	/// A task can wait for the platform.
	pub external: bool,
	/// The program runs in a page, whose events start tasks.
	pub page: bool,
	/// Its actions run in other lanes, whose messages end the waits.
	pub workers: bool,
	/// These actions read values of modules.
	pub shares: bool,
}

impl Uses {
	pub fn of(
		called: &BTreeSet<Helper>,
		parts: bool,
		runtime: &BTreeSet<tasks::Helper>,
		host: Host,
	) -> Self {
		let among = called.contains(&Helper::Among);
		Self {
			parts: parts || among,
			among,
			observers: called.contains(&Helper::Observer),
			derived: called.contains(&Helper::Derive),
			watch: called.contains(&Helper::Watch),
			shown: called.contains(&Helper::Look),
			tasks: runtime.contains(&tasks::Helper::Core),
			detached: runtime.contains(&tasks::Helper::Detach),
			parks: runtime.contains(&tasks::Helper::Park),
			external: runtime.contains(&tasks::Helper::External),
			page: host == Host::Page,
			workers: runtime.contains(&tasks::Helper::Send),
			shares: false,
		}
	}

	/// Leaves out the lines that the program does not need. A line that starts with `[watch]` is
	/// for the programs with a `watch` block, and one that starts with `[no watch]` for the others.
	pub fn select(self, text: &str) -> String {
		let mut selected = String::new();
		for mut line in text.lines() {
			let mut is_used = true;
			while let Some((mark, rest)) =
				(line.strip_prefix('[')).and_then(|line| line.split_once(']'))
			{
				is_used &= match mark.strip_prefix("no ") {
					Some(name) => !self.has(name),
					None => self.has(mark),
				};
				line = rest;
			}
			if is_used {
				selected.push_str(line);
				selected.push('\n');
			}
		}
		selected
	}

	fn has(self, name: &str) -> bool {
		match name {
			"parts" => self.parts,
			"among" => self.among,
			"observers" => self.observers,
			// Without any observer, a change still needs one of the two texts.
			"derived" => self.derived || !self.watch,
			"watch" => self.watch,
			"shown" => self.shown,
			"tasks" => self.tasks,
			"detached" => self.detached,
			"parks" => self.parks,
			"external" => self.external,
			"page" => self.page,
			// The loop of the host can call the one of the tasks.
			"events" => self.page || self.external || self.workers,
			"workers" => self.workers,
			"shares" => self.shares,
			// A run leaves something that ends before the next one.
			"left" => self.watch || self.detached,
			_ => unreachable!("the mark of a line"),
		}
	}

	/// The state that the helpers share. The entry runs before their lines, so it opens the module.
	pub fn state(self) -> Option<String> {
		let current = (!self.tasks).then_some("current: undefined");
		let pending = self.watch.then_some("pending: [], declared: 0");
		let fields = Vec::from_iter(current.into_iter().chain(pending));
		(!fields.is_empty()).then(|| format!("const $observers = {{ {} }};\n", fields.join(", ")))
	}

	/// The texts of the helpers that the program calls, with those that they call.
	pub fn texts(self, called: &BTreeSet<Helper>) -> Vec<String> {
		let mut texts = vec![None; HELPERS.len()];
		let mut pending = Vec::from_iter(called.iter().map(|&helper| helper as usize));
		// The end of each turn runs the pending blocks.
		pending.extend((self.watch && self.tasks).then_some(Helper::Flush as usize));
		// A message changes what a worker shows.
		pending.extend(
			(self.shown && self.workers && self.observers).then_some(Helper::Change as usize),
		);
		while let Some(index) = pending.pop() {
			if texts[index].is_some() {
				continue;
			}
			let mut text = self.select(HELPERS[index].1);
			if self.tasks {
				text = text.replace("$observers.current", "$tasks.current");
			}
			let calls = |name: &str| text.contains(&format!("{name}("));
			pending.extend((0..HELPERS.len()).filter(|&index| calls(HELPERS[index].0)));
			texts[index] = Some(text);
		}
		texts.into_iter().flatten().collect()
	}
}

pub fn name(helper: Helper) -> &'static str {
	HELPERS[helper as usize].0
}

/// The names that the runtime takes from the functions and the locals of a program.
pub fn names() -> impl Iterator<Item = &'static str> {
	let helpers = HELPERS.iter().map(|(name, _)| *name);
	helpers.chain(["$observers", "Map"])
}

/// The helpers of [`Helper`], then the others.
const HELPERS: [(&str, &str); 27] = [
	("$source", SOURCE),
	("$part", PART),
	("$among", AMONG),
	("$key", KEY),
	("$isObserver", IS_OBSERVER),
	("$read", READ),
	("$change", CHANGE),
	("$Observer", OBSERVER),
	("$watch", WATCH),
	("$derive", DERIVE),
	("$refresh", REFRESH),
	("$dispose", DISPOSE),
	("$flush", FLUSH),
	("$look", LOOK),
	("$node", NODE),
	("$root", ROOT),
	("$depend", DEPEND),
	("$forget", FORGET),
	("$outdate", OUTDATE),
	("$runsFor", RUNS_FOR),
	("$pend", PEND),
	("$update", UPDATE),
	("$rerun", RERUN),
	("$execute", EXECUTE),
	("$release", RELEASE),
	("$bequeath", BEQUEATH),
	("$leave", LEAVE),
];

// A source has nothing until someone reads it. With parts it is the root of a tree of nodes, made
// from the readers of the parts, and a handle on a part is a path to follow from this root.
const SOURCE: &str = "function $source() {
[parts]	return { node: undefined };
[no parts]	return { readers: undefined };
}
";

const PART: &str = "function $part(source, ...steps) {
	for (const step of steps) source &&= { parent: source, step };
	return source;
}
";

// The sources of `places` are never of this kind themselves.
const AMONG: &str = "function $among(...sources) {
	sources = sources.filter(source => source !== undefined);
	const places = new Set(sources.flatMap(source => $root(source, []).places ?? [source]));
	return places.size === 0 ? $source() : { places: [...places] };
}
";

// The same item can be written with a number or with a bigint, which a map tells apart.
const KEY: &str = "function $key(position) {
	const number = Number(position);
	return Number.isSafeInteger(number) ? number : position;
}
";

// Who read the whole does not depend on a part too.
const READ: &str = "[parts]function $read(source, ...steps) {
[no parts]function $read(source) {
	const reader = $observers.current?.reader;
	if (reader === undefined || source === undefined) return;
[parts]	const root = $root(source, steps);
[among]	if (root.places !== undefined) return root.places.forEach(place => $read(place));
[parts]	let node = root.node ??= $node();
[parts]	while (steps.length > 0 && node.readers.get(reader) !== reader.dependencies) {
[parts]		const step = steps.pop();
[parts]		if (!node.parts.has(step)) node.parts.set(step, $node(node, step));
[parts]		node = node.parts.get(step);
[parts]	}
[parts]	$depend(reader, node);
[no parts]	source.readers ??= new Map();
[no parts]	$depend(reader, source);
}
";

const CHANGE: &str = "[parts]function $change(source, ...steps) {
[no parts]function $change(source) {
[parts]	if (source === undefined) return;
[parts][no among]	let { node } = $root(source, steps);
[among]	const root = $root(source, steps);
[among]	if (root.places !== undefined) return root.places.forEach(place => $change(place));
[among]	let { node } = root;
[parts]	while (node !== undefined && steps.length > 0) {
[parts]		$outdate(node);
[parts]		node = node.parts.get(steps.pop());
[parts]	}
[parts]	const changed = node === undefined ? [] : [node];
[parts]	for (const node of changed) {
[parts]		$outdate(node);
[parts]		for (const part of node.parts.values()) changed.push(part);
[parts]	}
[no parts]	if (source?.readers !== undefined) $outdate(source);
}
";

const NODE: &str = "function $node(parent, step) {
	return { parent, step, parts: new Map(), readers: new Map() };
}
";

// Gives the source of the whole, and leaves in `steps` the way from there, the first step at the
// end.
const ROOT: &str = "function $root(source, steps) {
	steps.reverse();
	while (source.parent !== undefined) {
		steps.push(source.step);
		source = source.parent;
	}
	return source;
}
";

const OBSERVER: &str = "function $Observer() {
[watch]	this.number = ++$observers.declared;
	this.code = undefined;
	this.freshness = \"fresh\";
	this.dependencies = [];
[derived]	this.readers = undefined;
[derived]	this.isSilent = false;
[watch]	this.cleanup = undefined;
[watch]	this.started = 0;
	this.isRunning = false;
	this.isEnded = false;
[tasks]	this.starter = $tasks.current;
[detached]	this.tasks = [];
}
";

const IS_OBSERVER: &str = "function $isObserver(value) {
	return value instanceof $Observer;
}
";

const WATCH: &str = "function $watch(observer, code) {
	observer.code = () => {
		observer.cleanup = code();
	};
	$rerun(observer);
}
";

const DERIVE: &str = "function $derive(observer, code) {
	observer.code = () => {
		if (code()) $outdate(observer);
	};
	observer.readers = new Map();
	observer.freshness = \"stale\";
}
";

const REFRESH: &str = "function $refresh(observer) {
	$update(observer);
	const reader = $observers.current?.reader;
	if (reader !== undefined) $depend(reader, observer);
}
";

const DISPOSE: &str = "function $dispose(observer) {
	observer.isEnded = true;
	if (!observer.isRunning) $release(observer);
}
";

// The contents stay here until the worker has a lane.
const LOOK: &str = "function $look(worker, name) {
[observers]	const sources = worker.sources ??= new Map();
[observers]	if (!sources.has(name)) sources.set(name, $source());
[observers]	$read(sources.get(name));
	return (worker.shown ?? worker.contents)[name];
}
";

// Each round goes from the first declared block to the last.
const FLUSH: &str = "function $flush() {
	const { pending } = $observers;
	let last = 0;
	let rounds = 1;
	while (pending.length > 0) {
		let next = pending.findIndex(observer => observer.number > last);
		if (next < 0) {
			next = 0;
			rounds += 1;
		}
		if (rounds > 100) {
			console.error(\"stop: the watch blocks keep running each other\");
			process.exit(101);
		}
		const [observer] = pending.splice(next, 1);
		last = observer.number;
[derived]		$update(observer);
[no derived]		$rerun(observer);
	}
}
";

// Each run has its own array of dependencies, so the array also says in which run a reader read.
const DEPEND: &str = "function $depend(reader, node) {
	if (node.readers.get(reader) === reader.dependencies) return;
	node.readers.set(reader, reader.dependencies);
	reader.dependencies.push(node);
}
";

const FORGET: &str = "function $forget(node, reader) {
	node.readers.delete(reader);
[parts]	while (node.parent !== undefined && node.readers.size + node.parts.size === 0) {
[parts]		node.parent.parts.delete(node.step);
[parts]		node = node.parent;
[parts]	}
}
";

// What reads a derived value out of date is doubtful until this one has run again. A run that puts a
// derived value out of date is told nothing, so this value stays silent: the next change tells it.
const OUTDATE: &str = "function $outdate(node) {
[no derived]	for (const reader of node.readers.keys()) {
[no derived]		if (reader.freshness === \"stale\" || $runsFor(reader)) continue;
[no derived]		reader.freshness = \"stale\";
[no derived]		$pend(reader);
[no derived]	}
[derived]	const outdated = [node];
[derived]	let isSilent = false;
[derived]	for (const { readers } of outdated) {
[derived]		for (const reader of readers.keys()) {
[derived]			if ($runsFor(reader)) {
[derived]				isSilent = true;
[derived]				continue;
[derived]			}
[derived]			const wasFresh = reader.freshness === \"fresh\";
[derived]			if (readers === node.readers) reader.freshness = \"stale\";
[derived]			else if (wasFresh) reader.freshness = \"doubtful\";
[derived]			if (!wasFresh && !reader.isSilent) continue;
[derived]			reader.isSilent = false;
[derived]			if (reader.readers !== undefined) outdated.push(reader);
[derived][watch]			else $pend(reader);
[derived]		}
[derived]	}
[derived]	if (isSilent) for (const derived of outdated.slice(1)) derived.isSilent = true;
}
";

// Whether the code that runs now is part of the run of the observer. A cleanup function is part of
// the run that declared its observer, and the turn of a task is part of none.
const RUNS_FOR: &str = "function $runsFor(observer) {
	for (let run = $observers.current; run !== undefined; run = run.outer) {
		if (run.reader === observer) return true;
[no watch]		if (run.reader === undefined) return false;
[watch]		if (run.reader === undefined && !(run.owner?.number > observer.started)) return false;
	}
	return false;
}
";

const PEND: &str = "function $pend(observer) {
	const { pending } = $observers;
	let position = pending.length;
	while (position > 0 && pending[position - 1].number > observer.number) position -= 1;
	pending.splice(position, 0, observer);
}
";

// A doubtful observer first brings up to date what it read, in this order. A source is neither
// doubtful nor stale.
const UPDATE: &str = "function $update(observer) {
	const checks = [{ observer, next: 0 }];
	while (checks.length > 0) {
		const check = checks.at(-1);
		const { observer } = check;
		if (observer.freshness !== \"doubtful\") {
			checks.pop();
			if (observer.freshness === \"stale\") $rerun(observer);
		} else if (check.next < observer.dependencies.length) {
			checks.push({ observer: observer.dependencies[check.next++], next: 0 });
		} else {
			observer.freshness = \"fresh\";
		}
	}
}
";

const RERUN: &str = "function $rerun(observer) {
[left]	$leave(observer);
[left]	if (observer.isEnded) return;
	const { dependencies, isRunning } = observer;
	observer.dependencies = [];
	observer.freshness = \"fresh\";
	observer.isRunning = true;
[watch]	observer.started = $observers.declared;
	$execute(observer, observer.code, observer);
	observer.isRunning = isRunning;
	for (const node of dependencies) {
		if (node.readers.get(observer) !== observer.dependencies) $forget(node, observer);
	}
	if (observer.isEnded) $dispose(observer);
}
";

// The run stands for a task that never ends: its starter is the task that declared the observer.
const EXECUTE: &str = "function $execute(owner, code, reader) {
[no tasks]	const run = { owner, reader, outer: $observers.current };
[tasks]	const run = { owner, reader, outer: $observers.current, starter: owner.starter, rank: 0 };
	$observers.current = run;
	code();
	$observers.current = run.outer;
}
";

const RELEASE: &str = "function $release(observer) {
[watch]	const position = $observers.pending.indexOf(observer);
[watch]	if (position >= 0) $observers.pending.splice(position, 1);
[derived]	if (observer.readers !== undefined) $bequeath(observer);
	for (const node of observer.dependencies) $forget(node, observer);
	observer.dependencies = [];
[left]	$leave(observer);
}
";

// Who read the derived value takes over what this one read, at the same place in the order of the
// reads.
const BEQUEATH: &str = "function $bequeath(derived) {
	if (derived.freshness !== \"fresh\") $outdate(derived);
	for (const reader of derived.readers.keys()) {
		const position = reader.dependencies.indexOf(derived);
		if (position < 0) continue;
		const [, ...later] = reader.dependencies.splice(position);
		for (const node of later) node.readers.delete(reader);
		for (const node of derived.dependencies) $depend(reader, node);
		for (const node of later) $depend(reader, node);
	}
}
";

// The cleanup function can end its own observer: the tasks still wait for the end of this function.
const LEAVE: &str = "function $leave(observer) {
[detached]	const tasks = observer.tasks.splice(0);
[watch]	const { cleanup } = observer;
[watch]	observer.cleanup = undefined;
[watch]	if (cleanup !== undefined) $execute(observer, cleanup);
[detached]	for (const task of tasks) $cancel(task);
}
";
