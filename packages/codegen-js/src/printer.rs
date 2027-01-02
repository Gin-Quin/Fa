//! The text of the JavaScript tree: tabs, semicolons, double quotes, braces always, and the
//! parentheses the precedence needs.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

use fa_ir::{
	Builtin, FloatFunction, FunctionId, Kind, Label, LocalId, ModuleId, Ownership, Place, Program,
	Type, field_names, is_tuple,
};

use crate::helpers::{self, CAUGHT, FAILURE};
use crate::names::Names;
use crate::tree::{
	Callee, Duration, Expression, Function, Helper, ITEM, Iteration, Module, Operator, PEER, Read,
	Source, Statement, TemplatePart, holds_recursion, inline_data, is_large,
};
use crate::{Host, foreign, observers, page, platform, tasks, workers};

/// The precedence levels of the operators the output uses, from the loosest.
const CONDITIONAL: u8 = 1;
/// `??` is looser than `||` here, so that the two never stand side by side without parentheses,
/// which JavaScript refuses.
const COALESCE: u8 = 2;
const OR: u8 = 3;
const AND: u8 = 4;
const BIT_OR: u8 = 5;
const BIT_XOR: u8 = 6;
const BIT_AND: u8 = 7;
const EQUALITY: u8 = 8;
const RELATIONAL: u8 = 9;
const SHIFT: u8 = 10;
const ADDITIVE: u8 = 11;
const MULTIPLICATIVE: u8 = 12;
const UNARY: u8 = 13;
const PRIMARY: u8 = 14;

pub fn print(module: &Module, program: &Program, names: &Names, host: Host) -> String {
	let layouts = program.layouts.references().collect::<Vec<_>>();
	let tables = typed_tables(program);
	let functions = program.functions.iter();
	let mutable_modules = functions.flat_map(|f| f.mutable_modules().map(|(_, id)| id));
	let mutable_modules = mutable_modules.collect();
	let mut printer = Printer {
		layouts: &layouts,
		tables: &tables,
		fragments: false,
		rounds_integers: module.rounds_integers,
		catch_limits: module.catch_limits,
		uses_observers: module.uses_observers,
		reads_closing: module.reads_closing,
		host,
		program,
		names,
		output: String::new(),
		helpers: BTreeMap::new(),
		tasks: BTreeSet::new(),
		observers: BTreeSet::new(),
		observes_parts: false,
		uses_views: Cell::new(false),
		saved_indices: RefCell::new(None),
		calls_stop: false,
		fails: false,
		function: module.top_level.id,
		mutable_modules: &mutable_modules,
		imports: BTreeMap::new(),
		selections: BTreeMap::new(),
		assigned: Vec::new(),
		references: Vec::new(),
		rebound: Vec::new(),
		taken: Vec::new(),
		hidden_tags: Vec::new(),
		loops: Vec::new(),
		depth: 0,
		callbacks: Vec::new(),
		tree_copies: Vec::new(),
		tree_views: Vec::new(),
		tree_equalities: tables.iter().copied().flat_map(table_comparisons).collect(),
		copies: Vec::new(),
		equalities: Vec::new(),
		deferring: None,
		exact_copies: false,
		shows_workers: (program.functions.iter())
			.flat_map(|function| function.body.all_statements())
			.any(reads_worker),
	};
	let mut sections = Vec::from_iter(foreign::start(program));
	if let Host::Bun = host {
		sections.push(platform::files(program, false));
	}
	let sends_actions = workers::are_used(program);
	if !program.modules.is_empty() {
		sections.push("const $modules = [];\n".to_string());
	}
	for function in &module.functions {
		printer.function(function);
		sections.push(std::mem::take(&mut printer.output));
	}
	// The loop of the tasks catches the limits itself, also in the turns that a timer starts.
	let is_async = |entry: &Function| program.function(entry.id).is_async;
	let is_guarded = module.catch_limits && !entries(module).iter().all(is_async);
	if sends_actions {
		printer.line("if ($lane > 0) {");
		printer.line("\t$serve();");
		printer.line("} else {");
		printer.depth += 1;
	}
	if is_guarded {
		printer.line("try {");
		printer.depth += 1;
		printer.entries(module);
		printer.depth -= 1;
		printer.line("} catch (error) {");
		printer.depth += 1;
		printer.line("$limit(error);");
		printer.depth -= 1;
		printer.line("}");
	} else {
		printer.entries(module);
	}
	if sends_actions {
		printer.depth -= 1;
		printer.line("}");
	}
	sections.push(std::mem::take(&mut printer.output));
	let mut lane_state = None;
	let mut shares = false;
	if sends_actions {
		let reach = workers::Reach::of(program);
		let actions = reach.actions.iter().map(|&action| names.function(action));
		let shared = Vec::from_iter(reach.modules.iter().map(|&id| printer.shared(id)));
		shares = !shared.is_empty();
		lane_state = Some(workers::state(host, &Vec::from_iter(actions), &shared));
	}
	if printer.helpers.contains_key(&Helper::TreeText) {
		sections.push(printer.layout_text());
	}
	sections.push(printer.view_function());
	// Comparing tables copies them.
	sections.extend(printer.equality_functions());
	sections.extend(printer.copy_functions());
	if printer.uses_views.get() {
		printer.helpers.entry(Helper::View).or_default();
	}
	if printer.helpers.contains_key(&Helper::CheckedPower)
		|| printer.helpers.contains_key(&Helper::RoundedBigPower)
	{
		printer.helpers.entry(Helper::Power).or_default();
	}
	if printer.helpers.keys().any(|helper| {
		matches!(
			helper,
			Helper::Table | Helper::TablePut | Helper::TableEqual | Helper::KeyIndex
		)
	}) {
		if printer.helpers.contains_key(&Helper::Table) {
			printer.helpers.entry(Helper::TablePut).or_default();
		}
		printer.helpers.entry(Helper::TableEqual).or_default();
		printer.helpers.entry(Helper::KeyIndex).or_default();
	}
	for (&helper, &bounded) in &printer.helpers {
		let text = match helper {
			Helper::Forward if module.uses_tasks => tasks::FORWARD.to_string(),
			_ => helpers::text(helper, bounded),
		};
		sections.push(text);
	}
	let runtime = printer.runtime();
	let mut uses = observers::Uses::of(&printer.observers, printer.observes_parts, &runtime, host);
	uses.shares = shares;
	sections.splice(0..0, lane_state);
	if !printer.observers.is_empty() {
		sections.splice(0..0, uses.state());
		sections.extend(uses.texts(&printer.observers));
	}
	if runtime.contains(&tasks::Helper::Core) {
		sections.insert(0, tasks::STATE.to_string());
	}
	sections.extend((runtime.iter()).map(|&helper| uses.select(tasks::text(helper).0)));
	if printer.helpers.keys().any(|helper| helper.checks_result()) {
		sections.push(helpers::overflow(printer.calls_stop));
	}
	if printer.calls_stop {
		sections.push(helpers::stop(!module.tests.is_empty()));
	}
	if printer.fails {
		sections.push(helpers::FAILURE_CLASS.to_string());
	}
	if is_guarded || runtime.contains(&tasks::Helper::Run) {
		sections.push(helpers::LIMIT.to_string());
	}
	sections.retain(|section| !section.is_empty());
	sections.join("\n")
}

/// The entries that the module can run.
fn entries(module: &Module) -> &[Function] {
	match module.tests.as_slice() {
		[] => std::slice::from_ref(&module.top_level),
		tests => tests,
	}
}

/// A direct path with its already evaluated indices. The reference itself
/// allocates no object at run time.
#[derive(Clone)]
struct Reference {
	place: Place,
	indices: Vec<String>,
	present: Option<String>,
}

/// The types that a generated function goes over, with what it gives or compares them with.
type Pairs<'program, Target> = Vec<(&'program Type, Target)>;

struct Printer<'program> {
	layouts: &'program [Type],
	/// The tables that compare their items by type. Their comparisons start `tree_equalities`.
	tables: &'program [&'program Type],
	fragments: bool,
	rounds_integers: bool,
	catch_limits: bool,
	uses_observers: bool,
	reads_closing: bool,
	host: Host,
	program: &'program Program,
	names: &'program Names,
	output: String,
	/// The helpers the program calls, each with whether one of its calls passes bounds.
	helpers: BTreeMap<Helper, bool>,
	/// The parts of the runtime of the tasks that the program calls.
	tasks: BTreeSet<tasks::Helper>,
	/// The parts of the runtime of the observers that the program calls, and whether a path to
	/// what it reads or changes has steps.
	observers: BTreeSet<observers::Helper>,
	observes_parts: bool,
	/// Whether a place shows a part of a collection. A cell, because a place only reads the printer.
	uses_views: Cell<bool>,
	/// The names given to the indices of a place that a task uses later, with their values now.
	saved_indices: RefCell<Option<Vec<(String, String)>>>,
	calls_stop: bool,
	/// Whether the module throws or catches a failure, which needs the class of failures.
	fails: bool,
	/// The function whose statements are printed, with the locals it assigns again and the
	/// labels of the loops around the current statement.
	function: FunctionId,
	mutable_modules: &'program BTreeSet<ModuleId>,
	imports: BTreeMap<LocalId, String>,
	selections: BTreeMap<LocalId, (Place, String)>,
	assigned: Vec<bool>,
	/// Direct JavaScript destinations, resolved when a borrow is printed.
	references: Vec<Option<Reference>>,
	rebound: Vec<bool>,
	/// The locals that lose a part.
	taken: Vec<bool>,
	hidden_tags: Vec<bool>,
	loops: Vec<Label>,
	depth: usize,
	/// Callback parameters replace the local scope while printing an array operation.
	callbacks: Vec<Vec<(String, &'program Type)>>,
	/// The recursive types that the copies of the program read and give, then those of its views
	/// and of its equalities. The flag tells an exact copy, and an equality of keys.
	tree_copies: Pairs<'program, (Type, bool)>,
	tree_views: Pairs<'program, Type>,
	tree_equalities: Pairs<'program, (&'program Type, bool)>,
	/// The large types that the copies and the equalities of the program go over.
	copies: Pairs<'program, (Type, bool)>,
	equalities: Pairs<'program, (&'program Type, bool)>,
	/// The helper whose loop gives their turn to the children of a recursive value, in the
	/// functions that it calls.
	deferring: Option<Helper>,
	/// A generic helper reads every field of these copies: they leave the hidden ones behind.
	exact_copies: bool,
	/// Someone reads what a worker shows.
	shows_workers: bool,
}

impl<'program> Printer<'program> {
	/// The parts of the runtime of the tasks that the program calls, with those that they need.
	fn runtime(&mut self) -> BTreeSet<tasks::Helper> {
		let mut found = BTreeSet::new();
		let mut pending = Vec::from_iter(std::mem::take(&mut self.tasks));
		while let Some(helper) = pending.pop() {
			if found.insert(helper) {
				pending.extend(tasks::text(helper).1);
			}
		}
		// A task keeps the failure that ends it.
		self.fails |= found.contains(&tasks::Helper::Core);
		found
	}

	/// The number of a module value that an action reads, with what exposes it in another lane as
	/// [`Callee::Expose`] does in the program.
	fn shared(&mut self, module: ModuleId) -> String {
		let ty = &self.program.modules[module.index()];
		self.callbacks.push(vec![("value".into(), ty)]);
		let (copy, _) = self.copy(&ITEM.into(), ty);
		self.callbacks.pop();
		let exposed = match self.mutable_modules.contains(&module) {
			true => format!("({{ value, read: () => ({copy}) }})"),
			false => format!("() => ({copy})"),
		};
		format!("[{}, value => {exposed}]", module.index())
	}

