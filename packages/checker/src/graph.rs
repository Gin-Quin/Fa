//! What each function names, calls and reads: the order of the initializers, the recursion
//! rules and the exclusive arguments need the whole program. Every body is checked by then, or
//! an earlier check left the same facts about it.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::check::Checker;
use crate::checked::{
	Body, Callee, Expression, ExpressionKind, FieldMode, ForeignCode, Function, LocalId, ModuleId,
	Outside, Owner, PathStep, Statement, StoredCode, Type, Types, Visit,
};
use crate::iteration::place;
use crate::scopes::LocalKind;

/// One function, by its position in the table of the checker. Those that only an earlier check
/// read come after that table.
#[derive(Clone, Debug, Default)]
pub(crate) struct Node {
	/// The functions that its code names, even where nothing runs.
	pub named: Vec<usize>,
	/// The functions that it calls or keeps.
	pub calls: Vec<usize>,
	/// Those that a worker runs for it, which are among its calls.
	pub actions: Vec<Action>,
	/// The fields of workers that it changes.
	pub renewed: BTreeSet<u64>,
	/// The event handlers that it gives to components, which it never calls.
	pub handlers: Vec<usize>,
	/// The destructors of the resources that it creates, which run later.
	pub destroys: Vec<usize>,
	/// Those of the values that it has, which can end while it runs.
	pub ends: Vec<usize>,
	/// The module values that it needs when it starts.
	pub modules: Vec<ModuleId>,
	/// Those that its own code reads.
	pub reads: Vec<ModuleId>,
	/// Those that its own code can change.
	pub writes: Vec<ModuleId>,
	/// Those that it does change, or that it declares with `mutates`. The top level has none.
	pub changes: Vec<ModuleId>,
	pub stored: StoredCode,
	/// Whether its own code prints, starts or changes a task, changes a shared value, or reads a
	/// `mutable` module value that nothing follows.
	pub acts: bool,
	/// The files of its code: a default argument or a generic body comes from its declaration.
	pub files: BTreeSet<usize>,
	/// Whether its body gives errors that nothing declares.
	pub infers_failures: bool,
}

/// A function that a worker runs at its turn.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Action {
	pub function: usize,
	/// Whether a task keeps it. Whoever starts it can then wait for its end.
	pub is_kept: bool,
	/// The field that holds this worker, when the one that starts the action has it in its contents.
	pub field: Option<u64>,
}

/// The functions that some code can run and the locals that it uses.
#[derive(Default)]
pub(crate) struct Uses {
	pub calls: Vec<usize>,
	/// Each one with the local that holds its worker.
	actions: Vec<(Action, LocalId)>,
	pub handlers: Vec<usize>,
	pub destroys: Vec<usize>,
	pub locals: Vec<LocalId>,
	/// Those that it reads outside their `state` fields.
	plain: Vec<LocalId>,
	/// The places that each local names when it is an alias. What a `state` field holds has none.
	names: HashMap<LocalId, Vec<Option<LocalId>>>,
	pub acts: bool,
}

impl Uses {
	pub fn visit(&mut self, visit: Visit, types: &Types) -> bool {
		match visit {
			Visit::Statement(Statement::Assign { local, .. }) => self.locals.push(*local),
			Visit::Statement(
				Statement::Declare { local, value }
				| Statement::Borrow { local, value }
				| Statement::Reuse { local, value },
			) => {
				let named = named(value, types);
				self.names.entry(*local).or_default().push(named);
			}
			Visit::Expression(expression) => match &expression.kind {
				ExpressionKind::Local(local) | ExpressionKind::Is { local, .. } => {
					self.locals.push(*local);
					let is_plain = !types.follows_part(expression.value_type);
					self.plain.extend(is_plain.then_some(*local));
				}
				ExpressionKind::Field { object, field } => {
					let is_plain = !types.follows_field(object.value_type, *field);
					self.plain.extend(named(object, types).filter(|_| is_plain));
				}
				ExpressionKind::Closure(id, _) if types.is_handler(expression.value_type) => {
					self.handlers.push(id.0 as usize)
				}
				ExpressionKind::Call {
					callee: Callee::Function(id),
					..
				}
				| ExpressionKind::Closure(id, _) => self.calls.push(id.0 as usize),
				ExpressionKind::Call {
					callee: Callee::Builtin(builtin),
					..
				} => self.acts |= !builtin.changes_array(),
				ExpressionKind::Start { call, is_action } => {
					self.acts = true;
					if *is_action
						&& let ExpressionKind::IndirectCall { callee, arguments } = &call.kind
						&& let ExpressionKind::Closure(function, _) = callee.kind
						&& let Some(ExpressionKind::Local(worker)) =
							arguments.first().map(|a| &a.kind)
					{
						let action = Action {
							function: function.0 as usize,
							is_kept: expression.value_type.has_values(),
							field: None,
						};
						self.actions.push((action, *worker));
					}
				}
				ExpressionKind::Contents { changes: true, .. } => self.acts = true,
				// Whoever creates a resource runs its destructor later.
				ExpressionKind::Object(_) => {
					let destructor = types.destructor(expression.value_type);
					self.destroys.extend(destructor.map(|id| id.0 as usize));
				}
				_ => {}
			},
			_ => {}
		}
		false
	}

