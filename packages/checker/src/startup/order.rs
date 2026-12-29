//! Decide once per entry point which initializers to call, and in what order.
//! A value of the entry that something needs before its statement gets an
//! initializer too, when the program is checked again.

use std::collections::{BTreeSet, HashMap, HashSet};

use fa_parser::Name;

use super::{Globals, Stored};
use crate::check::Checker;
use crate::checked::{Body, Local, LocalId, ModuleId, Statement, Test, Types, Visit};
use crate::codes;
use crate::graph::{Node, Uses};
use crate::scopes::LocalKind;

impl Checker<'_> {
	/// Order the initializers that each entry runs before its statements. A value
	/// that something needs before its own statement must have one: leave it to
	/// the next check of the program.
	pub fn startup(&mut self, entry: &mut Body, tests: &mut [Test]) {
		if self.globals.modules.is_empty() {
			return;
		}
		let functions = std::mem::take(&mut self.graph);
		let graph = Graph::new(&functions, &self.globals.modules);
		for &block in &self.globals.blocks.clone() {
			if graph.reads[block.0 as usize].is_empty() {
				let message = "This `watch` block reads no module value, so nothing starts it. Put its code inside a function";
				self.error(
					codes::MODULE_STATEMENT,
					message,
					self.globals.name_of(block).span(),
				);
			}
		}
		let order = self.globals.order(&graph.reads);
		if order.len() == graph.reads.len() {
			for body in std::iter::once(entry).chain(tests.iter_mut().map(|t| &mut t.body)) {
				let early = self.globals.prepare(body, &graph, &order, &self.types);
				self.globals.early.extend(early);
				self.name_modules(body);
			}
		} else {
			self.report_cycles(&graph, &order);
		}
		self.graph = functions;
	}

	/// Name the values that the entry only starts: an error can be about one of them.
	fn name_modules(&self, entry: &mut Body) {
		for &(local, id) in &entry.modules {
			let local = &mut entry.locals[local.0 as usize];
			if local.name.is_empty() && !self.globals.blocks.contains(&id) {
				let name = self.text(self.globals.name_of(id));
				name.trim_start_matches('#').clone_into(&mut local.name);
			}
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
			uses.calls.append(&mut uses.destroys);
			uses.calls.append(&mut uses.handlers);
			let mut reads = graph.call(&uses.calls, &mut called);
			// The entry reads the values that it starts from its own locals.
			let own = uses.locals.iter().filter_map(|local| slots.get(local));
			reads.extend(own.filter(|&&id| !self.is_in_place(id)));
			let reads = graph.read(reads, &mut needed);
			early.extend(reads.iter().filter(|id| waiting.contains(id)));
			if let Some(
				Statement::Declare { local, .. }
				| Statement::Derive { local, .. }
				| Statement::Borrow { local, .. },
			) = statement
				&& let Some(id) = slots.get(local)
			{
				waiting.remove(id);
			}
		}
		self.start_blocks(graph, &mut needed);
		let mut initial: Vec<_> = order.to_vec();
		initial.retain(|id| needed.contains(id) && !self.is_in_place(*id));
		let before = graph.read(initial.clone(), &mut HashSet::new());
		early.extend(before.into_iter().filter(|&id| self.is_in_place(id)));
		// Code that the compiler runs has no statement that starts them.
		let started: HashSet<_> = slots.values().collect();
		let missing = needed.iter().filter(|id| !started.contains(id));
		early.extend(missing.filter(|&&id| self.is_in_place(id)));

		let bound = std::mem::take(&mut body.modules);
		for id in initial {
			let slot = bound.iter().find(|(_, bound)| *bound == id);
			let local = slot.map_or_else(
				|| {
					let kind = self.kind(id);
					body.locals.push(Local {
						is_state: kind == LocalKind::State,
						is_derived: kind == LocalKind::Derived,
						..Local::plain(self.module(id).value_type)
					});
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

	/// Adds the `watch` blocks of the modules that read a value of this entry, and what they need.
	fn start_blocks(&self, graph: &Graph, needed: &mut HashSet<ModuleId>) {
		let reads = |block: ModuleId| graph.read(vec![block], &mut HashSet::new());
		let mut left = self.blocks.clone();
		while let Some(next) =
			(left.iter()).position(|&block| reads(block).iter().any(|read| needed.contains(read)))
		{
			graph.read(vec![left.remove(next)], needed);
		}
	}
}

/// What each function calls and what each initializer reads.
struct Graph<'functions> {
	functions: &'functions [Node],
	reads: Vec<Vec<ModuleId>>,
}

impl<'functions> Graph<'functions> {
	fn new(functions: &'functions [Node], modules: &[Stored]) -> Self {
		let mut graph = Self {
			functions,
			reads: Vec::new(),
		};
		graph.reads = modules
			.iter()
			.map(|stored| {
				let initializer = stored.module.initializer.map(|id| id.0 as usize);
				let mut reads = graph.call(initializer.as_slice(), &mut HashSet::new());
				reads.sort();
				reads.dedup();
				reads
			})
			.collect();
		graph
	}

	/// The module values that these functions read, directly or through the
	/// functions that they call. Skip the functions already seen.
	fn call(&self, functions: &[usize], seen: &mut HashSet<usize>) -> Vec<ModuleId> {
		let mut pending = functions.to_vec();
		let mut reads = Vec::new();
		while let Some(call) = pending.pop() {
			if seen.insert(call)
				&& let Some(function) = self.functions.get(call)
			{
				reads.extend(&function.modules);
				pending.extend(function.calls.iter().chain(&function.handlers));
				pending.extend(&function.destroys);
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
