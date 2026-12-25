//! Decide once per entry point which initializers to call, and in what order.
//! A value of the entry that something needs before its statement gets an
//! initializer too, when the program is checked again.

use std::collections::{BTreeSet, HashMap, HashSet};

use fa_parser::Name;

use super::{Globals, Stored};
use crate::check::Checker;
use crate::checked::{
	Body, Callee, ExpressionKind, Function, FunctionId, Local, LocalId, ModuleId, Owner, Statement,
	Test, Type, Types, Visit,
};

impl Checker<'_> {
	/// Order the initializers that each entry runs before its statements. A value
	/// that something needs before its own statement must have one: leave it to
	/// the next check of the program.
	pub fn startup(&mut self, functions: &mut [Function], entry: &mut Body, tests: &mut [Test]) {
		if self.globals.modules.is_empty() {
			return;
		}
		let calls = functions
			.iter_mut()
			.map(|function| {
				let mut uses = Uses::default();
				let block = &function.body.block;
				block.any(&mut |visit| uses.visit(visit, &self.types));
				uses.discard_unread(&mut function.body);
				uses.calls
			})
			.collect();
		let graph = Graph::new(functions, calls, &self.globals.modules);
		let order = self.globals.order(&graph.reads);
		if order.len() != graph.reads.len() {
			self.report_cycles(&graph, &order);
			return;
		}
		for body in std::iter::once(entry).chain(tests.iter_mut().map(|t| &mut t.body)) {
			let early = self.globals.prepare(body, &graph, &order, &self.types);
			self.globals.early.extend(early);
		}
	}

	/// Report only cycle members. A value that merely needs a member of the
	/// cycle has no error of its own.
	fn report_cycles(&mut self, graph: &Graph, order: &[ModuleId]) {
		let ordered: HashSet<_> = order.iter().collect();
		for id in (0..graph.reads.len() as u32).map(ModuleId) {
			if !ordered.contains(&id)
				&& graph
					.read(graph.reads[id.0 as usize].clone(), &mut HashSet::new())
					.contains(&id)
			{
				self.cycle(self.globals.name_of(id));
			}
		}
	}
}

impl Globals {
	fn is_in_place(&self, id: ModuleId) -> bool {
		self.modules[id.0 as usize].module.initializer.is_none()
	}

	/// Each value after those it reads. Source order breaks ties.
	fn order(&self, reads: &[Vec<ModuleId>]) -> Vec<ModuleId> {
		let position = |index: usize| (self.modules[index].name.start, index);
		let mut order = Vec::new();
		let mut following = vec![Vec::new(); reads.len()];
		let mut remaining: Vec<_> = reads.iter().map(Vec::len).collect();
		let mut ready = BTreeSet::new();
		for (index, reads) in reads.iter().enumerate() {
			if reads.is_empty() {
				ready.insert(position(index));
			}
			for read in reads {
				following[read.0 as usize].push(index);
			}
		}
		while let Some((_, index)) = ready.pop_first() {
			order.push(ModuleId(index as u32));
			for &next in &following[index] {
				remaining[next] -= 1;
				if remaining[next] == 0 {
					ready.insert(position(next));
				}
			}
		}
		order
	}

	/// Keep the module values that this entry shares with functions, its
	/// initializers first. Give the names of the others that something needs
	/// before the statement that starts them.
	fn prepare(
		&self,
		body: &mut Body,
		graph: &Graph,
		order: &[ModuleId],
		types: &Types,
	) -> Vec<Name> {
		let slots: HashMap<_, _> = body.modules.iter().copied().collect();
		let mut waiting: HashSet<_> = slots.values().copied().collect();
		waiting.retain(|&id| self.is_in_place(id));
		let mut early = Vec::new();
		let mut called = HashSet::new();
		let mut needed = HashSet::new();
		let statements = body.block.statements.iter().map(Some).chain([None]);
		for statement in statements {
			let mut uses = Uses::default();
			let mut visit = |visit: Visit| uses.visit(visit, types);
			match (statement, &body.block.result) {
				(Some(statement), _) => statement.any(&mut visit),
				(None, Some(result)) => result.any(&mut visit),
				(None, None) => false,
			};
			let mut reads = graph.call(&uses.calls, &mut called);
			// The entry reads the values that it starts from its own locals.
			let own = uses.locals.iter().filter_map(|local| slots.get(local));
			reads.extend(own.filter(|&&id| !self.is_in_place(id)));
			let reads = graph.read(reads, &mut needed);
			early.extend(reads.iter().filter(|id| waiting.contains(id)));
			if let Some(Statement::Declare { local, .. } | Statement::Borrow { local, .. }) =
				statement
				&& let Some(id) = slots.get(local)
			{
				waiting.remove(id);
			}
		}
		let mut initial: Vec<_> = order.to_vec();
		initial.retain(|id| needed.contains(id) && !self.is_in_place(*id));
		let before = graph.read(initial.clone(), &mut HashSet::new());
		early.extend(before.into_iter().filter(|&id| self.is_in_place(id)));

		let bound = std::mem::take(&mut body.modules);
		for id in initial {
			let slot = bound.iter().find(|(_, bound)| *bound == id);
			let local = slot.map_or_else(
				|| {
					let ty = self.modules[id.0 as usize].module.value_type;
					body.locals.push(module_slot(ty));
					LocalId(body.locals.len() as u32 - 1)
				},
				|&(local, _)| local,
			);
			body.modules.push((local, id));
		}
		for (local, id) in bound {
			if needed.contains(&id) && self.is_in_place(id) {
				let selection = self.modules[id.0 as usize].module.selection;
				body.locals[local.0 as usize].projection = selection.map(Box::new);
				body.modules.push((local, id));
			}
		}
		early.into_iter().map(|id| self.name_of(id)).collect()
	}
}

