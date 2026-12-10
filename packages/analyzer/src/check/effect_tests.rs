//! Unit tests of effects, references and closures (E2): diagnostics and the
//! backend-facing side tables (`FnSig::effects`, `FnInfo::captures`,
//! `Analysis::escapes`).

use super::test_support::codes;
use crate::analyze_source;
use crate::effects::path_text;
use crate::ids::{FileId, NodeId};
use crate::session::Session;
use crate::types::TypeKind;

/// The messages emitted for `source`.
fn messages(source: &str) -> Vec<String> {
	let (session, file) = analyze_source(source);
	session
		.diagnostics(file)
		.iter()
		.map(|diagnostic| format!("{} {}", diagnostic.code.id, diagnostic.message))
		.collect()
}

/// The declaration node of the function named `name`.
fn function_node(session: &Session, file: FileId, name: &str) -> NodeId {
	let analysis = session.analysis(file);
	let symbol = analysis
		.symbols()
		.symbols()
		.iter()
		.find(|symbol| session.types().syms.resolve(symbol.name) == name)
		.unwrap_or_else(|| panic!("no symbol `{name}`"));
	symbol.decl_node
}

/// The effects of a function's signature, printed (`mutates a.b`).
fn effects_of(source: &str, name: &str) -> Vec<String> {
	let (session, file) = analyze_source(source);
	let declaration = function_node(&session, file, name);
	let analysis = session.analysis(file);
	let info = analysis.function(declaration).expect("a function");
	let types = session.types();
	let TypeKind::Function(sig) = types.kind(info.ty) else {
		panic!("not a function type");
	};
	let (mutates, invalidates) = types.effects(types.sig(sig).effects);
	let name_of = |index: u16| -> Option<String> {
		let param = info.params.get(index as usize)?;
		let symbol = analysis.symbols().symbol(param.symbol);
		Some(types.syms.resolve(symbol.name).to_string())
	};
	mutates
		.iter()
		.map(|&path| format!("mutates {}", path_text(types, path, &name_of)))
		.chain(
			invalidates
				.iter()
				.map(|&path| format!("invalidates {}", path_text(types, path, &name_of))),
		)
		.collect()
}

#[test]
fn single_expressions_infer_their_effects() {
	assert_eq!(
		effects_of(
			"function add = (names: Array<String>) => names.push(\"x\")\n",
			"add"
		),
		["mutates names"]
	);
	assert_eq!(
		effects_of(
			"type P = { score: Integer }\nfunction reset = (p: P) => p.score = 0\n",
			"reset"
		),
		["mutates p.score"],
		"any body not starting with `{{` is a single expression"
	);
	assert_eq!(
		effects_of(
			"function last = (items: Array<Integer>) => items.pop()\n",
			"last"
		),
		["mutates items.length", "invalidates items[..]"]
	);
	// a call substitutes the callee's paths
	assert_eq!(
		effects_of(
			"function add = (names: Array<String>) => names.push(\"x\")\nfunction twice = (all: Array<Array<String>>) => add(all[0])\n",
			"twice"
		),
		["mutates all[0]"]
	);
}

#[test]
fn declared_effects_are_normalized() {
	assert_eq!(
		effects_of(
			"type P = { a: Integer, b: Integer }\nfunction f = (p: P, q: P) mutates q.a, p, p.b => {\n\tp.a = 1\n\tq.a = 2\n}\n",
			"f"
		),
		["mutates p", "mutates q.a"]
	);
}

#[test]
fn block_bodies_declare_their_effects() {
	let source = "type P = { a: Integer, b: Integer }\nfunction f = (p: P) mutates p.a => {\n\tp.a = 1\n\tp.b = 2\n}\nfunction g = (p: P) => {\n\tp.b = 2\n}\nfunction h = (items: Array<Integer>) => {\n\titems.push(1)\n}\n";
	assert_eq!(codes(source), ["EFF004", "EFF003", "EFF001"]);
	let found = messages(source);
	assert!(found[0].contains("only `p.a` is declared"), "{found:?}");
	assert!(found[1].contains("add `mutates p`"), "{found:?}");
	assert!(found[2].contains("add `mutates items`"), "{found:?}");
}

#[test]
fn mutated_arguments_must_be_mutable() {
	let source = "function add = (names: Array<String>) => names.push(\"x\")\nlet fixed = [\"a\"]\nadd(fixed)\nmutable open = [\"a\"]\nadd(open)\nfor name in [\"b\"] {\n\tadd([name])\n}\n";
	// an array literal is a temporary: its change would be lost
	assert_eq!(codes(source), ["EFF007", "EF012"]);
}