	/// The locals whose places it reads outside their `state` fields, by any name.
	fn plain_places(&self, body: &Body) -> HashSet<LocalId> {
		let named = |local: &LocalId| {
			let is_alias = body.locals[local.0 as usize].item_of.is_some();
			self.names.get(local).filter(|_| is_alias)
		};
		let mut places = HashSet::new();
		let mut pending = self.plain.clone();
		while let Some(local) = pending.pop() {
			if places.insert(local) {
				pending.extend(named(&local).into_iter().flatten().flatten());
			}
		}
		places.retain(|local| named(local).is_none());
		places
	}
}

/// The local of a place, unless a `state` field leads there.
fn named(value: &Expression, types: &Types) -> Option<LocalId> {
	let mut path = Vec::new();
	let root = place(value, Some(&mut path));
	let is_state = |step: &PathStep| {
		matches!(step, PathStep::Field(Type::Object(id), field)
			if types.fields(*id)[*field].mode == FieldMode::State)
	};
	root.filter(|_| !path.iter().any(is_state))
}

/// The module values that the code reads, through a view or an item too.
fn reads(body: &Body, locals: &HashSet<LocalId>) -> Vec<ModuleId> {
	let root = |local: &LocalId| body.locals[local.0 as usize].item_of.unwrap_or(*local);
	let roots: HashSet<_> = locals.iter().map(root).collect();
	let read = body.modules.iter().filter(|(slot, _)| roots.contains(slot));
	read.map(|&(_, id)| id).collect()
}

/// A rewritten default or closure is a function like any other. Discard bindings read only in
/// code that could never be reached.
fn discard_unread(body: &mut Body, mut locals: HashSet<LocalId>) {
	if let Some(returned) = &body.returned
		&& let ExpressionKind::Local(root) = returned.owner.kind
	{
		locals.insert(root);
	}
	for &(alias, _) in &body.modules {
		if locals.contains(&alias)
			&& let Some(root) = body.locals[alias.0 as usize].item_of
		{
			locals.insert(root);
		}
	}
	// A dependent parameter resolves its selection at entry even if the
	// implementation only reads the selected value.
	let owner = |local: &crate::checked::Local| match local.dependent.as_deref()?.owner {
		Owner::Module(id) => Some(id),
		_ => None,
	};
	let owners: HashSet<_> = body.locals.iter().filter_map(owner).collect();
	body.modules
		.retain(|(local, id)| locals.contains(local) || owners.contains(id));
}

impl Checker<'_> {
	/// Reads the bodies once, when all of them are checked.
	pub(crate) fn build_graph(&mut self) {
		let map = &self.tree.source_map;
		let types = &self.types;
		let globals = &self.globals;
		let mut endings = HashMap::new();
		let nodes = self.functions.iter_mut().map(|entry| {
			let mut node = Node {
				named: std::mem::take(&mut entry.callees),
				infers_failures: entry.infers_failures(),
				..Node::default()
			};
			let Some(Function {
				span,
				body,
				outside,
				..
			}) = &mut entry.checked
			else {
				return node;
			};
			let mut home = map.file_range(map.file_index(span.start));
			node.files.insert(map.file_index(span.start));
			let mut uses = Uses::default();
			body.block.any(&mut |visit| {
				if let Visit::Expression(expression) = &visit
					&& !home.contains(&expression.span.start)
				{
					let file = map.file_index(expression.span.start);
					node.files.insert(file);
					home = map.file_range(file);
				}
				uses.visit(visit, types)
			});
			let mut reads_plain = false;
			if !body.modules.is_empty() {
				let mut plain = reads(body, &uses.plain_places(body)).into_iter();
				reads_plain = plain.any(|module| globals.kind(module) == LocalKind::Mutable);
				let locals: HashSet<_> = uses.locals.into_iter().collect();
				node.reads = reads(body, &locals);
				discard_unread(body, locals);
				node.modules = body.modules.iter().map(|&(_, id)| id).collect();
				node.writes = body.written_modules().collect();
				let changes = |id: &ModuleId| body.changes.contains(&globals.name_of(*id));
				node.changes = node.modules.iter().copied().filter(changes).collect();
			}
			node.calls = uses.calls;
			let actions = uses.actions.into_iter().map(|(action, worker)| Action {
				field: body.locals[worker.0 as usize].from_field,
				..action
			});
			node.actions = actions.collect();
			node.renewed = std::mem::take(&mut body.renewed);
			node.handlers = uses.handlers;
			// Whoever reads a derived value can run the code that computes it.
			let read = node.reads.iter();
			let computed = read.filter_map(|&module| globals.derivation(module));
			node.calls
				.extend(computed.map(|derived| derived.compute.0 as usize));
			node.acts = uses.acts || reads_plain;
			if let Some(Outside::Foreign(foreign)) = outside {
				node.acts |= matches!(foreign.code, ForeignCode::Symbol(_));
				node.calls.extend(foreign.callbacks());
			}
			node.destroys = uses.destroys;
			node.stored = body.stored_code;
			let held: HashSet<_> = body.locals.iter().map(|local| local.value_type).collect();
			for ty in held {
				let ending = endings.entry(ty).or_insert_with(|| types.ending(ty));
				let (destructors, ends_blocks) = &*ending;
				(node.ends).extend(destructors.iter().map(|id| id.0 as usize));
				node.stored.ends_blocks |= ends_blocks;
			}
			node
		});
		self.graph = nodes.collect();
	}

	/// Whether at least one call leads from `start` to `target`.
	pub(crate) fn reaches(&self, start: usize, target: usize) -> bool {
		let mut seen = HashSet::from([start]);
		let mut pending = vec![start];
		while let Some(function) = pending.pop() {
			let named = &self.graph[function].named;
			if named.contains(&target) {
				return true;
			}
			pending.extend(named.iter().filter(|&&function| seen.insert(function)));
		}
		false
	}

	/// Finds the functions that call themselves, directly or through others.
	pub(crate) fn find_cycles(&mut self) {
		self.cycles = cycles(self.graph.len(), |function| &self.graph[function].named).0;
	}

	/// Whether calls lead from each of these functions to the other one.
	pub(crate) fn share_cycle(&self, first: usize, second: usize) -> bool {
		self.cycles[first].is_some() && self.cycles[first] == self.cycles[second]
	}
}