/// A value that the entry only initializes for the functions that read it.
fn module_slot(value_type: Type) -> Local {
	Local {
		is_temporary: false,
		projection: None,
		dependent: None,
		writes_through: false,
		name: String::new(),
		value_type,
		is_binding: false,
		is_capture: false,
		direct_function: false,
		item_of: None,
	}
}

/// What each function calls and what each initializer reads.
struct Graph<'functions> {
	functions: &'functions [Function],
	calls: Vec<Vec<FunctionId>>,
	reads: Vec<Vec<ModuleId>>,
}

impl<'functions> Graph<'functions> {
	fn new(
		functions: &'functions [Function],
		calls: Vec<Vec<FunctionId>>,
		modules: &[Stored],
	) -> Self {
		let mut graph = Self {
			functions,
			calls,
			reads: Vec::new(),
		};
		graph.reads = modules
			.iter()
			.map(|stored| {
				let initializer = stored.module.initializer.as_slice();
				let mut reads = graph.call(initializer, &mut HashSet::new());
				reads.sort();
				reads.dedup();
				reads
			})
			.collect();
		graph
	}

	/// The module values that these functions read, directly or through the
	/// functions that they call. Skip the functions already seen.
	fn call(&self, functions: &[FunctionId], seen: &mut HashSet<FunctionId>) -> Vec<ModuleId> {
		let mut pending = functions.to_vec();
		let mut reads = Vec::new();
		while let Some(call) = pending.pop() {
			let index = call.0 as usize;
			if seen.insert(call)
				&& let Some(function) = self.functions.get(index)
			{
				reads.extend(function.body.modules.iter().map(|&(_, id)| id));
				pending.extend(&self.calls[index]);
			}
		}
		reads
	}

	/// These values and those that their initializers need, but not the ones
	/// already seen.
	fn read(&self, mut pending: Vec<ModuleId>, seen: &mut HashSet<ModuleId>) -> Vec<ModuleId> {
		let mut found = Vec::new();
		while let Some(id) = pending.pop() {
			if seen.insert(id) {
				found.push(id);
				pending.extend(&self.reads[id.0 as usize]);
			}
		}
		found
	}
}

/// The functions that some code can run and the locals that it uses.
#[derive(Default)]
struct Uses {
	calls: Vec<FunctionId>,
	locals: HashSet<LocalId>,
}

impl Uses {
	fn visit(&mut self, visit: Visit, types: &Types) -> bool {
		match visit {
			Visit::Statement(Statement::Assign { local, .. }) => {
				self.locals.insert(*local);
			}
			Visit::Expression(expression) => match &expression.kind {
				ExpressionKind::Local(local) | ExpressionKind::Is { local, .. } => {
					self.locals.insert(*local);
				}
				ExpressionKind::Call {
					callee: Callee::Function(id),
					..
				}
				| ExpressionKind::Closure(id, _) => self.calls.push(*id),
				// Whoever creates a resource runs its destructor later.
				ExpressionKind::Object(_) => {
					self.calls.extend(types.destructor(expression.value_type))
				}
				_ => {}
			},
			_ => {}
		}
		false
	}

	/// A rewritten default or closure is a function like any other. Discard
	/// bindings read only in code that could never be reached.
	fn discard_unread(&mut self, body: &mut Body) {
		if let Some(returned) = &body.returned
			&& let ExpressionKind::Local(root) = returned.owner.kind
		{
			self.locals.insert(root);
		}
		for &(alias, _) in &body.modules {
			if self.locals.contains(&alias)
				&& let Some(root) = body.locals[alias.0 as usize].item_of
			{
				self.locals.insert(root);
			}
		}
		// A dependent parameter resolves its selection at entry even if the
		// implementation only reads the selected value.
		let owners: HashSet<_> = body
			.locals
			.iter()
			.filter_map(|local| match local.dependent.as_deref()?.owner {
				Owner::Module(id) => Some(id),
				_ => None,
			})
			.collect();
		body.modules
			.retain(|(local, id)| self.locals.contains(local) || owners.contains(id));
	}
}