#[test]
fn iteration_and_aliasing() {
	assert_eq!(
		codes("mutable xs = [1, 2]\nfor x in xs {\n\txs.push(0)\n}\n"),
		["REF012"]
	);
	assert_eq!(
		codes("mutable xs = [1, 2]\nfor x, i in xs {\n\txs[i] = x + 1\n}\n"),
		Vec::<&str>::new()
	);
	assert_eq!(codes("mutable xs = [1, 2]\nxs.push(xs[0])\n"), ["REF013"]);
	assert_eq!(
		codes("mutable xs = [1, 2]\nxs.push(xs.length)\n"),
		Vec::<&str>::new()
	);
}

#[test]
fn references_follow_the_flow() {
	// invalidated by a push, valid again once declared again
	assert_eq!(
		codes(
			"mutable xs = [1, 2]\nuse first = xs[0]\nxs.push(3)\nconsole.log(first)\nuse first = xs[0]\nconsole.log(first)\n"
		),
		["REF001"]
	);
	// maybe invalidated after a branch
	assert_eq!(
		codes(
			"mutable xs = [1, 2]\nlet go = xs.length > 1\nuse first = xs[0]\nif go {\n\txs.push(3)\n}\nconsole.log(first)\n"
		),
		["REF002"]
	);
	// `pop` invalidates the last element only
	assert_eq!(
		codes("mutable xs = [1, 2, 3]\nuse first = xs[0]\nxs.pop()\nconsole.log(first)\n"),
		Vec::<&str>::new()
	);
	// declaring a valid reference again
	assert_eq!(
		codes("mutable xs = [1]\nuse a = xs[0]\nuse a = xs[0]\n"),
		["REF003"]
	);
	// `use` needs a place
	assert_eq!(codes("use n = 5\n"), ["REF004"]);
	// a derived value is computed when it is read: not a place
	assert_eq!(
		messages("state name = \"a\"\nderived text = name\nuse alias = text\nconsole.log(alias)\n"),
		[
			"REF004 `use` needs a place: `text` is a `derived` value, computed when it is read. Write `let alias = text` to keep its current value"
		]
	);
	// its suggestion compiles for each keyword; a part of it names it
	assert_eq!(
		messages(
			"type Pair = { name: String }\nstate name = \"a\"\nderived text = name\nderived pair = Pair { name = name }\nmutable use changing = text\nmutable use other = name\nreuse other = text\nuse part = pair.name\nconsole.log(\"{changing} {other} {part}\")\n"
		),
		[
			"REF004 `mutable use` needs a place: `text` is a `derived` value, computed when it is read. Write `mutable changing = text` to keep its current value",
			"REF004 `reuse` needs a place: `text` is a `derived` value, computed when it is read. Keep its current value in a `let` or `mutable` value instead",
			"REF004 `use` needs a place: `pair.name` is a part of the `derived` value `pair`, computed when it is read. Write `let part = pair.name` to keep its current value",
		]
	);
	// `reuse` moves a `mutable use` only
	assert_eq!(
		codes("mutable xs = [1, 2]\nuse a = xs[0]\nreuse a = xs[1]\n"),
		["REF005"]
	);
	// a write through a `use` of an immutable place
	assert_eq!(
		codes("type P = { n: Integer }\nlet ps = [P { n = 1 }]\nuse p = ps[0]\np.n = 2\n"),
		["REF015"]
	);
}

#[test]
fn closures_record_captures_and_escapes() {
	let source = "function main = () => {\n\tmutable count = 0\n\tlet step = 2\n\tfunction bump = () => {\n\t\tcount += step\n\t}\n\tbump()\n\tmutable callbacks: Array<() => Void> = []\n\tcallbacks.push(() => console.log(step))\n}\n";
	let (session, file) = analyze_source(source);
	assert!(
		session.diagnostics(file).is_empty(),
		"{:?}",
		session.diagnostics(file)
	);
	let analysis = session.analysis(file);
	let bump = function_node(&session, file, "bump");
	let captured: Vec<&str> = analysis
		.function(bump)
		.expect("bump")
		.captures
		.iter()
		.map(|&symbol| {
			session
				.types()
				.syms
				.resolve(analysis.symbols().symbol(symbol).name)
		})
		.collect();
	assert_eq!(captured, ["count", "step"]);
	assert_eq!(analysis.escapes.len(), 1, "the lambda given to `push`");
	// an escaping closure can't write what it captures
	assert_eq!(
		codes(
			"function main = () => {\n\tmutable n = 0\n\tmutable fs: Array<() => Void> = []\n\tfs.push(() => {\n\t\tn += 1\n\t})\n}\n"
		),
		["REF021"]
	);
	// a local function's effects happen at its calls
	assert_eq!(
		codes(
			"function main = () => {\n\tmutable xs = [1]\n\tuse first = xs[0]\n\tfunction grow = () => xs.push(2)\n\tgrow()\n\tconsole.log(first)\n}\n"
		),
		["REF001"]
	);
}