	fn observers_helper(&mut self, helper: observers::Helper) -> &'static str {
		self.observers.insert(helper);
		observers::name(helper)
	}

	fn task_helper(&mut self, helper: tasks::Helper) -> &'static str {
		self.tasks.insert(helper);
		tasks::name(helper)
	}

	/// In a recursive layout, concatenate fragments on the explicit stack in
	/// `$treeText`. Generate the same field names and scalar formatting as
	/// for nonrecursive types, with each child deferred until its turn.
	fn layout_text(&mut self) -> String {
		self.fragments = true;
		self.line("function $treeParts($layout, $node) {");
		self.line("\tconst $child = (layout, value) => ({ layout, value });");
		self.line("\tswitch ($layout) {");
		for (index, edge) in self.layouts.iter().enumerate() {
			let shape = edge.unfold();
			self.callbacks.push(vec![("$node".into(), shape)]);
			let expression = crate::translate::layout_text(shape);
			let parts = self.expression(&expression, 0);
			self.callbacks.pop();
			self.line(&format!("\t\tcase {index}: return {parts};"));
		}
		self.line("\t}");
		self.line("}");
		self.fragments = false;
		std::mem::take(&mut self.output)
	}

	/// The copies of the nodes and of the large types.
	fn copy_functions(&mut self) -> Vec<String> {
		self.type_functions(
			("$treeNode", "$copy", "$node"),
			Helper::TreeCopy,
			|printer| [&printer.tree_copies, &printer.copies],
			|printer, (target, exact)| {
				printer.exact_copies = exact;
				let copy = Self::copy_record;
				printer.members(&ITEM.into(), &target, copy).0
			},
		)
	}

	/// The equalities of the nodes and of the large types.
	fn equality_functions(&mut self) -> Vec<String> {
		self.type_functions(
			("$treeSame", "$equal", "$node, $peer"),
			Helper::TreeEqual,
			|printer| [&printer.tree_equalities, &printer.equalities],
			|printer, (target, keys)| {
				let bindings = printer.callbacks.last_mut().expect("bound node");
				bindings.push(("$peer".into(), target));
				let [node, peer] = [ITEM.into(), PEER.into()];
				let source = printer.place_type(&node);
				let same = crate::translate::Translator::compare_members(
					(Operator::Equal, keys),
					(&node, source),
					(&peer, target),
				);
				printer.expression(&same, 0)
			},
		)
	}

	/// The view of a node for each pair. Reading a child makes the view of this child.
	fn view_function(&mut self) -> String {
		let mut cases = Vec::new();
		while let Some((source, target)) = self.tree_views.get(cases.len()).cloned() {
			self.callbacks.push(vec![("$node".into(), source)]);
			let view = Self::view_record;
			cases.push(self.members(&ITEM.into(), &target, view).0);
			self.callbacks.pop();
		}
		node_function("$treeView($pair, $node)", &cases)
	}

	/// The function that goes over a node, with a case for each pair of recursive types, then one
	/// function for each pair of large types. Printing a pair can add others to both lists.
	fn type_functions<Target: Clone>(
		&mut self,
		(node, name, parameters): (&str, &str, &str),
		helper: Helper,
		pairs: fn(&Self) -> [&Pairs<'program, Target>; 2],
		print: fn(&mut Self, Target) -> String,
	) -> Vec<String> {
		self.deferring = Some(helper);
		let mut cases = Vec::new();
		let mut functions = Vec::new();
		loop {
			let [trees, others] = pairs(self);
			let tree = trees.get(cases.len());
			let is_tree = tree.is_some();
			let Some((source, target)) = tree.or(others.get(functions.len())).cloned() else {
				break;
			};
			self.callbacks.push(vec![("$node".into(), source)]);
			let value = print(self, target);
			self.callbacks.pop();
			if is_tree {
				cases.push(value);
				continue;
			}
			let mut parameters = parameters.to_owned();
			if holds_recursion(source) {
				self.helpers.entry(helper).or_default();
				parameters.push_str(&format!(", $child = {}", helpers::name(helper)));
			}
			let index = functions.len();
			functions.push(format!(
				"function {name}{index}({parameters}) {{\n\treturn {value};\n}}\n"
			));
		}
		self.deferring = None;
		let signature = format!("{node}($pair, {parameters}, $child)");
		functions.insert(0, node_function(&signature, &cases));
		functions
	}

	/// What receives a recursive value: its helper, or the loop of this helper for a child.
	fn tree_helper(&mut self, helper: Helper) -> &'static str {
		if self.deferring == Some(helper) {
			return "$child";
		}
		self.helpers.entry(helper).or_default();
		helpers::name(helper)
	}

	/// The last argument of the function of a large type, which can hold such children.
	fn given_child(&self, helper: Helper, source: &Type) -> &'static str {
		match self.deferring == Some(helper) && holds_recursion(source) {
			true => ", $child",
			false => "",
		}
	}

	/// The equality of two places whose types are recursive or large.
	fn equal(&mut self, sides: &[Expression]) -> String {
		let [
			Expression::Place(left),
			Expression::Place(right),
			Expression::Boolean(keys),
		] = sides
		else {
			unreachable!("two compared places");
		};
		let [source, target] = [left, right].map(|place| self.place_type(place));
		let values = [left, right].map(|place| self.place(place)).join(", ");
		let helper = Helper::TreeEqual;
		if source.recursive_member() && target.recursive_member() {
			let pair = pair_number(&mut self.tree_equalities, source, (target, *keys));
			return format!("{}({pair}, {values})", self.tree_helper(helper));
		}
		let pair = pair_number(&mut self.equalities, source, (target, *keys));
		let child = self.given_child(helper, source);
		format!("$equal{pair}({values}{child})")
	}

	/// The first of the pairs that compare two items of a table by their types, when they need it.
	fn same_items(&mut self, table: &Type) -> Option<usize> {
		let index = self.tables.iter().position(|typed| *typed == table)?;
		self.helpers.entry(Helper::TreeEqual).or_default();
		Some(index * COMPARISONS)
	}

	fn entries(&mut self, module: &Module) {
		if module.tests.is_empty() {
			return self.entry(&module.top_level);
		}
		for (index, test) in module.tests.iter().enumerate() {
			self.line(&format!("if (process.argv[2] === \"{index}\") {{"));
			self.depth += 1;
			self.entry(test);
			self.depth -= 1;
			self.line("}");
		}
	}

	/// An async entry runs as a task. Its statements read the outcome of this task.
	fn entry(&mut self, entry: &Function) {
		self.enter(entry);
		if !self.program.function(entry.id).is_async {
			return self.statements(&entry.body);
		}
		let run = self.task_helper(tasks::Helper::Run);
		let name = self.names.function(entry.id);
		// The renderer starts the platform first, and says when the page closes.
		let start = page::start(self.program);
		let run = match &start {
			Some(start) => {
				self.line("let $close;");
				self.line(&format!("{start}(() => {{"));
				self.depth += 1;
				format!("$close = {run}")
			}
			None => run.to_owned(),
		};
		if entry.body.is_empty() {
			self.line(&format!("{run}({name});"));
		} else {
			let task = self.parameter("task");
			self.line(&format!("{run}({name}, {task} => {{"));
			self.block(&entry.body);
			self.line("});");
		}
		if start.is_some() {
			self.depth -= 1;
			self.line("}, () => $close?.());");
		}
	}

	fn function(&mut self, function: &Function) {
		let name = self.names.function(function.id);
		let source = self.program.function(function.id);
		if let Some(text) = page::function(self.program, name, source) {
			return self.output.push_str(&text);
		}
		if let Some(text) = platform::function(self.program, name, source) {
			if source.is_async {
				self.task_helper(tasks::Helper::External);
			}
			return self.output.push_str(&text);
		}
		if let Some(text) = foreign::function(self.program, self.names, function.id) {
			return self.output.push_str(&text);
		}
		self.enter(function);
		let parameters: Vec<&str> = (0..self.program.function(function.id).parameter_count)
			.map(|index| self.names.local(function.id, LocalId(index as u32)))
			.collect();
		let name = self.names.function(function.id);
		let keyword = match self.program.function(function.id).is_async {
			true => "function*",
			false => "function",
		};
		if schedules_children(&function.body) {
			self.helpers.entry(Helper::Drain).or_default();
			let input = parameters[0];
			self.line(&format!("function {name}({input}, $pending) {{"));
			self.depth += 1;
			self.line(&format!(
				"if ($pending === undefined) return $drain({name}, {input});"
			));
			self.depth -= 1;
		} else {
			self.line(&format!("{keyword} {name}({}) {{", parameters.join(", ")));
		}
		self.block(&function.body);
		self.line("}");
	}

	fn enter(&mut self, function: &Function) {
		self.function = function.id;
		let source = self.program.function(function.id);
		self.references = vec![None; source.locals.len()];
		self.hidden_tags = crate::translate::Marks::of(source).hidden_tags;
		self.selections.clear();
		let mut assigned = vec![false; source.locals.len()];
		let mut rebound = assigned.clone();
		// The payload of a union can be stored as the local itself.
		let whole = |place: &Place| self.path(place, 0, "").is_empty();
		mark_assigned(&function.body, &whole, &mut assigned, &mut rebound);
		let mut taken = vec![false; source.locals.len()];
		mark_loans(&source.body, &whole, &mut assigned, &mut taken);
		(self.assigned, self.rebound, self.taken) = (assigned, rebound, taken);
		self.imports = source
			.mutable_modules()
			.map(|(local, id)| (local, format!("$modules[{}].value", id.index())))
			.collect();
		for (i, parameter) in source.parameters().iter().enumerate() {
			if parameter.ownership == fa_ir::Ownership::Mutable || parameter.is_followed {
				let local = LocalId(i as u32);
				self.imports.insert(
					local,
					format!("{}.value", self.names.local(function.id, local)),
				);
			}
		}
		for statement in &source.body.statements {
			if let fa_ir::Statement::Expose { local, module } = statement
				&& self.mutable_modules.contains(module)
			{
				self.assigned[local.index()] = true;
			}
		}
	}

	fn local(&self, local: LocalId) -> &str {
		self.imports
			.get(&local)
			.map_or_else(|| self.names.local(self.function, local), String::as_str)
	}

	fn root(&self, local: LocalId) -> (&str, &'program Type) {
		if let Some(bindings) = self.callbacks.last() {
			let (name, value_type) = &bindings[local.index()];
			return (name, value_type);
		}
		(
			self.local(local),
			&self.program.function(self.function).local(local).value_type,
		)
	}

	fn place_type(&self, place: &Place) -> &'program Type {
		place
			.resolve_from(self.root(place.local).1, |_, _| {})
			.expect("validated place")
	}

	fn has_hidden_tag(&self, place: &Place) -> bool {
		let reference = self.callbacks.is_empty() && self.hidden_tags[place.local.index()];
		crate::tree::has_hidden_tag(place, self.root(place.local).1, reference)
	}

	fn binding(&self, local: LocalId) -> String {
		self.access(local, false)
	}

	fn access(&self, local: LocalId, writing: bool) -> String {
		if self.callbacks.is_empty()
			&& let Some(reference) = &self.references[local.index()]
		{
			let mut indices = reference.indices.iter();
			let target = self.path_with_indices(
				&reference.place,
				0,
				self.local(reference.place.local),
				|_, ty, prefix| {
					let key = indices.next().unwrap().clone();
					let key = self.saved(key, |_| self.rebound[local.index()]);
					if matches!(ty, Type::Map(_) | Type::Set(_)) {
						format!("$keyIndex({prefix}, {key})")
					} else {
						key
					}
				},
			);
			if !writing && let Some(present) = &reference.present {
				return format!("({present} ? {target} : undefined)");
			}
			return target;
		}
		self.root(local).0.into()
	}

	/// The last index on the way to an item, which a reference keeps with the others. A function
	/// that receives the item alone searches for it.
	fn slot_of(&mut self, pool: &Expression, place: &Place) -> String {
		if let Some(index) = place.indices().last() {
			return self.index(index);
		}
		let local = place.local;
		if let Some((_, keys)) = self.selections.get(&local) {
			return format!("{keys}.at(-1)");
		}
		let reference = self.references[local.index()].as_ref();
		if let Some(index) = reference.and_then(|reference| reference.indices.last()) {
			return self.saved(index.clone(), |_| self.rebound[local.index()]);
		}
		self.helpers.entry(Helper::PoolSlot).or_default();
		let pool = self.expression(pool, 0);
		format!("$poolSlot({pool}, {})", self.place(place))
	}

	fn is_slice(&self, place: &Place) -> bool {
		let last = place.path.last().or_else(|| {
			let reference = self.references[place.local.index()].as_ref()?;
			reference.place.path.last()
		});
		matches!(last, Some(fa_ir::PathStep::View(_)))
	}

	fn place(&self, place: &Place) -> String {
		self.path(place, 0, &self.binding(place.local))
	}

	/// Whether a store takes every item out of a lent collection, which the function has not moved
	/// away. The caller can know this very array, as an item of a variadic argument.
	fn empties(&self, place: &Place, value: &Expression) -> bool {
		let root = self.program.function(self.function).local(place.local);
		root.ownership != Ownership::Owned
			&& !self.taken[place.local.index()]
			&& matches!(value, Expression::Object(_, items) if items.is_empty())
			&& self.place_type(place).sequence_item().is_some()
	}

	/// A place that receives a value.
	fn destination(&self, place: &Place) -> String {
		self.path(place, 0, &self.access(place.local, true))
	}

	/// What a place holds once its value has left. A cleanup still reads the tag
	/// of a union whose payload is stored inline, and no alternative must match.
	fn moved(&self, place: &Place) -> &'static str {
		let mut inline = false;
		place
			.resolve_from(self.root(place.local).1, |record, _| {
				inline = inline_data(record.value_type);
			})
			.expect("validated place");
		if inline { "{}" } else { "undefined" }
	}

	/// What a place reads below `root`, which stands for the steps before `skip`.
	fn path(&self, place: &Place, skip: usize, root: &str) -> String {
		self.path_with_indices(place, skip, root, |index, _, _| self.index(index))
	}

	fn index(&self, index: &fa_ir::Operand) -> String {
		match index {
			fa_ir::Operand::Place(index) => self.saved(self.binding(index.local), |name| {
				name != self.names.local(self.function, index.local)
					|| self.assigned[index.local.index()]
			}),
			fa_ir::Operand::Constant(fa_ir::Constant::Integer(number)) => {
				let suffix = if fa_ir::Range::INT53.contains(*number) {
					""
				} else {
					"n"
				};
				format!("{number}{suffix}")
			}
			_ => unreachable!("validated index"),
		}
	}

	/// The name that keeps an index for a task, when its variable can change before the task uses
	/// the place.
	fn saved(&self, index: String, can_change: impl Fn(&str) -> bool) -> String {
		let mut saved = self.saved_indices.borrow_mut();
		let Some(saved) = saved.as_mut().filter(|_| can_change(&index)) else {
			return index;
		};
		let known = saved.iter().find(|(_, value)| *value == index);
		if let Some((name, _)) = known {
			return name.clone();
		}
		let name = self.parameter(&format!("index{}", saved.len()));
		saved.push((name.clone(), index));
		name
	}

	fn path_with_indices(
		&self,
		place: &Place,
		mut skip: usize,
		root: &str,
		mut index_name: impl FnMut(&fa_ir::Operand, &Type, &str) -> String,
	) -> String {
		let mut text = root.to_owned();
		place
			.resolve_from(self.root(place.local).1, |record, step| {
				if skip > 0 {
					skip -= 1;
					return;
				}
				match step {
					fa_ir::PathStep::AsArray | fa_ir::PathStep::AsSet | fa_ir::PathStep::AsMap => {}
					fa_ir::PathStep::Contents => text.push_str(".contents"),
					fa_ir::PathStep::Position(position) => {
						if !inline_data(record.value_type) {
							let index = position - record.offset;
							let field = &record.fields[index];
							if field.is_private() {
								text.push_str(&format!("[{}]", quoted(&field.name)));
							} else {
								text.push_str(&fa_ir::step(record.fields, index));
							}
						}
					}
					fa_ir::PathStep::Shared { name, .. } => {
						// Every participating tag carries an inline object.
						text.push_str(&member(name));
					}
					fa_ir::PathStep::View(bounds) => {
						self.uses_views.set(true);
						let first = index_name(&bounds[0], record.value_type, &text);
						let end = index_name(&bounds[1], record.value_type, &text);
						text = format!("$view({text}, {first}, {end})");
					}
					fa_ir::PathStep::Index(index) | fa_ir::PathStep::Byte(index) => {
						let position = index_name(index, record.value_type, &text);
						text.push('[');
						text.push_str(&position);
						text.push(']');
					}
				}
			})
			.expect("validated place");
		text
	}

	fn parameter(&self, name: &str) -> String {
		self.names
			.parameter(self.function, name, self.callbacks.len())
	}

	/// Parenthesize an expression where a leading brace would open a block.
	fn expression_outside_block(&mut self, value: &Expression) -> String {
		let text = self.expression(value, CONDITIONAL);
		if text.starts_with('{') {
			format!("({text})")
		} else {
			text
		}
	}

	/// The callback operates on an item and, for comparisons, its peer at the same index.
	fn iterate(
		&mut self,
		place: &Place,
		source: String,
		method: &Iteration,
		body: &Expression,
	) -> String {
		let item = self.place_type(place).sequence().unwrap().1;
		let is_pool = self.place_type(place).is_pool();
		// The filter skips the free slots.
		let source = match method {
			Iteration::Join if is_pool => format!("{source}.filter(() => true)"),
			_ => source,
		};
		if matches!(method, Iteration::Join) && matches!(body, Expression::Place(_)) {
			return format!(r#"{source}.join(", ")"#);
		}
		let parameter = self.parameter("item");
		let mut bindings = vec![(parameter.clone(), item)];
		let parameters = match method {
			Iteration::Every(other) | Iteration::Some(other) => {
				let index = self.parameter("index");
				let peer = format!("{}[{index}]", self.place(other));
				bindings.push((peer, self.place_type(other).array().unwrap().1));
				format!("({parameter}, {index})")
			}
			Iteration::Pair(other) => return self.pair_items(source, item, other, body),
			Iteration::Append { .. } => unreachable!("written by its call"),
			_ => parameter,
		};
		self.callbacks.push(bindings);
		let text = self.expression_outside_block(body);
		self.callbacks.pop();
		if self.fragments && matches!(method, Iteration::Join) {
			return format!(r#"{source}.map(({parameters}, $i) => [$i ? ", " : "", {text}])"#);
		}
		let name = match method {
			Iteration::Join | Iteration::Map => "map",
			Iteration::Every(_) => "every",
			Iteration::Some(_) => "some",
			Iteration::Pair(_) | Iteration::Append { .. } => unreachable!("written above"),
		};
		let mut call = format!("{source}.{name}({parameters} => {text})");
		if matches!(method, Iteration::Join) {
			call.push_str(r#".join(", ")"#);
		}
		call
	}

	/// Adds the items one by one: `items.push(...others)` overflows the stack on a large list.
	fn append(&mut self, arguments: &[Expression]) -> String {
		let [
			Expression::Place(receiver),
			Expression::Iterate {
				place,
				method: Iteration::Append { takes },
				body,
			},
		] = arguments
		else {
			unreachable!("a translated append");
		};
		let source = Expression::Place(place.clone());
		let source = match takes {
			true => Expression::Take(Box::new(source), vec![place.clone()]),
			false => source,
		};
		let source = self.expression(&source, PRIMARY);
		let from = self.place_type(place);
		let collection = self.place(receiver);
		let add = if self.place_type(receiver).is_pool() {
			self.helpers.entry(Helper::PoolAdd).or_default();
			format!("{}({collection}, ", helpers::name(Helper::PoolAdd))
		} else {
			format!("{collection}.push(")
		};
		let item = self.parameter("item");
		let (_, given) = from.collection().expect("a collection");
		self.callbacks.push(vec![(item.clone(), given)]);
		let value = self.expression(body, CONDITIONAL);
		self.callbacks.pop();
		match from.is_pool() {
			// It skips the free slots.
			true => format!("{source}.forEach(({item}) => {add}{value}))"),
			false => format!("for (const {item} of {source}) {add}{value})"),
		}
	}

	/// The equality of two pools, whose items have no order.
	fn pair_items(
		&mut self,
		source: String,
		item: &'program Type,
		other: &Place,
		body: &Expression,
	) -> String {
		let [one, peer] = ["item", "peer"].map(|name| self.parameter(name));
		let (_, other_item) = self.place_type(other).array().expect("a pool");
		(self.callbacks).push(vec![(one.clone(), item), (peer.clone(), other_item)]);
		// The search needs each answer at once.
		let deferring = self.deferring.take();
		let same = self.expression_outside_block(body);
		self.deferring = deferring;
		self.callbacks.pop();
		self.helpers.entry(Helper::PoolEqual).or_default();
		let other = self.place(other);
		format!("$poolEqual({source}, {other}, ({one}, {peer}) => {same})")
	}

	fn copy_free_slots(&mut self, pool: &Place, items: String) -> String {
		self.helpers.entry(Helper::PoolCopy).or_default();
		format!("$poolCopy({}, {items})", self.place(pool))
	}

	fn line(&mut self, text: &str) {
		for _ in 0..self.depth {
			self.output.push('\t');
		}
		self.output.push_str(text);
		self.output.push('\n');
	}

	fn block(&mut self, statements: &[Statement]) {
		self.depth += 1;
		self.statements(statements);
		self.depth -= 1;
	}

	/// One try per block, even for thousands of declarations. Only
	/// registrations reached before a failure run, in reverse order.
	fn statements(&mut self, statements: &[Statement]) {
		let mut remaining = statements.iter();
		for statement in remaining.by_ref() {
			if let Some(registration) = registration(statement) {
				self.protected(registration, remaining.as_slice());
				return;
			}
			self.statement(statement);
		}
	}

	fn protected(&mut self, first: Registration, statements: &[Statement]) {
		let mut registered = vec![first];
		registered.extend(statements.iter().filter_map(registration));
		let hoisted: BTreeSet<_> = registered[1..]
			.iter()
			.flatten()
			.map(|drop| drop.0)
			.collect();
		// Declarations reached later need a binding visible to finally.
		// A count also distinguishes later loop rounds and failed stores.
		let count = self.parameter("deferred");
		if registered.len() > 1 {
			self.line(&format!("let {count} = 1;"));
			for statement in statements {
				if let Statement::Declare { local, .. } = statement
					&& hoisted.contains(local)
				{
					self.line(&format!("let {};", self.local(*local)));
				}
			}
		}
		self.line("try {");
		self.depth += 1;
		let mut reached = 1;
		for statement in statements {
			match statement {
				Statement::Declare { local, value } if hoisted.contains(local) => {
					if let Some(value) = value {
						let value = self.expression(value, CONDITIONAL);
						self.line(&format!("{} = {value};", self.local(*local)));
					}
				}
				Statement::Defer { .. } | Statement::DeferDrain => {
					reached += 1;
					self.line(&format!("{count} = {reached};"));
				}
				_ => self.statement(statement),
			}
		}
		self.depth -= 1;
		let is_async = self.program.function(self.function).is_async;
		if registered.contains(&None) && (is_async || self.catch_limits) {
			// A limit of the engine ends the program before the other tasks go on.
			self.line("} catch (error) {");
			self.line("\t$limit(error);");
		}
		self.line("} finally {");
		self.depth += 1;
		for (i, registration) in registered.into_iter().enumerate().rev() {
			let mut conditions = Vec::new();
			if i > 0 {
				conditions.push(format!("{count} > {i}"));
			}
			let action = match registration {
				Some((local, destructor)) => {
					conditions.push(format!("$live${}", local.0));
					let destructor = self.names.function(destructor);
					format!("{destructor}({});", self.local(local))
				}
				None if is_async => {
					format!("yield* {}();", self.task_helper(tasks::Helper::Join))
				}
				None => {
					let flush = self.observers_helper(observers::Helper::Flush);
					match self.reads_closing {
						true => format!("{{ {flush}(); $tasks.isClosing = true; }}"),
						false => format!("{flush}();"),
					}
				}
			};
			self.line(&match conditions.is_empty() {
				true => action,
				false => format!("if ({}) {action}", conditions.join(" && ")),
			});
		}
		self.depth -= 1;
		self.line("}");
	}

	/// Convert the suffix below an owner to field names and frozen keys.
	/// A forwarded selection carries only this suffix across the next call.
	/// A table borrow captures the logical key. Deleting a different entry
	/// may move the physical row without invalidating the borrow.
	fn capture_keys(
		&mut self,
		place: &Place,
		indices: &mut [String],
		inherited: usize,
	) -> Vec<usize> {
		let mut position = 0;
		let mut keys = Vec::new();
		self.path_with_indices(place, 0, self.local(place.local), |_, ty, prefix| {
			let i = position;
			position += 1;
			if !matches!(ty, Type::Map(_) | Type::Set(_)) {
				return indices[i].clone();
			}
			let base = prefix;
			if i >= inherited {
				let field = if matches!(ty, Type::Map(_)) {
					"?.[0]"
				} else {
					""
				};
				indices[i] = format!("{base}[{}]{field}", indices[i]);
			}
			keys.push(i);
			format!("$keyIndex({base}, {})", indices[i])
		});
		if !keys.is_empty() {
			self.helpers.entry(Helper::KeyIndex).or_default();
		}
		keys
	}

	fn selection(&mut self, source: &fa_ir::Selected) -> (String, u8) {
		let mut place = source.place.clone();
		let mut indices = Vec::new();
		let mut tests = Vec::new();
		if let Some(reference) = &self.references[place.local.index()] {
			indices.extend_from_slice(&reference.indices);
			if let Some(present) = &reference.present {
				tests.push(present.clone());
			}
			let mut base = reference.place.clone();
			base.path.extend(place.path);
			place = base;
		}
		if let Some(guard) = &source.guard {
			let test = match guard {
				fa_ir::Operand::Constant(fa_ir::Constant::Boolean(b)) => b.to_string(),
				_ => self.place(guard.place().expect("checked guard")),
			};
			tests.push(test);
		}
		let inherited = indices.len();
		indices.extend(source.place.indices().map(|operand| self.index(operand)));
		for i in self.capture_keys(&place, &mut indices, inherited) {
			indices[i] = format!(
				"(($key) => $table => $table[$keyIndex($table, $key)])({})",
				indices[i]
			);
		}
		let mut indices = indices.into_iter();
		let mut keys = Vec::new();
		// The selected place may have a dynamic prefix itself. Pass only
		// the keys *below* this call's owner, which can be a prefix of
		// that dynamic selection or the very binding it was made from.
		let mut skip = source.owner.path.len();
		let mut trim = None;
		let mut owner = source.owner.local;
		if let Some(reference) = &self.references[owner.index()] {
			owner = reference.place.local;
			skip += reference.place.path.len();
		}
		if owner != place.local
			&& let Some((_, selection)) = self.selections.get(&place.local)
		{
			keys.push(format!("...{selection}"));
			if let Some((_, prefix)) = self.selections.get(&owner) {
				trim = Some(format!("{prefix}.length"));
			}
			skip = 0;
		}
		place
			.resolve(self.program.function(self.function), |record, step| {
				let key = match step {
					fa_ir::PathStep::Position(i) if !inline_data(record.value_type) => {
						Some(quoted(&record.fields[i - record.offset].name))
					}
					fa_ir::PathStep::Shared { name, .. } => Some(quoted(name)),
					fa_ir::PathStep::Contents => Some(quoted("contents")),
					fa_ir::PathStep::View(_) => {
						let start = indices.next().unwrap();
						let end = indices.next().unwrap();
						Some(format!(
							"(($a, $b) => $o => ({{ value: $view($o, $a, $b) }}))({start}, {end}), \"value\""
						))
					}
					fa_ir::PathStep::Byte(_) | fa_ir::PathStep::Index(_) => indices.next(),
					_ => None,
				};
				if skip > 0 {
					skip -= 1;
				} else if let Some(key) = key {
					keys.push(key);
				}
			})
			.expect("checked selection");
		let mut result = format!("[{}]", keys.join(", "));
		if let Some(trim) = trim {
			result.push_str(&format!(".slice({trim})"));
		}
		if tests.is_empty() {
			(result, PRIMARY)
		} else {
			(
				format!("{} ? {result} : undefined", tests.join(" && ")),
				CONDITIONAL,
			)
		}
	}

	/// Keep the final access assignable. In particular a replacement of
	/// an inline object does not leave a reference pointing at its old copy.
	fn resolve(&mut self, local: LocalId, owner: &Place, path: String, rebind: bool) {
		let name = format!("$keys${}", local.0);
		let mutable = self.rebound[local.index()];
		let keyword = if rebind {
			""
		} else if mutable {
			"let "
		} else {
			"const "
		};
		self.line(&format!("{keyword}{name} = {path};"));
		let present = self
			.root(local)
			.1
			.has_none()
			.then(|| format!("$present${}", local.0));
		if let Some(test) = &present {
			self.line(&format!("{keyword}{test} = {name} !== undefined;"));
		}
		if rebind {
			return;
		}
		let root = self.place(owner);
		self.helpers.entry(Helper::Parent).or_default();
		let parent = format!("$parent({root}, {name})");
		let target = if self.root(local).1.accepts(self.place_type(owner))
			|| self.hidden_tags[local.index()]
		{
			// The empty path selects the root itself or its data, including on
			// a later reseat. Keep both arms writable with the same final subscript.
			// Nothing replaces a whole slice.
			let setter = match self.is_slice(owner) {
				true => String::new(),
				false => format!(", set value($v) {{ {} = $v; }}", self.destination(owner)),
			};
			format!(
				"({name}.length ? {parent} : {{ get value() {{ return {root}; }}{setter} }})[{name}.at(-1) ?? \"value\"]"
			)
		} else {
			format!("{parent}[{name}.at(-1)]")
		};
		self.imports.insert(local, target);
		self.selections.insert(local, (owner.clone(), name));
		self.references[local.index()] = Some(Reference {
			place: local.into(),
			indices: Vec::new(),
			present,
		});
	}

	/// Capture indices at the declaration. The root and inline fields stay
	/// live, including when a later assignment replaces the whole object.
	fn borrow(&mut self, local: LocalId, place: &Place, rebind: bool, guard: Option<&Expression>) {
		if let Some((owner, mut path)) = self.selections.get(&place.local).cloned()
			&& (place.path.is_empty() || self.rebound[place.local.index()])
		{
			// A subplace of a movable selection freezes its parent's keys
			// too. Reading them again after `reuse` would select a sibling.
			if !place.path.is_empty() {
				path = self
					.selection(&fa_ir::Selected {
						owner: owner.clone(),
						place: place.clone(),
						guard: None,
					})
					.0;
			}
			if let Some(guard) = guard {
				let test = self.expression(guard, CONDITIONAL);
				path = format!("{test} ? {path} : undefined");
			}
			self.resolve(local, &owner, path, rebind);
			return;
		}
		let mut reference = self.references[place.local.index()]
			.clone()
			.unwrap_or_else(|| Reference {
				place: place.local.into(),
				indices: Vec::new(),
				present: None,
			});
		// A projection already requires its base to be present. A direct
		// alias of an optional reference snapshots its designation as well.
		if !place.path.is_empty() {
			reference.present = None;
		}
		if let Some(guard) = guard {
			let test = self.expression(guard, CONDITIONAL);
			reference.present = Some(match reference.present {
				Some(previous) => format!("{previous} && {test}"),
				None => test,
			});
		}
		let inherited = reference.indices.len();
		reference.place.path.extend_from_slice(&place.path);
		reference
			.indices
			.extend(place.indices().map(|index| self.index(index)));
		let keys = self.capture_keys(&reference.place, &mut reference.indices, inherited);
		if rebind {
			let previous = self.references[local.index()]
				.as_ref()
				.expect("declared reference");
			let mut targets = previous.indices.clone();
			let mut sources = reference.indices;
			if let Some(name) = &previous.present {
				targets.push(name.clone());
				sources.push(reference.present.unwrap_or_else(|| "true".into()));
			}
			match sources.as_slice() {
				[] => {}
				[value] => self.line(&format!("{} = {value};", targets[0])),
				_ => self.line(&format!(
					"[{}] = [{}];",
					targets.join(", "),
					sources.join(", ")
				)),
			}
			return;
		}
		let mutable = self.rebound[local.index()];
		let keyword = if mutable { "let" } else { "const" };
		if reference.present.is_some() || (mutable && self.root(local).1.has_none()) {
			let name = format!("$present${}", local.0);
			let initial = reference.present.as_deref().unwrap_or("true");
			self.line(&format!("{keyword} {name} = {initial};"));
			reference.present = Some(name);
		}
		for (position, (source, index)) in reference
			.place
			.indices()
			.zip(&mut reference.indices)
			.enumerate()
		{
			let stable = if position < inherited {
				!self.rebound[place.local.index()]
			} else {
				!keys.contains(&position) && matches!(source, fa_ir::Operand::Constant(_))
			};
			if !mutable && stable {
				continue;
			}
			let name = format!("$index${}${position}", local.0);
			self.line(&format!("{keyword} {name} = {index};"));
			*index = name;
		}
		self.references[local.index()] = Some(reference);
	}

	fn statement(&mut self, statement: &Statement) {
		match statement {
			Statement::Borrow {
				local,
				place,
				rebind,
				guard,
			} => self.borrow(*local, place, *rebind, guard.as_ref()),
			Statement::Resolve {
				local,
				owner,
				selection,
				rebind,
			} => {
				let path = self.expression(selection, CONDITIONAL);
				self.resolve(*local, owner, path, *rebind);
			}
			Statement::ClearReference(local) => {
				let name = self.references[local.index()]
					.as_ref()
					.and_then(|r| r.present.as_deref())
					.expect("optional reference");
				self.line(&format!("{name} = false;"));
			}
			Statement::Live {
				local,
				declare,
				value,
			} => {
				let keyword = if *declare { "let " } else { "" };
				self.line(&format!("{keyword}$live${} = {value};", local.0));
			}
			Statement::Defer { .. } | Statement::DeferDrain => {
				unreachable!("handled by the enclosing block")
			}
			Statement::DeferChild { place, destructor } => {
				let value = self.place(place);
				self.line(&format!(
					"if ({value} !== undefined) $pending.push({}, {value});",
					self.names.function(*destructor)
				));
			}
			Statement::Finalize { place, destructor } => {
				let value = self.place(place);
				self.line(&format!(
					"if ({value} !== undefined) {}({value});",
					self.names.function(*destructor)
				));
			}
			Statement::Drop {
				local,
				destructor,
				conditional,
			} => {
				if *conditional {
					self.line(&format!("if ($live${}) {{", local.0));
					self.depth += 1;
				}
				if let Some(id) = destructor {
					self.line(&format!(
						"{}({});",
						self.names.function(*id),
						self.local(*local)
					));
				}
				self.line(&format!("{} = undefined;", self.local(*local)));
				if *conditional {
					self.depth -= 1;
					self.line("}");
				}
			}
			Statement::Declare { local, value: None } => {
				let text = format!("let {};", self.local(*local));
				self.line(&text);
			}
			Statement::Declare {
				local,
				value: Some(value),
			} => {
				if self.imports.contains_key(local) {
					return;
				}
				let keyword = if self.assigned[local.index()] {
					"let"
				} else {
					"const"
				};
				let value = self.expression(value, CONDITIONAL);
				let text = format!("{keyword} {} = {value};", self.local(*local));
				self.line(&text);
			}
			Statement::Assign { place, value } if self.empties(place, value) => {
				let items = self.place(place);
				self.line(&format!("{items}.length = 0;"));
				if self.place_type(place).is_pool() {
					self.line(&format!("{items}.free = {items}.departures = undefined;"));
				}
			}
			Statement::Assign { place, value } => {
				let text = self.expression(value, CONDITIONAL);
				let destination = self.destination(place);
				if replaces_owner(value, place) {
					let result = self.parameter("result");
					self.line("{");
					self.depth += 1;
					self.line(&format!("const {result} = {text};"));
					self.line(&format!("{destination} = {result};"));
					self.depth -= 1;
					self.line("}");
				} else {
					self.line(&format!("{destination} = {text};"));
				}
			}
			Statement::Expression(value) => {
				let text = self.expression_outside_block(value);
				self.line(&format!("{text};"));
			}
			Statement::If {
				condition,
				then_block,
				else_block,
			} => self.if_statement(condition, then_block, else_block, ""),
			Statement::While {
				label,
				condition,
				body,
			} => {
				let prefix = if needs_label(body, *label, false) {
					format!("{}: ", label_name(*label))
				} else {
					String::new()
				};
				let text = format!(
					"{prefix}while ({}) {{",
					self.expression(condition, CONDITIONAL)
				);
				self.line(&text);
				self.loops.push(*label);
				self.block(body);
				self.loops.pop();
				self.line("}");
			}
			Statement::Break(label) => self.jump("break", *label),
			Statement::Continue(label) => self.jump("continue", *label),
			Statement::Return(None) => self.line("return;"),
			Statement::Return(Some(value)) => {
				let text = format!("return {};", self.expression(value, CONDITIONAL));
				self.line(&text);
			}
			Statement::Throw(value) => {
				self.fails = true;
				let value = self.expression(value, CONDITIONAL);
				self.line(&format!("throw new {FAILURE}({value});"));
			}
			Statement::Try { body, handler } => {
				self.fails = true;
				self.line("try {");
				self.block(body);
				self.line(&format!("}} catch ({CAUGHT}) {{"));
				self.depth += 1;
				self.line(&format!("if (!({CAUGHT} instanceof {FAILURE})) {{"));
				self.line(&format!("\tthrow {CAUGHT};"));
				self.line("}");
				self.statements(handler);
				self.depth -= 1;
				self.line("}");
			}
		}
	}

	/// Writes an `if`, after `prefix` on its first line. An `else` block that holds one `if` and
	/// nothing else declares nothing, so `else if` keeps its meaning.
	fn if_statement(
		&mut self,
		condition: &Expression,
		then_block: &[Statement],
		else_block: &[Statement],
		prefix: &str,
	) {
		let text = format!(
			"{prefix}if ({}) {{",
			self.expression(condition, CONDITIONAL)
		);
		self.line(&text);
		self.block(then_block);
		match else_block {
			[] => self.line("}"),
			[
				Statement::If {
					condition,
					then_block,
					else_block,
				},
			] => self.if_statement(condition, then_block, else_block, "} else "),
			_ => {
				self.line("} else {");
				self.block(else_block);
				self.line("}");
			}
		}
	}

	/// A jump names its loop only when an inner loop stands between them.
	fn jump(&mut self, keyword: &str, label: Label) {
		if self.loops.last() == Some(&label) {
			self.line(&format!("{keyword};"));
		} else {
			self.line(&format!("{keyword} {};", label_name(label)));
		}
	}

	/// The text of an expression, in parentheses when its precedence is below `minimum`.
	fn expression(&mut self, expression: &Expression, minimum: u8) -> String {
		let (text, precedence) = match expression {
			Expression::Caught => (format!("{CAUGHT}.value"), PRIMARY),
			Expression::Take(value, places) => {
				let value = self.expression(value, CONDITIONAL);
				let wipe = places
					.iter()
					.map(|place| format!("{} = {};", self.place(place), self.moved(place)))
					.collect::<Vec<_>>()
					.join(" ");
				(
					format!("(($v) => {{ {wipe} return $v; }})({value})"),
					PRIMARY,
				)
			}
			Expression::Place(place) => (self.place(place), PRIMARY),
			Expression::Optional { base, place, start } => {
				let base = self.expression(base, PRIMARY);
				let path = self.path(place, *start, "");
				(format!("{base}?.{}", path.trim_start_matches('.')), PRIMARY)
			}
			Expression::StringSlice(operands) => {
				let [text, start, end] = operands.as_ref();
				let text = self.expression(text, PRIMARY);
				let start = self.expression(start, CONDITIONAL);
				let end = self.expression(end, CONDITIONAL);
				(format!("{text}.slice({start}, {end})"), PRIMARY)
			}
			Expression::Slice {
				place,
				bounds,
				target,
			} => {
				let start = self.expression(&bounds[0], CONDITIONAL);
				let end = self.expression(&bounds[1], CONDITIONAL);
				let source = format!("{}.slice({start}, {end})", self.place(place));
				let text = match target.as_ref().and_then(Type::array) {
					Some((_, item)) => self.copy_array(place, Some(source), item),
					None => source,
				};
				(text, PRIMARY)
			}
			Expression::Length(value) => (
				format!("{}.length", self.expression(value, PRIMARY)),
				PRIMARY,
			),
			Expression::ReadString {
				read,
				text,
				argument,
			} => {
				let text = self.expression(text, PRIMARY);
				let argument = self.expression(argument, CONDITIONAL);
				let access = match read {
					Read::Unit => format!("{text}[{argument}]"),
					Read::CodeUnit => format!("{text}.charCodeAt({argument})"),
					Read::CodePoint => format!("{text}.codePointAt({argument})"),
					Read::Includes => format!("{text}.includes({argument})"),
					Read::StartsWith => format!("{text}.startsWith({argument})"),
					Read::EndsWith => format!("{text}.endsWith({argument})"),
					Read::IndexOf => format!("{text}.indexOf({argument})"),
					Read::LastIndexOf => format!("{text}.lastIndexOf({argument})"),
				};
				(access, PRIMARY)
			}
			Expression::Iterate {
				place,
				method,
				body,
			} => (
				self.iterate(place, self.place(place), method, body),
				PRIMARY,
			),
			Expression::TableKind(place) => (format!("{}?.$map", self.place(place)), PRIMARY),
			Expression::Tag { place, optional } => {
				let access = if *optional { "?.$t" } else { ".$t" };
				(format!("{}{access}", self.place(place)), PRIMARY)
			}
			Expression::TagIdentifier(name) => (self.names.tag(name).to_string(), PRIMARY),
			Expression::Layout(key) => {
				let position = self.program.layouts.position(*key).expect("known layout");
				(position.to_string(), PRIMARY)
			}
			Expression::Select(source) => self.selection(source),
			Expression::SlotOf(pool, place) => (self.slot_of(pool, place), PRIMARY),
			Expression::Forward(place) => (self.place(place), PRIMARY),
			Expression::Lent(value) => return self.expression(value, minimum),
			Expression::View { place, target } => self.writable_view(place, target),
			Expression::Gather {
				parts,
				item,
				mutable,
			} => {
				let items = parts
					.iter()
					.map(|part| match part.spread {
						// A filter goes over the holes of a pool.
						true if self.place_type(&part.place).is_pool() => {
							let items = self.view_items(&part.place, item);
							format!("...{items}.filter(() => true)")
						}
						true => format!("...{}", self.view_items(&part.place, item)),
						false => self.writable_view(&part.place, item).0,
					})
					.collect::<Vec<_>>()
					.join(", ");
				if *mutable {
					(format!("{{ value: [{items}] }}"), PRIMARY)
				} else {
					(format!("[{items}]"), PRIMARY)
				}
			}
			Expression::Loan {
				place,
				target,
				duration,
			} => (self.loan(place, target, *duration), PRIMARY),
			Expression::Boxed(value) => {
				let value = self.expression(value, CONDITIONAL);
				(format!("{{ value: {value} }}"), PRIMARY)
			}
			Expression::Copy {
				place,
				target,
				exact,
			} => {
				let outer = self.exact_copies;
				self.exact_copies |= exact;
				let copy = self.copy(place, target);
				self.exact_copies = outer;
				copy
			}
			Expression::ProjectCall {
				source,
				target,
				value,
			} => {
				let argument = self.expression(value, CONDITIONAL);
				let parameter = self.parameter("result");
				let source = match source {
					Source::Module(id) => &self.program.modules[id.index()],
					Source::Call(callee) => {
						callee.result(self.program, self.program.function(self.function))
					}
					Source::Task(place) => {
						&crate::translate::task_type(self.place_type(place)).result
					}
				};
				self.callbacks.push(vec![(parameter.clone(), source)]);
				let (converted, _) = self.copy(&ITEM.into(), target);
				self.callbacks.pop();
				(
					format!("({parameter} => ({converted}))({argument})"),
					PRIMARY,
				)
			}
			Expression::Object(shape, fields)
				if matches!(
					shape.kind(),
					Some(fa_ir::Kind::Tuple | fa_ir::Kind::Set | fa_ir::Kind::Map)
				) =>
			{
				let items: Vec<_> = fields
					.iter()
					.map(|value| self.expression(value, CONDITIONAL))
					.collect();
				let array = format!("[{}]", items.join(", "));
				if shape.key().is_some() {
					self.helpers.entry(Helper::Table).or_default();
					let map = matches!(shape, Type::Map(_));
					let same = self.same_items(shape);
					let same = same.map(|same| format!(", {same}")).unwrap_or_default();
					return format!("$table({array}, {map}{same})");
				}
				(array, PRIMARY)
			}
			Expression::Object(Type::Cell(cell), values) => {
				let mut inputs = vec![self.expression(&values[0], CONDITIONAL)];
				let shown = cell.shown().map(|(_, field)| quoted(&field.name));
				let shown = Vec::from_iter(shown.filter(|_| self.shows_workers));
				inputs.extend((!shown.is_empty()).then(|| format!("[{}]", shown.join(", "))));
				let worker = self.task_helper(tasks::Helper::Worker);
				(format!("new {worker}({})", inputs.join(", ")), PRIMARY)
			}
			Expression::Object(shape, values) => {
				let fields = self.properties(shape, values);
				(format!("{{{}}}", fields.join(", ")), PRIMARY)
			}
			Expression::MemberName(members, value) => {
				let index = self.expression(value, CONDITIONAL);
				let names = if fa_ir::values_are_positions(members) {
					let names: Vec<_> = members.iter().map(|member| quoted(&member.name)).collect();
					format!("[{}]", names.join(", "))
				} else {
					let fields: Vec<_> = members
						.iter()
						.map(|member| property(&member.value.to_string(), quoted(&member.name)))
						.collect();
					format!("{{{}}}", fields.join(", "))
				};
				(format!("{names}[{index}]"), PRIMARY)
			}
			Expression::BigInt(value) => (
				format!("{value}n"),
				if value.starts_with('-') {
					UNARY
				} else {
					PRIMARY
				},
			),
			Expression::Integer(value) if *value < 0 => (value.to_string(), UNARY),
			Expression::Integer(value) => (value.to_string(), PRIMARY),
			Expression::Float64(value) if value.value().is_sign_negative() => {
				(value.to_string(), UNARY)
			}
			Expression::Float64(value) => (value.to_string(), PRIMARY),
			Expression::Boolean(value) => (value.to_string(), PRIMARY),
			Expression::String(text) => (quoted(text), PRIMARY),
			Expression::Undefined => ("undefined".into(), PRIMARY),
			// A nested minus must print as -(-x), never --x.
			Expression::TypeOf(operand) => {
				(format!("typeof {}", self.expression(operand, UNARY)), UNARY)
			}
			Expression::Negate(operand) => {
				(format!("-{}", self.expression(operand, PRIMARY)), UNARY)
			}
			Expression::BitNot(operand) => (format!("~{}", self.expression(operand, UNARY)), UNARY),
			Expression::Not(operand) => (format!("!{}", self.expression(operand, UNARY)), UNARY),
			Expression::Binary {
				operator,
				left,
				right,
			} => {
				let (symbol, precedence) = binary_operator(*operator);
				let (left_minimum, right_minimum) = match operator {
					// `a ?? b ?? c` groups from the left, and `&&` or `||` stands in parentheses.
					Operator::Coalesce => match **left {
						Expression::Binary {
							operator: Operator::Coalesce,
							..
						} => (COALESCE, EQUALITY),
						_ => (EQUALITY, EQUALITY),
					},
					Operator::And | Operator::Or => (precedence, precedence),
					_ => (precedence, precedence + 1),
				};
				let left = self.expression(left, left_minimum);
				let right = self.expression(right, right_minimum);
				(format!("{left} {symbol} {right}"), precedence)
			}
			Expression::Conditional {
				condition,
				then_value,
				else_value,
			} => {
				let condition = self.expression(condition, OR);
				// `c ? (d ? e : f) : g` reads better than `c ? d ? e : f : g`.
				let then_value = self.expression(then_value, OR);
				let else_value = self.expression(else_value, CONDITIONAL);
				(
					format!("{condition} ? {then_value} : {else_value}"),
					CONDITIONAL,
				)
			}
			Expression::Call { callee, arguments } => (self.call(*callee, arguments), PRIMARY),
			// `yield*` stands wherever a conditional does.
			Expression::Wait(call) => {
				let call = self.expression(call, CONDITIONAL);
				(format!("yield* {call}"), CONDITIONAL)
			}
			Expression::Template(parts) => (self.template(parts), PRIMARY),
		};
		if precedence < minimum {
			format!("({text})")
		} else {
			text
		}
	}

	fn transform(&mut self, operation: fa_ir::StringOperation, arguments: &[Expression]) -> String {
		use fa_ir::StringOperation::*;
		let receiver = self.expression(&arguments[0], PRIMARY);
		let name = match operation {
			Utf8Length => {
				self.helpers.entry(Helper::Utf8Length).or_default();
				return format!("$utf8Length({receiver})");
			}
			Characters => {
				return format!(
					"Array.from(new Intl.Segmenter(\"und\").segment({receiver}), part => part.segment)"
				);
			}
			CodePoints => return format!("Array.from({receiver}, unit => unit.codePointAt(0))"),
			UpperCase => "toUpperCase",
			LowerCase => "toLowerCase",
			Trim => "trim",
			TrimStart => "trimStart",
			TrimEnd => "trimEnd",
			WellFormed => "isWellFormed",
			Split => "split",
			Join => "join",
			Replace => "replace",
			ReplaceAll => "replaceAll",
			Repeat => "repeat",
			PadStart => "padStart",
			PadEnd => "padEnd",
		};
		let mut parameters = Vec::new();
		for (index, argument) in arguments.iter().enumerate().skip(1) {
			let parameter = if index == 2 && matches!(operation, Replace | ReplaceAll) {
				// Pass a function for a dynamic replacement. Its argument is
				// evaluated once even if the search has no matches.
				match argument {
					Expression::String(text) => quoted(&text.replace('$', "$$")),
					value => {
						self.helpers.entry(Helper::Replacement).or_default();
						format!("$replacement({})", self.expression(value, CONDITIONAL))
					}
				}
			} else {
				self.expression(argument, CONDITIONAL)
			};
			parameters.push(parameter);
		}
		format!("{receiver}.{name}({})", parameters.join(", "))
	}

	fn call(&mut self, callee: Callee, arguments: &[Expression]) -> String {
		let binding;
		let callee = match callee {
			Callee::Function(function) => self.names.function(function),
			Callee::Indirect(local) => {
				binding = self.binding(local);
				&binding
			}
			// A test module receives the entry selector from the runner.
			Callee::Arguments if !self.program.tests.is_empty() => return "[]".to_owned(),
			Callee::Arguments => return "process.argv.slice(2)".to_owned(),
			Callee::Module(id) if self.mutable_modules.contains(&id) => {
				return format!("$modules[{}].read()", id.index());
			}
			Callee::Module(id) => return format!("$modules[{}]()", id.index()),
			Callee::Expose(id, local) => {
				let ty = &self.program.modules[id.index()];
				let (snapshot, _) = self.copy(&local.into(), ty);
				if self.mutable_modules.contains(&id) {
					let name = self.local(local);
					return format!(
						"$modules[{}] = {{ get value() {{ return {name}; }}, set value($v) {{ {name} = $v; }}, read: () => ({snapshot}) }}",
						id.index()
					);
				}
				return format!("$modules[{}] = () => ({snapshot})", id.index());
			}
			Callee::Capture(function) => return self.capture(function, arguments, false),
			Callee::Bind(function) => {
				let name = self.names.function(function);
				if arguments.is_empty() {
					return name.to_owned();
				}
				let mut captures = vec!["undefined".to_owned()];
				for argument in arguments {
					captures.push(self.expression(argument, CONDITIONAL));
				}
				return format!(
					"{}.bind({})",
					self.names.function(function),
					captures.join(", ")
				);
			}
			Callee::Transform(operation) => return self.transform(operation, arguments),
			Callee::Start {
				function,
				destructor,
				helper,
			} => return self.start(function, destructor, helper, arguments),
			Callee::Task(helper) => self.task_helper(helper),
			Callee::Observers(helper) => return self.observers_call(helper, arguments),
			Callee::Outcome => {
				let task = self.parameter("task");
				return format!("{}({task})", self.task_helper(tasks::Helper::Result));
			}
			Callee::Builtin(Builtin::ConsoleLog) => "console.log",
			Callee::Builtin(Builtin::ConsoleError) => "console.error",
			Callee::Builtin(Builtin::ArraySwap) => {
				self.helpers.entry(Helper::ArraySwap).or_default();
				helpers::name(Helper::ArraySwap)
			}
			Callee::Builtin(Builtin::PoolAdd) => {
				self.helpers.entry(Helper::PoolAdd).or_default();
				helpers::name(Helper::PoolAdd)
			}
			Callee::Builtin(Builtin::ArrayDelete | Builtin::ArrayTake)
				if let Expression::Place(place) = &arguments[0]
					&& self.place_type(place).is_pool() =>
			{
				self.helpers.entry(Helper::PoolTake).or_default();
				helpers::name(Helper::PoolTake)
			}
			Callee::Builtin(Builtin::TablePut) => {
				self.helpers.entry(Helper::TablePut).or_default();
				helpers::name(Helper::TablePut)
			}
			Callee::Builtin(Builtin::ArrayAppend) => return self.append(arguments),
			Callee::Builtin(method) => {
				let receiver = self.expression(&arguments[0], PRIMARY);
				let mut argument = |index| self.expression(&arguments[index], CONDITIONAL);
				return match method {
					Builtin::ArrayPush => format!("{receiver}.push({})", argument(1)),
					Builtin::ArrayInsert => {
						format!("{receiver}.splice({}, 0, {})", argument(1), argument(2))
					}
					Builtin::ArrayDelete => format!("{receiver}.splice({}, 1)", argument(1)),
					Builtin::ArrayTake | Builtin::TableTake => {
						format!("{receiver}.splice({}, 1)[0]", argument(1))
					}
					Builtin::ArrayPop => format!("{receiver}.pop()"),
					Builtin::ArrayReverse => format!("{receiver}.reverse()"),
					// Relational comparisons cover exact integers and UTF-16
					// strings. Equivalent values keep their order and NaNs go last.
					Builtin::ArraySort => format!(
						"{receiver}.sort((a, b) => a < b ? -1 : a > b ? 1 : Number.isNaN(a) - Number.isNaN(b))"
					),
					_ => unreachable!("array method"),
				};
			}
			Callee::Helper {
				helper: Helper::TreeText,
				..
			} if self.fragments => "$child",
			Callee::String if self.fragments => return self.expression(&arguments[0], CONDITIONAL),
			Callee::Helper {
				helper: Helper::TreeEqual,
				..
			} => return self.equal(arguments),
			Callee::Helper {
				helper,
				explicit_bounds,
			} => {
				*self.helpers.entry(helper).or_default() |= explicit_bounds;
				helpers::name(helper)
			}
			Callee::Stop => {
				self.calls_stop = true;
				"$stop"
			}
			// A page has no status, and the entry ends here.
			Callee::Exit if self.host == Host::Page => "void ",
			Callee::Exit => "process.exit",
			Callee::String => "String",
			Callee::Number => "Number",
			Callee::BigInt => "BigInt",
			Callee::AsIntN => "BigInt.asIntN",
			Callee::AsUintN => "BigInt.asUintN",
			Callee::IsArray => "Array.isArray",
			Callee::IsBytes => "ArrayBuffer.isView",
			Callee::ToBytes => "Uint8Array.from",
			Callee::BytesToArray => "Array.from",
			Callee::FloatFunction(function) => match function {
				FloatFunction::Floor => "Math.floor",
				FloatFunction::Ceiling => "Math.ceil",
				FloatFunction::Truncate => "Math.trunc",
				FloatFunction::Round => {
					self.helpers.entry(Helper::Round).or_default();
					helpers::name(Helper::Round)
				}
				FloatFunction::SquareRoot => "Math.sqrt",
				FloatFunction::Absolute => "Math.abs",
				FloatFunction::IsNan => "Number.isNaN",
				FloatFunction::IsFinite => "Number.isFinite",
			},
			Callee::Minimum => "Math.min",
			Callee::Maximum => "Math.max",
			Callee::Power => "Math.pow",
			Callee::RoundToFloat32 => "Math.fround",
			Callee::FromCodePoint => "String.fromCodePoint",
		};
		let positions = arguments
			.iter()
			.enumerate()
			.filter(|(_, arg)| matches!(arg, Expression::Forward(_)))
			.map(|(i, _)| i.to_string())
			.collect::<Vec<_>>();
		let arguments: Vec<String> = arguments
			.iter()
			.map(|argument| self.expression(argument, CONDITIONAL))
			.collect();
		if !positions.is_empty() {
			self.helpers.entry(Helper::Forward).or_default();
			return format!(
				"$forward({callee}, [{}], {})",
				positions.join(", "),
				arguments.join(", ")
			);
		}
		format!("{callee}({})", arguments.join(", "))
	}

	fn observers_call(&mut self, helper: observers::Helper, arguments: &[Expression]) -> String {
		use observers::Helper;
		let name = self.observers_helper(helper);
		self.observes_parts |=
			matches!(helper, Helper::Part | Helper::Read | Helper::Change) && arguments.len() > 1;
		let mut texts = Vec::new();
		for argument in arguments {
			texts.push(match argument {
				Expression::Call {
					callee: Callee::Capture(function),
					arguments,
				} => self.capture(*function, arguments, true),
				Expression::Call {
					callee: Callee::Bind(function),
					arguments,
				} if !arguments.is_empty() && self.are_settled(arguments) => {
					self.capture(*function, arguments, true)
				}
				_ => self.expression(argument, CONDITIONAL),
			});
		}
		let new = match helper {
			Helper::Observer => "new ",
			_ => "",
		};
		format!("{new}{name}({})", texts.join(", "))
	}

	/// The task that calls the function with these arguments from its first turn.
	fn start(
		&mut self,
		function: FunctionId,
		destructor: Option<FunctionId>,
		helper: tasks::Helper,
		arguments: &[Expression],
	) -> String {
		let values: Vec<_> = arguments
			.iter()
			.map(|argument| self.expression(argument, CONDITIONAL))
			.collect();
		let name = self.names.function(function);
		let mut inputs = vec![name.to_owned(), format!("[{}]", values.join(", "))];
		if helper == tasks::Helper::Detach {
			// Only the run of an observer cancels a task without a handle.
			let abandon = self.abandon(function).filter(|_| self.uses_observers);
			inputs.extend(abandon);
			let detach = self.task_helper(helper);
			return format!("{detach}({})", inputs.join(", "));
		}
		let abandon = self.abandon(function);
		if destructor.is_some() || abandon.is_some() {
			let name = destructor.map(|destructor| self.names.function(destructor));
			inputs.push(name.unwrap_or("undefined").to_owned());
		}
		inputs.extend(abandon);
		let start = self.task_helper(helper);
		format!("{start}({})", inputs.join(", "))
	}

	/// A place that a callee uses. When it does so after the call, the place keeps the indices that
	/// it has now.
	fn loan(&mut self, place: &Place, target: &Type, duration: Duration) -> String {
		if duration == Duration::Call {
			return self.accessor(place, target, false);
		}
		let selection = self.selections.get(&place.local);
		let keys = selection.filter(|_| self.rebound[place.local.index()]);
		let keys = keys.map(|(_, name)| (name.clone(), name.clone()));
		self.saved_indices.replace(Some(Vec::from_iter(keys)));
		let loan = self.accessor(place, target, duration == Duration::ReadLater);
		let saved = self.saved_indices.take().unwrap_or_default();
		if saved.is_empty() {
			return loan;
		}
		let (names, values): (Vec<_>, Vec<_>) = saved.into_iter().unzip();
		format!(
			"(({}) => ({loan}))({})",
			names.join(", "),
			values.join(", ")
		)
	}

	fn accessor(&mut self, place: &Place, target: &Type, is_read_only: bool) -> String {
		let destination = self.destination(place);
		let (view, _) = self.writable_view(place, target);
		// What the function received to use this very place.
		let is_whole = view == destination && self.imports.values().any(|known| *known == view);
		if let Some(received) = view.strip_suffix(".value").filter(|_| is_whole) {
			return received.to_owned();
		}
		// A slice has a fixed extent: only its elements are written.
		if is_read_only || self.is_slice(place) {
			return format!("{{ get value() {{ return {view}; }} }}");
		}
		let write = match self.has_hidden_tag(place) {
			true => format!("Object.assign({destination}, $v)"),
			false => format!("{destination} = $v"),
		};
		format!("{{ get value() {{ return {view}; }}, set value($v) {{ {write}; }} }}")
	}

	/// A task cancelled before its first turn destroys the arguments that it owns, as the
	/// registrations that open the body of its function would.
	fn abandon(&self, function: FunctionId) -> Option<String> {
		let source = self.program.function(function);
		let mut drops = Vec::new();
		let mut count = 0;
		for statement in &source.body.statements {
			let fa_ir::Statement::Defer { local, destructor } = statement else {
				break;
			};
			if local.index() >= source.parameter_count {
				break;
			}
			count = count.max(local.index() + 1);
			let local = self.names.local(function, *local);
			drops.push(format!("{}({local});", self.names.function(*destructor)));
		}
		drops.reverse();
		let parameters: Vec<_> = (0..count)
			.map(|index| self.names.local(function, LocalId(index as u32)))
			.collect();
		let drops = drops.join(" ");
		(count > 0).then(|| format!("({}) => {{ {drops} }}", parameters.join(", ")))
	}

	/// A closure that reads what it borrows at each call, and the rest when it is made. The code
	/// of an observer has no parameters, and also reads later what cannot change until then.
	fn capture(
		&mut self,
		function: FunctionId,
		arguments: &[Expression],
		is_observed: bool,
	) -> String {
		let (mut names, mut values, mut captures) = (Vec::new(), Vec::new(), Vec::new());
		for argument in arguments {
			let value = self.expression(argument, CONDITIONAL);
			if matches!(argument, Expression::Lent(_)) || is_observed && self.is_settled(argument) {
				captures.push(value);
				continue;
			}
			let name = self.parameter(&format!("captured{}", names.len()));
			captures.push(name.clone());
			names.push(name);
			values.push(value);
		}
		let function = self.names.function(function);
		let mut parameters = String::new();
		if !is_observed {
			parameters = format!("...{}", self.parameter("args"));
			captures.push(parameters.clone());
		}
		let call = format!("({parameters}) => {function}({})", captures.join(", "));
		if names.is_empty() {
			return if is_observed {
				call
			} else {
				format!("({call})")
			};
		}
		format!("(({}) => {call})({})", names.join(", "), values.join(", "))
	}

	fn are_settled(&self, values: &[Expression]) -> bool {
		values.iter().all(|value| self.is_settled(value))
	}

	/// Whether the expression gives the same thing at any time.
	fn is_settled(&self, value: &Expression) -> bool {
		match value {
			Expression::Loan { .. } => true,
			Expression::Place(place) => {
				place.path.is_empty()
					&& !self.assigned[place.local.index()]
					&& !self.imports.contains_key(&place.local)
					&& self.references[place.local.index()].is_none()
			}
			Expression::Call {
				callee:
					Callee::Observers(
						observers::Helper::Part | observers::Helper::Among | observers::Helper::Key,
					),
				arguments,
			} => self.are_settled(arguments),
			_ => value.is_constant(),
		}
	}

	/// A template without a value is written as the string it is.
	fn template(&mut self, parts: &[TemplatePart]) -> String {
		match parts {
			[] => return quoted(""),
			[TemplatePart::Text(literal)] => return quoted(literal),
			_ => {}
		}
		if self.fragments {
			let parts: Vec<_> = parts
				.iter()
				.map(|part| match part {
					TemplatePart::Text(literal) => quoted(literal),
					TemplatePart::Value(value) => self.expression(value, 0),
				})
				.collect();
			return format!("[{}]", parts.join(", "));
		}
		let mut text = String::from("`");
		for part in parts {
			match part {
				TemplatePart::Text(literal) => escape(literal, '`', &mut text),
				TemplatePart::Value(value) => {
					let value = self.expression(value, 0);
					text.push_str(&format!("${{{value}}}"));
				}
			}
		}
		text.push('`');
		text
	}

	fn properties(&mut self, shape: &Type, values: &[Expression]) -> Vec<String> {
		let mut entries = Vec::new();
		if let Type::Tagged(member) = shape {
			entries.push(format!("$t: {}", self.names.tag(&member.tag)));
			if inline_data(shape) {
				match &values[0] {
					Expression::Object(data, fields) => {
						entries.extend(self.properties(data, fields))
					}
					value => entries.push(format!("...{}", self.expression(value, CONDITIONAL))),
				}
				return entries;
			}
		}
		let fields = shape.fields().expect("record literal");
		// `{name}` when the value is the local of that name, which only a computed key
		// `["__proto__"]` cannot be.
		entries.extend(
			fields
				.iter()
				.map(|field| &field.name)
				.zip(values)
				.map(|(name, value)| match value {
					Expression::Place(place)
						if place.path.is_empty()
							&& name != "__proto__"
							&& self.binding(place.local) == *name =>
					{
						name.clone()
					}
					_ => property(name, self.expression(value, CONDITIONAL)),
				}),
		);

		entries
	}

	/// A structural view exposes exactly the promised fields. A setter
	/// changes their original slots even when control leaves by throwing.
	fn writable_view(&mut self, place: &Place, target: &Type) -> (String, u8) {
		let from = self.place_type(place);
		if !(self.has_hidden_tag(place)
			|| crate::translate::converts_number(from, target)
			|| crate::translate::converts_fields(from, target))
		{
			return (self.place(place), PRIMARY);
		}
		if from.recursive_member() && target.recursive_member() {
			let pair = pair_number(&mut self.tree_views, from, target.clone());
			return (format!("$treeView({pair}, {})", self.place(place)), PRIMARY);
		}
		self.members(place, target, Self::view_record)
	}

	fn view_record(
		&mut self,
		place: &Place,
		given: fa_ir::Record,
		expected: fa_ir::Record,
	) -> String {
		if !(self.has_hidden_tag(place)
			|| crate::translate::converts_fields(given.value_type, expected.value_type))
		{
			return self.place(place);
		}
		let Type::Array(target, _) = expected.value_type else {
			return self.view_fields(place, given, expected);
		};
		let mut array = place.clone();
		array.path.push(fa_ir::PathStep::AsArray);
		self.view_items(&array, target)
	}

	fn view_items(&mut self, place: &Place, target: &Type) -> String {
		let (_, source) = self.place_type(place).sequence().expect("viewed items");
		let items = self.place(place);
		let item = self.parameter("item");
		self.callbacks.push(vec![(item.clone(), source)]);
		let (view, _) = self.writable_view(&ITEM.into(), target);
		self.callbacks.pop();
		if view == item {
			return items;
		}
		let view = format!("{items}.map({item} => ({view}))");
		match self.place_type(place).is_pool() {
			true => self.copy_free_slots(place, view),
			false => view,
		}
	}

	fn view_fields(
		&mut self,
		place: &Place,
		given: fa_ir::Record,
		expected: fa_ir::Record,
	) -> String {
		let tag = given.value_type.kind();
		let (place, given, expected) = data_records(place, given, expected);
		let mut entries = Vec::new();
		if let Some(Kind::Tagged(name)) = tag {
			entries.push(format!("$t: {}", self.names.tag(name)));
		}
		let tuple = is_tuple(field_names(expected.fields));
		for (index, field) in expected.fields.iter().enumerate() {
			let position = field
				.position_in(given.fields, index)
				.expect("accepted field");
			let mut part = place.clone();
			part.push_field(given.offset + position);
			let access = self.place(&part);
			let (view, _) = self.writable_view(&part, &field.value_type);
			let key = quoted(&field.name);
			entries.push(if tuple {
				format!("{key}: {{ get: () => ({view}), set: $v => {{ {access} = $v; }} }}")
			} else {
				format!("get [{key}]() {{ return {view}; }}, set [{key}]($v) {{ {access} = $v; }}")
			});
		}
		let entries = entries.join(", ");
		if tuple {
			format!("Object.defineProperties([], {{ {entries} }})")
		} else {
			format!("{{ {entries} }}")
		}
	}

	fn copy(&mut self, place: &Place, target: &Type) -> (String, u8) {
		let source = self.place_type(place);
		let helper = Helper::TreeCopy;
		let call = if source.recursive_member() && target.recursive_member() {
			let pair = pair_number(&mut self.tree_copies, source, (target.clone(), true));
			format!(
				"{}({pair}, {})",
				self.tree_helper(helper),
				self.place(place)
			)
		} else if is_large(source, target, !self.exact_copies) && !self.has_hidden_tag(place) {
			let target = (target.clone(), self.exact_copies);
			let pair = pair_number(&mut self.copies, source, target);
			let child = self.given_child(helper, source);
			format!("$copy{pair}({}{child})", self.place(place))
		} else {
			return self.members(place, target, Self::copy_record);
		};
		(call, PRIMARY)
	}

	/// Give a value to a receiver of another type, with `record` for each record that it can hold.
	fn members(
		&mut self,
		place: &Place,
		target: &Type,
		record: fn(&mut Self, &Place, fa_ir::Record, fa_ir::Record) -> String,
	) -> (String, u8) {
		let source_type = self.place_type(place);
		let source = self.place(place);
		// Each text with the kinds that receive it. The first one needs no test.
		let mut texts: Vec<(String, Vec<Kind>)> = Vec::new();
		for (given, expected) in crate::tree::copied_records(source_type, target) {
			let converted = record(self, place, given, expected);
			match texts.iter_mut().find(|(text, _)| *text == converted) {
				Some((_, kinds)) => kinds.push(given.kind()),
				None => texts.push((converted, vec![given.kind()])),
			}
		}
		texts.sort_by_key(|(_, kinds)| std::cmp::Reverse(kinds.len()));
		let scalars = source_type.shared(target).map(|(member, _)| member);
		let scalars = Vec::from_iter(scalars.filter(|member| member.fields().is_none()));
		let mut only_none = false;
		if !scalars.is_empty() {
			let value = Expression::Place(place.clone());
			let rounds = self.rounds_integers;
			let scalar = crate::translate::assigned(value, source_type, target, rounds);
			let scalar = self.expression(&scalar, PRIMARY);
			let count = texts.len();
			texts.retain(|(text, _)| *text != scalar);
			only_none = scalars == [&Type::None] && texts.len() == count;
			texts.insert(0, (scalar, Vec::new()));
		}
		let mut texts = texts.into_iter();
		let Some((mut result, _)) = texts.next() else {
			return (source, PRIMARY);
		};
		let mut precedence = PRIMARY;
		for (text, kinds) in texts {
			(result, precedence) = if only_none && precedence == PRIMARY {
				(format!("{source} && {text}"), AND)
			} else {
				let tests = kinds.into_iter().map(|kind| {
					let test = crate::translate::test_kind(place, source_type, kind);
					self.expression(&test, OR)
				});
				let condition = Vec::from_iter(tests).join(" || ");
				(format!("{condition} ? {text} : {result}"), CONDITIONAL)
			};
		}
		(result, precedence)
	}

	fn copy_array(&mut self, place: &Place, slice: Option<String>, target: &Type) -> String {
		let (_, item) = self.place_type(place).sequence().unwrap();
		if crate::tree::copied_records(item, target).next().is_none()
			&& !crate::translate::converts_number(item, target)
		{
			let source = self.place(place);
			return slice.unwrap_or_else(|| match self.place_type(place).is_pool() {
				// It keeps the holes.
				true => format!("{source}.slice()"),
				false => format!("[...{source}]"),
			});
		}
		let body = Expression::Copy {
			place: ITEM.into(),
			target: target.clone(),
			exact: self.exact_copies,
		};
		self.iterate(
			place,
			slice.unwrap_or_else(|| self.place(place)),
			&Iteration::Map,
			&body,
		)
	}

	/// Spread equal fields unless a tuple needs nested copies.
	fn copy_record(
		&mut self,
		place: &Place,
		given: fa_ir::Record,
		expected: fa_ir::Record,
	) -> String {
		if *expected.value_type == Type::Bytes {
			return format!("{}.slice()", self.place(place));
		}
		if let Some(target) = expected.value_type.sequence_item() {
			let mut selected = place.clone();
			selected
				.path
				.push(fa_ir::PathStep::for_sequence(given.value_type).unwrap());
			let mut copy = self.copy_array(&selected, None, target);
			if given.value_type.is_pool() {
				copy = self.copy_free_slots(&selected, copy);
			}
			if expected.value_type.key().is_some() {
				let map = matches!(expected.value_type, Type::Map(_));
				let same = self.same_items(expected.value_type);
				let same = same
					.map(|same| format!(", $same: {same}"))
					.unwrap_or_default();
				return format!("Object.assign({copy}, {{ $map: {map}{same} }})");
			}
			return copy;
		}
		let tag = given.value_type.kind();
		let [from_inline, to_inline] =
			[given, expected].map(|record| inline_data(record.value_type));
		let hidden_tag = self.has_hidden_tag(place);
		let (place, given, expected) = data_records(place, given, expected);
		let source = self.place(&place);
		let fields = expected.fields;
		let source_fields = given.fields;
		let tuple = is_tuple(field_names(fields));
		let is_record = |field: &fa_ir::Field| field.value_type.records().next().is_some();
		let spread = fields == source_fields
			&& !self.exact_copies
			&& !hidden_tag
			&& !(tuple && fields.iter().any(is_record));
		let mut entries = Vec::new();
		// Data taken out of `value` has no tag to spread.
		if let Some(Kind::Tagged(name)) = tag
			&& !(spread && (from_inline || !to_inline))
		{
			entries.push(format!("$t: {}", self.names.tag(name)));
		}
		if spread {
			entries.push(format!("...{source}"));
		}
		for (index, field) in fields.iter().enumerate() {
			if spread && !is_record(field) {
				continue;
			}
			let position = field
				.position_in(source_fields, index)
				.expect("validated field");
			let mut path = place.clone();
			path.push_field(given.offset + position);
			let value = self.copy(&path, &field.value_type).0;
			entries.push(if tuple {
				value
			} else {
				property(&field.name, value)
			});
		}
		let entries = entries.join(", ");
		if tuple {
			format!("[{entries}]")
		} else {
			format!("{{{entries}}}")
		}
	}
}

fn reads_worker(statement: &fa_ir::Statement) -> bool {
	let is_read = |callee| callee == fa_ir::Callee::Builtin(Builtin::WorkerRead);
	match statement {
		fa_ir::Statement::Declare {
			value: Some(fa_ir::Value::Call(call)),
			..
		}
		| fa_ir::Statement::Assign {
			value: fa_ir::Value::Call(call),
			..
		} => is_read(call.callee),
		_ => false,
	}
}

/// The records whose fields a receiver holds. The object of a member holds those of its data.
fn data_records<'a>(
	place: &Place,
	given: fa_ir::Record<'a>,
	expected: fa_ir::Record<'a>,
) -> (Place, fa_ir::Record<'a>, fa_ir::Record<'a>) {
	let mut place = place.clone();
	if !inline_data(expected.value_type) {
		return (place, given, expected);
	}
	place.push_field(given.offset);
	let [source, target] = [given, expected].map(|record| &record.fields[0].value_type);
	let mut records = crate::tree::copied_records(source, target);
	let (given, expected) = records.next().expect("accepted data");
	(place, given, expected)
}

/// The tables that can't compare their items without their type. The integers `5` and `5n` are equal
/// in `Integer | Int64` and differ in `Integer | BigInt`, and a pool looks like an array.
fn typed_tables(program: &Program) -> Vec<&Type> {
	let mut tables = Vec::new();
	crate::names::visit_program_records(program, &mut |record| {
		let table = record.value_type;
		if table.key().is_some()
			&& !tables.contains(&table)
			&& compares_by_type(table, &mut Vec::new())
		{
			tables.push(table);
		}
	});
	tables
}

fn compares_by_type<'a>(value_type: &'a Type, recursive: &mut Vec<&'a Type>) -> bool {
	if value_type.both_integer_kinds() || value_type.is_pool() {
		return true;
	}
	value_type.alternatives().iter().any(|member| {
		if matches!(member, Type::Recursive(_)) {
			if recursive.contains(&member) {
				return false;
			}
			recursive.push(member);
		}
		member
			.records()
			.flat_map(|record| record.slots(1))
			.any(|(_, part)| compares_by_type(part, recursive))
	})
}