/// The cycle that holds each of these functions, named by one of its members, when `calls` gives the
/// functions that one of them names. Then all the functions, each one after those that it names,
/// except in a cycle. Tarjan's algorithm: one walk, whose path is a list so that a long chain of
/// calls needs no deep recursion.
pub fn cycles<'calls>(
	count: usize,
	calls: impl Fn(usize) -> &'calls [usize],
) -> (Vec<Option<usize>>, Vec<usize>) {
	let mut order = Vec::with_capacity(count);
	let mut cycles = vec![None; count];
	// The rank of each function in the walk, from 1, and the lowest one that its calls reach.
	let mut ranks = vec![0; count];
	let mut lowest = vec![0; count];
	let mut visited = 0;
	// The functions whose cycle is not known yet, in the order of the walk.
	let mut open = Vec::new();
	let mut is_open = vec![false; count];
	for start in 0..count {
		let mut path = Vec::new();
		let mut entered = (ranks[start] == 0).then_some(start);
		loop {
			if let Some(function) = entered.take() {
				visited += 1;
				(ranks[function], lowest[function]) = (visited, visited);
				open.push(function);
				is_open[function] = true;
				path.push((function, calls(function).iter()));
			}
			let Some((function, called)) = path.last_mut() else {
				break;
			};
			let function = *function;
			if let Some(&called) = called.next() {
				if ranks[called] == 0 {
					entered = Some(called);
				} else if is_open[called] {
					lowest[function] = lowest[function].min(ranks[called]);
				}
				continue;
			}
			path.pop();
			if let Some(&(caller, _)) = path.last() {
				lowest[caller] = lowest[caller].min(lowest[function]);
			}
			if lowest[function] == ranks[function] {
				let first = open.iter().rposition(|&member| member == function);
				let members = open.split_off(first.expect("the walk entered it"));
				let is_cycle = members.len() > 1 || calls(function).contains(&function);
				for member in members.into_iter().rev() {
					order.push(member);
					is_open[member] = false;
					cycles[member] = is_cycle.then_some(function);
				}
			}
		}
	}
	(cycles, order)
}

#[cfg(test)]
mod tests {
	use super::cycles;

	#[test]
	fn each_function_knows_its_cycle() {
		let calls = [
			vec![1, 4],
			vec![2],
			vec![1, 3],
			vec![],
			vec![4],
			vec![6],
			vec![7, 3],
			vec![5],
		];
		let (cycles, order) = cycles(calls.len(), |function| &calls[function]);
		let [.., a, b, c, d] = cycles[..] else {
			panic!()
		};
		assert_eq!(cycles[..4], [None, Some(1), Some(1), None]);
		assert_eq!([a, b, c, d], [Some(4), Some(5), Some(5), Some(5)]);
		assert_eq!(order, [3, 2, 1, 4, 0, 7, 6, 5]);
	}

	#[test]
	fn a_long_chain_does_not_recurse() {
		let calls: Vec<_> = (0..100_000)
			.map(|function| [(function + 1) % 100_000])
			.collect();
		let (cycles, _) = cycles(calls.len(), |function| &calls[function]);
		assert!(cycles.iter().all(|&cycle| cycle == Some(0)));
	}
}