/// Whether the read of `name` on line `line` (1-based) is a move.
fn moved(source: &str, line: usize, name: &str) -> bool {
	let (session, file) = analyze_source(source);
	let tree = session.tree(file);
	let analysis = session.analysis(file);
	let start: usize = source
		.lines()
		.take(line - 1)
		.map(|text| text.len() + 1)
		.sum();
	let end = start + source.lines().nth(line - 1).map_or(0, str::len);
	(0..tree.nodes.len()).any(|node| {
		let span = tree.spans[node];
		span.start >= start
			&& span.end <= end
			&& tree.text(node) == name
			&& analysis.has_flags(NodeId::new(node), crate::analysis::NodeFlags::MOVE)
	})
}

#[test]
fn last_uses_that_copy_are_moves() {
	let source = "let a = [1, 2]\nlet b = a\nconsole.log(b)\n";
	assert!(moved(source, 2, "a"));
	// used after the copy: a copy
	let source = "let a = [1, 2]\nlet b = a\nconsole.log(a, b)\n";
	assert!(!moved(source, 2, "a"));
	// inside a loop the declaration is not in: read again by the next iteration
	let source = "let a = [1, 2]\nfor i in 0..3 {\n\tlet b = a\n}\n";
	assert!(!moved(source, 3, "a"));
	// a primitive is never moved, a returned local is
	let source = "function f = (): Array<Integer> => {\n\tmutable items = [1]\n\titems.push(2)\n\titems\n}\nlet n = 1\nlet m = n\n";
	assert!(moved(source, 4, "items"));
	assert!(!moved(source, 7, "n"));
	// pushed into a collection: moved; a local function reading it later keeps it
	let source = "function main = () => {\n\tlet item = [1]\n\tmutable all: Array<Array<Integer>> = []\n\tall.push(item)\n}\n";
	assert!(moved(source, 4, "item"));
	let source = "function main = () => {\n\tlet item = [1]\n\tfunction show = () => console.log(item)\n\tlet duplicate = item\n\tshow()\n}\n";
	assert!(!moved(source, 4, "item"));
}

/// A binding read by code that runs later is never moved; a callback run
/// during its call doesn't cost the move (`moves.rs`).
#[test]
fn a_value_read_by_code_that_runs_later_is_never_moved() {
	let callback = include_str!("../../../../design/reviews/repros/ownership-enforcement/c5.fa");
	assert!(moved(callback, 5, "items"));
	let escaping = "function run = (): Integer => {\n\tlet items = [1]\n\tmutable readers: GrowingArray<() => Integer> = []\n\treaders.push(() => items.length)\n\tmutable other = items\n\treaders[0]()\n}\n";
	assert!(!moved(escaping, 5, "items"));
	let started = "async function run = (): Integer => {\n\tlet items = [1]\n\tlet task = start do { items.length }\n\tmutable other = items\n\tawait task\n}\n";
	assert!(!moved(started, 4, "items"));
	let started_call = "async function run = (): Integer => {\n\tlet items = [1]\n\tasync function count = (): Integer => items.length\n\tlet task = start count()\n\tmutable other = items\n\tawait task\n}\n";
	assert!(!moved(started_call, 5, "items"));
	let module_level = "let items = [1]\nfunction count = (): Integer => items.length\nlet counted = count\nmutable other = items\n";
	assert!(!moved(module_level, 4, "items"));
	let watched = "function run = () => {\n\tlet items = [1]\n\twatch {\n\t\tconsole.log(items.length)\n\t}\n\tmutable other = items\n}\n";
	assert!(!moved(watched, 6, "items"));
	let derived = "function run = () => {\n\tlet items = [1]\n\tstate tick = 0\n\tderived size = items.length + tick\n\tmutable other = items\n\tconsole.log(size)\n}\n";
	assert!(!moved(derived, 5, "items"));
	let started_argument = "async function count = (values: Array<Integer>): Integer => values.length\nasync function run = (): Integer => {\n\tlet items = [1]\n\tlet task = start count(items)\n\tmutable other = items\n\tawait task\n}\n";
	assert!(!moved(started_argument, 5, "items"));
}

/// The `MOVE` flag of every read of a local named `items`, in source order.
fn transfers(source: &str) -> Vec<bool> {
	moves_of(source, "items")
}

/// The `MOVE` flag of every read of a local named `name` (a parameter's
/// declaration is not a read), in source order.
fn moves_of(source: &str, name: &str) -> Vec<bool> {
	let (session, file) = analyze_source(source);
	moves_in(&session, file, name)
}

fn moves_in(session: &Session, file: FileId, name: &str) -> Vec<bool> {
	let tree = session.tree(file);
	let analysis = session.analysis(file);
	(0..tree.nodes.len())
		.map(NodeId::new)
		.filter(|&node| {
			let crate::symbols::Resolution::Local(symbol) = analysis.resolution(node) else {
				return false;
			};
			let declaration = analysis.symbols().symbol(symbol).decl_node;
			tree.text(node.index()) == name
				&& matches!(
					crate::syntax::view(tree, node),
					crate::syntax::View::Name(_)
				)
				&& tree.spans[node.index()].start != tree.spans[declaration.index()].start
		})
		.map(|node| analysis.has_flags(node, crate::analysis::NodeFlags::MOVE))
		.collect()
}