const COMPARISONS: usize = 3;

/// Two keys, two values, and two values inside a key. A set has no value to compare.
fn table_comparisons(table: &Type) -> [(&Type, (&Type, bool)); COMPARISONS] {
	let key = table.key().expect("table");
	let value = match table {
		Type::Map(entry) => &entry.fields().expect("map entry")[1].value_type,
		_ => key,
	};
	[
		(key, (key, true)),
		(value, (value, false)),
		(value, (value, true)),
	]
}

/// The function of a node, when a pair of recursive types has a case.
fn node_function(signature: &str, cases: &[String]) -> String {
	if cases.is_empty() {
		return String::new();
	}
	let mut text = format!("function {signature} {{\n\tswitch ($pair) {{\n");
	for (index, value) in cases.iter().enumerate() {
		text.push_str(&format!("\t\tcase {index}: return {value};\n"));
	}
	text.push_str("\t}\n}\n");
	text
}

/// The position of a pair of types, which the generated functions share.
fn pair_number<'program, Target: PartialEq>(
	pairs: &mut Pairs<'program, Target>,
	source: &'program Type,
	target: Target,
) -> usize {
	let pair = (source, target);
	let known = pairs.iter().position(|known| *known == pair);
	known.unwrap_or_else(|| {
		pairs.push(pair);
		pairs.len() - 1
	})
}

/// The access to a field with a name.
pub fn member(name: &str) -> String {
	match name.starts_with('#') {
		true => format!("[{}]", quoted(name)),
		false => format!(".{name}"),
	}
}

pub fn property(name: &str, value: String) -> String {
	if name.starts_with('#') {
		return format!("{}: {value}", quoted(name));
	}
	// In an object literal only a computed key makes __proto__ an own property.
	let key = if name == "__proto__" {
		r#"["__proto__"]"#
	} else {
		name
	};
	format!("{key}: {value}")
}

fn binary_operator(operator: Operator) -> (&'static str, u8) {
	match operator {
		Operator::Add | Operator::Concatenate => ("+", ADDITIVE),
		Operator::Subtract => ("-", ADDITIVE),
		Operator::Multiply => ("*", MULTIPLICATIVE),
		Operator::Divide => ("/", MULTIPLICATIVE),
		Operator::BitAnd => ("&", BIT_AND),
		Operator::BitOr => ("|", BIT_OR),
		Operator::BitXor => ("^", BIT_XOR),
		Operator::ShiftLeft => ("<<", SHIFT),
		Operator::ShiftRight => (">>", SHIFT),
		Operator::UnsignedShiftRight => (">>>", SHIFT),
		Operator::Equal => ("===", EQUALITY),
		Operator::NotEqual => ("!==", EQUALITY),
		Operator::Less => ("<", RELATIONAL),
		Operator::LessOrEqual => ("<=", RELATIONAL),
		Operator::Greater => (">", RELATIONAL),
		Operator::GreaterOrEqual => (">=", RELATIONAL),
		Operator::And => ("&&", AND),
		Operator::Or => ("||", OR),
		Operator::Coalesce => ("??", COALESCE),
	}
}