/// Last use is a control-flow property (`moves/graph.rs`), not the last
/// textual occurrence.
#[test]
fn both_exclusive_branch_results_transfer_the_owner() {
	let source = "function choose = (flag: Boolean): Array<Integer> => { let items = [1]\nif flag { items } else { items } }\n";
	assert_eq!(transfers(source), [true, true]);
}

#[test]
fn a_loop_back_edge_keeps_an_outer_owner_alive() {
	let source = "function run = (count: Integer) => { let items = [1]\nfor index in 0..count { let held = items\nconsole.log(held) } }\n";
	assert_eq!(transfers(source), [false]);
}

/// A parameter whose type its function consumes (a task, a value holding
/// one) is owned like a `let`: its store at a last use moves it, a function
/// that never stores it drops it (`moves.rs`).
#[test]
fn a_consumed_parameter_moves_at_its_last_use() {
	let header = "type Holder = { task: Task<Integer> }\nasync function compute = (value: Integer): Integer => value + 1\n";
	let returned = "function same = (task: Task<Integer>): Task<Integer> => task\n";
	assert_eq!(moves_of(&format!("{header}{returned}"), "task"), [true]);
	let stored = "function hold = (task: Task<Integer>): Holder => Holder { task = task }\n";
	assert_eq!(moves_of(&format!("{header}{stored}"), "task"), [true]);
	let declared =
		"function keep = (task: Task<Integer>): Integer => {\n\tlet kept = task\n\t0\n}\n";
	assert_eq!(moves_of(&format!("{header}{declared}"), "task"), [true]);
	let pushed = "function collect = (task: Task<Integer>): Array<Task<Integer>> => {\n\tmutable tasks: Array<Task<Integer>> = []\n\ttasks.push(task)\n\ttasks\n}\n";
	assert_eq!(moves_of(&format!("{header}{pushed}"), "task"), [true]);
	let branches = "function pick = (task: Task<Integer>, flag: Boolean): Task<Integer> => if flag { Holder { task = task }.task } else { task }\n";
	assert_eq!(
		moves_of(&format!("{header}{branches}"), "task"),
		[true, true]
	);
	// awaited, given to a call, never used: no store (the operand of an
	// operation that consumes it is not one yet, `design/todo.md`)
	let given = "function same = (task: Task<Integer>): Task<Integer> => task\nfunction twice = (task: Task<Integer>): Task<Integer> => same(same(task))\n";
	assert_eq!(moves_of(&format!("{header}{given}"), "task"), [true, false]);
	let awaited =
		"async function wait = (task: Task<Integer>): Integer => await task catch error => -1\n";
	assert_eq!(moves_of(&format!("{header}{awaited}"), "task"), [false]);
	let ignored = "function ignore = (task: Task<Integer>): Integer => 0\n";
	assert_eq!(
		moves_of(&format!("{header}{ignored}"), "task"),
		Vec::<bool>::new()
	);
}

/// One test for lets and parameters: a binding its function owns moves
/// when its copy copies memory or when it can't be copied (a bare task).
#[test]
fn a_value_that_cannot_be_copied_moves_like_a_parameter() {
	let header = "async function compute = (value: Integer): Integer => value + 1\n";
	let local =
		"function begin = (): Task<Integer> => {\n\tlet task = start compute(1)\n\ttask\n}\n";
	assert_eq!(moves_of(&format!("{header}{local}"), "task"), [true]);
	let parameter = "function same = (task: Task<Integer>): Task<Integer> => task\n";
	assert_eq!(moves_of(&format!("{header}{parameter}"), "task"), [true]);
}