fn label_name(label: Label) -> String {
	format!("loop{}", label.0)
}

/// Whether a `break` or a `continue` aims at the loop `label` from a loop inside it.
fn needs_label(body: &[Statement], label: Label, nested: bool) -> bool {
	body.iter().any(|statement| match statement {
		Statement::Break(target) | Statement::Continue(target) => nested && *target == label,
		Statement::While { body, .. } => needs_label(body, label, true),
		other => other
			.blocks()
			.into_iter()
			.any(|block| needs_label(block, label, nested)),
	})
}

fn mark_loans(
	block: &fa_ir::Block,
	whole: &impl Fn(&Place) -> bool,
	assigned: &mut [bool],
	taken: &mut [bool],
) {
	for statement in &block.statements {
		for input in statement.inputs() {
			let (place, can_empty) = match input {
				fa_ir::Operand::Borrow(place) => (place, true),
				// Leaving with its payload empties the local.
				fa_ir::Operand::Move(place) => {
					taken[place.local.index()] = true;
					(place, !place.path.is_empty())
				}
				_ => continue,
			};
			if can_empty && whole(place) {
				assigned[place.local.index()] = true;
			}
		}
		match statement {
			fa_ir::Statement::If {
				then_block: first,
				else_block: second,
				..
			}
			| fa_ir::Statement::Catch {
				body: first,
				handler: second,
				..
			} => {
				mark_loans(first, whole, assigned, taken);
				mark_loans(second, whole, assigned, taken);
			}
			fa_ir::Statement::Loop { body, .. } => mark_loans(body, whole, assigned, taken),
			_ => {}
		}
	}
}