/// A default value may read the parameters before it, never take one: the
/// body owns it (`MEM002`); a value that can be copied is copied there.
#[test]
fn a_default_value_cannot_take_a_parameter() {
	let taken = include_str!(
		"../../../../design/reviews/repros/moves-consumed-parameters/default-store-previous.fa"
	);
	assert_default_takes(taken);
	let header = "async function compute = (value: Integer): Integer => value + 1\nfunction same = (tasks: Array<Task<Integer>>): Array<Task<Integer>> => tasks\n";
	let taking = [
		// the default itself, in a declaration, a method, a function literal
		"function keep = (tasks: Array<Task<Integer>>, other: Array<Task<Integer>> = tasks): Integer => tasks.length + other.length\n",
		"function keep = (task: Task<Integer>, other: Task<Integer> = task): Task<Integer> => other\n",
		"type Example = {\n\tvalue: Integer\n\tfunction keep = (self, tasks: Array<Task<Integer>>, other: Array<Task<Integer>> = tasks): Integer => self.value + other.length\n}\n",
		"function apply = (callback: (tasks: Array<Task<Integer>>) => Integer): Integer => 0\nconsole.log(apply((tasks: Array<Task<Integer>>, other: Array<Task<Integer>> = tasks): Integer => other.length))\n",
		// given to a call that consumes it
		"function keep = (tasks: Array<Task<Integer>>, other: Array<Task<Integer>> = same(tasks)): Integer => other.length\n",
	];
	for source in taking {
		assert_default_takes(&format!("{header}{source}"));
	}
	let copied = "function keep = (items: Array<Integer>, count: Integer = do {\n\tlet other = items\n\tother.length\n}): Integer => count\nconsole.log(keep([1]))\n";
	assert!(!codes(copied).contains(&"MEM002"));
	let read = "function keep = (tasks: Array<Task<Integer>>, count: Integer = tasks.length): Integer => count\nconsole.log(keep([]))\n";
	assert!(!codes(read).contains(&"MEM002"));
	let unreachable = include_str!(
		"../../../../design/reviews/repros/moves-consumed-parameters/default-dead-branch.fa"
	);
	assert!(
		!codes(unreachable).contains(&"MEM002"),
		"{:?}",
		messages(unreachable)
	);
	let copied_directly = "function keep = (items: Array<Integer>, other: Array<Integer> = items): Integer => items.length + other.length\nconsole.log(keep([1]))\n";
	assert!(!codes(copied_directly).contains(&"MEM002"));
}

fn assert_default_takes(source: &str) {
	let found = messages(source);
	assert!(
		found
			.iter()
			.any(|message| message.starts_with("MEM002 a default value can't take the parameter")),
		"{source}\n{found:?}"
	);
}

/// A store a later event may read keeps the copy decision of a `let`: in a
/// loop, before a local function that reads it runs (both refused for a
/// value that can't be copied, `MEM002`).
#[test]
fn a_consumed_parameter_read_later_is_not_moved() {
	let header = "type Holder = { task: Task<Integer> }\n";
	let looped = "function collect = (task: Task<Integer>, count: Integer): Array<Task<Integer>> => {\n\tmutable tasks: Array<Task<Integer>> = []\n\tfor index in 0..count {\n\t\ttasks.push(task)\n\t}\n\ttasks\n}\n";
	let source = format!("{header}{looped}");
	assert_eq!(moves_of(&source, "task"), [false]);
	assert!(codes(&source).contains(&"MEM002"));
	let local = "function hold = (tasks: Array<Task<Integer>>): Array<Array<Task<Integer>>> => {\n\tfunction count = (): Integer => tasks.length\n\tmutable all: Array<Array<Task<Integer>>> = []\n\tall.push(tasks)\n\tconsole.log(count())\n\tall\n}\n";
	assert_eq!(moves_of(local, "tasks"), [false, false]);
	assert!(codes(local).contains(&"MEM002"));
}

/// The rule is by category: a value holding a task is consumed (moved), a
/// resource parameter is borrowed (never moved, `MEM002` when stored).
#[test]
fn a_parameter_moves_by_the_category_of_its_type() {
	let unique = "function keep = (tasks: Array<Task<Integer>>, flag: Boolean): Array<Task<Integer>> => {\n\tconsole.log(tasks.length)\n\tif flag { tasks } else { [] }\n}\n";
	assert_eq!(moves_of(unique, "tasks"), [false, true]);
	let resource = "type Handle = {\n\tid: Integer\n\tfunction destroy = (self) => {\n\t\tconsole.log(self.id)\n\t}\n}\nfunction keep = (handle: Handle): Integer => {\n\tlet kept = handle\n\t0\n}\n";
	let mut session = Session::new();
	let file = session.set_source("handle.foreign", std::sync::Arc::from(resource));
	session.analyze_file(file);
	assert_eq!(moves_in(&session, file, "handle"), [false]);
	let diagnostics = session.diagnostics(file);
	assert!(
		diagnostics
			.iter()
			.any(|diagnostic| diagnostic.code.id == "MEM002")
	);
}

/// The bindings of a consumed parameter's pattern are owned like the
/// parameter (E3f): defined at the entry of the body, each moves at its
/// last use; a copyable holder's bindings are not consumed.
#[test]
fn a_consumed_parameter_pattern_binding_moves_at_its_last_use() {
	let header = "type Holder = { tasks: Array<Task<Integer>>, count: Integer }\n";
	let object = "function keep = ({ tasks }: Holder): Array<Task<Integer>> => tasks\n";
	assert_eq!(moves_of(&format!("{header}{object}"), "tasks"), [true]);
	let read = "function keep = ({ tasks, count }: Holder): Array<Task<Integer>> => {\n\tconsole.log(tasks.length + count)\n\ttasks\n}\n";
	assert_eq!(moves_of(&format!("{header}{read}"), "tasks"), [false, true]);
	let tuple = "function first = ((tasks, other): (Array<Task<Integer>>, Array<Task<Integer>>)): Array<Task<Integer>> => tasks\n";
	assert_eq!(moves_of(tuple, "tasks"), [true]);
	let nested = "type Outer = { holder: Holder }\nfunction keep = ({ holder { tasks } }: Outer): Array<Task<Integer>> => tasks\n";
	assert_eq!(moves_of(&format!("{header}{nested}"), "tasks"), [true]);
	let looped = "function keep = ({ tasks }: Holder, count: Integer): Array<Array<Task<Integer>>> => {\n\tmutable all: Array<Array<Task<Integer>>> = []\n\tfor index in 0..count {\n\t\tall.push(tasks)\n\t}\n\tall\n}\n";
	let source = format!("{header}{looped}");
	assert_eq!(moves_of(&source, "tasks"), [false]);
	assert!(codes(&source).contains(&"MEM002"));
	let copyable = "type Bag = { items: Array<Integer> }\nfunction keep = ({ items }: Bag): Array<Integer> => items\n";
	assert_eq!(moves_of(copyable, "items"), [false]);
}

#[test]
fn a_return_can_move_before_a_textually_later_read() {
	let source = "function choose = (flag: Boolean): Array<Integer> => { let items = [1]\nif flag { return items }\nconsole.log(items)\nitems }\n";
	assert_eq!(transfers(source), [true, false, true]);
}

#[test]
fn a_reference_and_a_later_local_call_keep_the_owner_alive() {
	let source = "function run = () => { let items = [1]\nuse alias = items\nlet held = items\nconsole.log(alias, held) }\n";
	assert_eq!(transfers(source), [false, false]);
	let source = "function run = () => { let items = [1]\nfunction read = () => items.length\nlet held = items\nconsole.log(read(), held) }\n";
	assert_eq!(transfers(source), [false, false]);
	// a write through a `mutable use` is a use of the place it designates
	let source = "function run = () => { mutable items = [1]\nmutable use alias = items\nlet held = items\nalias = [2]\nconsole.log(held) }\n";
	assert_eq!(codes(source), Vec::<&str>::new());
	assert_eq!(transfers(source), [false, false]);
}

#[test]
fn earlier_arguments_borrow_until_the_call_finishes() {
	let source = "function both = (left: Array<Integer>, right: { items: Array<Integer> }) => console.log(left, right.items)\nfunction run = () => { let items = [1]\nboth(items, { items = items }) }\n";
	assert_eq!(transfers(source), [false, false]);
	// an item stored through a conditional: each branch's result
	let source = "function run = () => { let items = [1]\nmutable all: Array<Array<Integer>> = []\nall.push(if items.length > 0 { items } else { [] })\nconsole.log(all) }\n";
	assert_eq!(transfers(source), [false, true]);
}

#[test]
fn an_alias_argument_borrows_the_owner_through_later_arguments() {
	let source = "function both = (left: Array<Integer>, right: { items: Array<Integer> }) => console.log(left, right.items)\nfunction run = () => { let items = [1]\nuse alias = items\nboth(alias, { items = items }) }\n";
	assert_eq!(transfers(source), [false, false]);
}

#[test]
fn later_failure_edges_keep_the_original_owner_live() {
	let source = "function run = (text: String): Integer => { let items = [1]\nlet held = do { (items, Integer.parse(text)) } catch _error => { console.log(items)\n([], 0) }\nheld[1] }\n";
	assert_eq!(transfers(source), [false, false]);
}

/// A field or an item of a literal is a store like any other; a later
/// sibling that reads or writes the source keeps it a copy.
#[test]
fn storing_a_literal_item_transfers_at_its_last_use() {
	let source = "function run = (): Array<Array<Integer>> => { let items = [1]\n[items] }\n";
	assert_eq!(transfers(source), [true]);
	let source = "function run = (): { nested: Array<Integer> } => { let items = [1]\n{ nested = items } }\n";
	assert_eq!(transfers(source), [true]);
	let source =
		"function run = (): (Array<Integer>, Integer) => { let items = [1]\n(items, 2) }\n";
	assert_eq!(transfers(source), [true]);
	let source = "function run = (): { items: Array<Integer>, count: Integer } => { let items = [1]\n{ items, count = items.length } }\n";
	assert_eq!(transfers(source), [false, false]);
	let source = "function run = (): { items: Array<Integer>, count: Integer } => { let items = [1]\n{ count = items.length, items } }\n";
	assert_eq!(transfers(source), [false, true]);
}

/// A failing pattern has a failure edge: the handler reads the source.
#[test]
fn a_failing_pattern_keeps_the_owner_live_for_its_handler() {
	let source = "function run = (values: Array<Integer>): Integer => { let items = [1]\nlet result = do { mutable held = items\nlet [first] = values\nheld.length + first } catch _error => items.length\nresult }\n";
	assert_eq!(transfers(source), [false, false]);
}