/// Whether the value can replace an object on the way to its destination, which JavaScript
/// resolves first: a removal shifts the very item whose field receives the result, a callee
/// replaces what it borrows, and other tasks run during a wait.
fn replaces_owner(value: &Expression, destination: &Place) -> bool {
	let depth = |owner: &Place| {
		let is_owner = owner.local == destination.local;
		is_owner.then(|| destination.path.len().saturating_sub(owner.path.len()))
	};
	if let Some(Expression::Place(items)) = value.changed_argument() {
		return depth(items) > Some(1);
	}
	match value {
		Expression::Wait(_) => !destination.path.is_empty(),
		Expression::Loan { place, .. } => depth(place) > Some(0),
		_ => (value.operands().into_iter()).any(|operand| replaces_owner(operand, destination)),
	}
}

/// What the exits of a block run: the drop of a local, or the wait for the detached tasks.
type Registration = Option<(LocalId, FunctionId)>;

fn registration(statement: &Statement) -> Option<Registration> {
	match statement {
		Statement::Defer { local, destructor } => Some(Some((*local, *destructor))),
		Statement::DeferDrain => Some(None),
		_ => None,
	}
}

fn schedules_children(body: &[Statement]) -> bool {
	body.iter().any(|statement| {
		matches!(statement, Statement::DeferChild { .. })
			|| statement
				.blocks()
				.iter()
				.any(|child| schedules_children(child))
	})
}