#[test]
fn a_replacement_ends_the_previous_value_before_the_back_edge() {
	let source = "function run = (count: Integer) => { mutable items = [1]\nfor index in 0..count { let held = items\nitems = [index]\nconsole.log(held) } }\n";
	assert_eq!(transfers(source), [true, false]);
	// a list built by replacement moves its previous root; a later reader
	// keeps its copy
	let source = "type Link = { value: Integer, next: Link? }\nfunction run = (count: Integer): Integer => { mutable items: Link? = None\nfor index in 0..count { items = Link { value = index, next = items } }\nmutable total = 0\nmutable cursor = items\nwhile cursor is Link { total += cursor.value\ncursor = cursor.next }\nitems = copy items\ntotal }\n";
	assert_eq!(transfers(source), [false, true, false, false, false]);
	// `x = x + text` moves the left string into the result
	let source = "function run = (count: Integer): String => { mutable items = \"\"\nfor index in 0..count { items = items + \"{index}\" }\nitems }\n";
	assert_eq!(transfers(source), [false, true, true]);
	// a growing collection reset with `[]` keeps its memory: the reset reads
	// the old value, so a copy taken before it is not a move
	let source = "function run = (): Integer => { mutable items: GrowingArray<Integer> = [1, 2]\nlet kept = items\nitems = []\nitems.push(3)\nkept.length + items.length }\n";
	assert_eq!(transfers(source), [false, false, false, false]);
}

/// A pattern binding is not a source of a move, and a sibling that writes
/// the source is a later use.
#[test]
fn a_pattern_binding_and_a_written_sibling_keep_the_copy() {
	let pattern = "function run = (): Integer => { let pair = ([1, 2, 3], 4)\nlet (items, count) = pair\nmutable other = items\nother.push(5)\npair[0].length + count }\n";
	assert_eq!(transfers(pattern), [false]);
	let sibling = "function run = (): Integer => { mutable items = [1, 2, 3]\nlet holder = { kept = items, last = items.pop() }\nholder.kept.length }\n";
	assert_eq!(transfers(sibling), [false, false]);
}

/// Review 34-35: an invalidated reference is reported once per invalidation,
/// and the fix never repeats a call that would add another element.
#[test]
fn an_invalidated_reference_is_reported_once_with_a_useful_fix() {
	let duplicate = "function run = () => {
	mutable numbers: Array<Integer> = [1, 2, 3]
	mutable iterator = numbers.values()
	numbers.push(4)
	console.log(iterator.next())
}
run()
";
	let found = codes(duplicate);
	assert_eq!(
		found.iter().filter(|&&code| code == "REF001").count(),
		1,
		"{found:?}"
	);
	let cascade = "type Person = { name: String }
function run = (leaving: Boolean) => {
	mutable people: Pool<Person> = []
	use ana = people.add(Person { name = \"Ana\" })
	if leaving {
		people.delete(ana)
	}
	console.log(ana.name)
	console.log(ana.name)
}
run(true)
";
	let (session, file) = analyze_source(cascade);
	let messages: Vec<&str> = session
		.diagnostics(file)
		.iter()
		.map(|diagnostic| diagnostic.message.as_str())
		.collect();
	assert_eq!(messages.len(), 1, "{messages:#?}");
	assert!(messages[0].contains("find"), "{messages:#?}");
	assert!(
		!messages[0].contains("use ana = people.add"),
		"{messages:#?}"
	);
}

/// Review 37: `E-OPT-1` quotes the operand that may be `none`.
#[test]
fn an_optional_operand_is_quoted_alone() {
	let source = "function f = (x: Integer?): Integer => x + 1\n";
	let (session, file) = analyze_source(source);
	let messages: Vec<&str> = session
		.diagnostics(file)
		.iter()
		.map(|diagnostic| diagnostic.message.as_str())
		.collect();
	assert_eq!(messages.len(), 1, "{messages:#?}");
	assert!(
		messages[0].starts_with("`x` may be `none`"),
		"{messages:#?}"
	);
}

#[test]
fn copying_a_closure_keeps_its_escape_checks() {
	assert_eq!(
		codes(
			"type Action = () => Void\nfunction make = (): Action => { mutable count = 0\nfunction change = () => { count += 1 }\ncopy change }\n"
		),
		["REF021"]
	);
}

/// A value that leaves through a result position (a branch, a block, a
/// loop's `break` value) leaves as it would written directly: a task taken
/// there is consumed (`MEM002` on a later read), and the last use of a
/// local there moves.
#[test]
fn a_store_takes_each_result_of_its_value() {
	let branch = include_str!(
		"../../../../design/reviews/repros/moves-consumed-parameters/store-of-a-branch.fa"
	);
	assert!(codes(branch).contains(&"MEM002"), "{:?}", messages(branch));
	let header = "function make = (): Array<Integer> => [1]\n";
	let moved = [
		"function pick = (flag: Boolean): Array<Integer> => {\n\tlet items = make()\n\tlet other = if flag { items } else { [] }\n\tother\n}\n",
		"function pick = (count: Integer): Array<Integer> => {\n\tlet items = make()\n\tlet other = loop {\n\t\tif count > 0 {\n\t\t\tbreak items\n\t\t}\n\t\tbreak []\n\t}\n\tother\n}\n",
	];
	for source in moved {
		assert_eq!(
			moves_of(&format!("{header}{source}"), "items"),
			[true],
			"{source}"
		);
	}
	// a result the checker knows can't run takes nothing, whatever wraps it
	let task_header = "async function compute = (value: Integer): Integer => value + 1\n";
	let dead = [
		"function test = (tasks: Array<Task<Integer>>): Integer => {\n\tlet other = if false { ((tasks)) } else { [] }\n\tother.length + tasks.length\n}\n",
		"function test = (tasks: Array<Task<Integer>>, count: Integer): Integer => {\n\tlet other = if count == 0 { when count is {\n\t\t1 => tasks\n\t\telse => []\n\t} } else { [] }\n\tother.length + tasks.length\n}\n",
	];
	for source in dead {
		let source = format!("{task_header}{source}");
		assert!(
			!codes(&source).contains(&"MEM002"),
			"{source}\n{:?}",
			messages(&source)
		);
	}
	let read_later = "function pick = (flag: Boolean): Integer => {\n\tlet items = make()\n\tlet other = if flag { items } else { [] }\n\tother.length + items.length\n}\n";
	assert_eq!(
		moves_of(&format!("{header}{read_later}"), "items"),
		[false, false]
	);
}

#[test]
fn a_function_type_missing_an_effect_names_it() {
	let source = "type Player = { score: Integer, name: String }\n\
		function addBonus = (player: Player) mutates player => {\n\
		\tplayer.score += 10\n\
		}\n\
		let callback: (player: Player) => Void = addBonus\n\
		type Score = (someone: Player) => Void mutates someone.score\n\
		let score: Score = addBonus\n\
		function rename = (first: Player, second: Player) mutates second.name => {\n\
		\tsecond.name = first.name\n\
		}\n\
		let renamed: (one: Player, two: Player) => Void mutates one.name = rename\n";
	let messages = messages(source);
	let expected = [
		"`addBonus` mutates `player`, but the function type doesn't declare it",
		"`addBonus` mutates `player`, but the function type doesn't declare it",
		"`rename` mutates `second.name`, but the function type doesn't declare it",
	];
	assert_eq!(messages.len(), expected.len(), "{messages:#?}");
	for (message, expected) in messages.iter().zip(expected) {
		assert!(message.contains(expected), "{message}");
	}
}

#[test]
fn a_stored_lambda_missing_an_effect_names_it_and_where_it_is_stored() {
	let source = "type Lists = { text: Array<Integer>, other: Array<Integer> }\n\
		type Plain = (lists: Lists) => Void\n\
		function keep = (action: Plain): Plain => action\n\
		let kept = keep((items) => { items.other.push(1) })\n\
		mutable counter = 0\n\
		type Holder = { action: Plain }\n\
		let holder = Holder { action = (_items) => { counter += 1 } }\n\
		let written = keep((items) mutates items.text => { items.text.push(1) })\n";
	let messages = messages(source);
	let expected = [
		"this function is stored (`keep` keeps its parameter `action`), so its type `(Lists) => Void` must declare its effects: this function mutates `items.other`, but the function type doesn't declare it",
		"this function is stored, so its type `(Lists) => Void` must declare its effects: this function mutates `counter`, but the function type doesn't declare it",
		"this function mutates `items.text`, but the function type doesn't declare it",
	];
	assert_eq!(messages.len(), expected.len(), "{messages:#?}");
	for (message, expected) in messages.iter().zip(expected) {
		assert!(message.contains(expected), "{message}");
	}
}

#[test]
fn a_method_missing_an_effect_names_it_without_its_receiver() {
	let source = "type Leaf = { text: Array<Integer> }\n\
		type Tool = {\n\
		\tfunction change = (self, first: Leaf, second: Leaf) mutates first.text => {\n\
		\t\tfirst.text = second.text\n\
		\t}\n\
		}\n\
		let tool = Tool {}\n\
		let wrong: (one: Leaf, two: Leaf) => Void mutates two = tool.change\n\
		let right: (one: Leaf, two: Leaf) => Void mutates one = tool.change\n";
	let messages = messages(source);
	assert_eq!(messages.len(), 1, "{messages:#?}");
	assert!(
		messages[0]
			.contains("`change` mutates `first.text`, but the function type doesn't declare it"),
		"{}",
		messages[0]
	);
}