fn mark_assigned(
	statements: &[Statement],
	whole: &impl Fn(&Place) -> bool,
	assigned: &mut [bool],
	rebound: &mut [bool],
) {
	for statement in statements {
		if let Statement::ClearReference(local)
		| Statement::Resolve {
			local,
			rebind: true,
			..
		}
		| Statement::Borrow {
			local,
			rebind: true,
			..
		} = statement
		{
			rebound[local.index()] = true;
		}
		if let Statement::Drop { local, .. } = statement {
			assigned[local.index()] = true;
		}
		if let Statement::Borrow { place, .. }
		| Statement::Resolve { owner: place, .. }
		| Statement::Assign { place, .. } = statement
			&& whole(place)
		{
			assigned[place.local.index()] = true;
		}
		for block in statement.blocks() {
			mark_assigned(block, whole, assigned, rebound);
		}
	}
}

fn quoted(text: &str) -> String {
	let mut quoted = String::from("\"");
	escape(text, '"', &mut quoted);
	quoted.push('"');
	quoted
}

/// Writes `text` inside a literal closed by `quote`. A template also escapes `${`, and `\0`
/// becomes `\x00` before a digit, where strict code reads an octal escape.
fn escape(text: &str, quote: char, output: &mut String) {
	let mut characters = text.chars().peekable();
	while let Some(character) = characters.next() {
		match character {
			'\\' => output.push_str("\\\\"),
			'\n' => output.push_str("\\n"),
			'\r' => output.push_str("\\r"),
			'\t' => output.push_str("\\t"),
			'\0' if characters.peek().is_some_and(char::is_ascii_digit) => output.push_str("\\x00"),
			'\0' => output.push_str("\\0"),
			'$' if quote == '`' && characters.peek() == Some(&'{') => output.push_str("\\$"),
			control if control.is_control() => {
				output.push_str(&format!("\\u{:04x}", control as u32));
			}
			other if other == quote => {
				output.push('\\');
				output.push(other);
			}
			other => output.push(other),
		}
	}
}
