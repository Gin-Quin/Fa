//! An array can give its items to a loop when no other use needs it.
//! Read-only loops keep borrowing, including the lifetime of their items.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use fa_checker::SourceMap;
use fa_checker::checked::{Category, Types};
use fa_ir::{
	BinaryOperator, Block, Builtin, Call, Callee, Constant, Function, Label, LengthUse, LocalId,
	Operand, Ownership, Program, Statement, UnaryOperator, Value,
};

use super::{Analysis, Contracts, Flow, Notes, Site, cleanup};
use crate::binary;

/// The binding of a whole item, in the order in which the loops start.
#[derive(Clone, Copy)]
pub(crate) struct Iteration {
	pub item: LocalId,
	pub array: LocalId,
	pub length: LocalId,
	pub label: Label,
}

pub(super) fn prepare(
	program: &mut Program,
	index: usize,
	notes: &mut Notes,
	contracts: &Contracts,
	types: &Types,
	map: &SourceMap,
) {
	if notes.iterations.is_empty() {
		return;
	}
	let function = &program.functions[index];
	let mut flow = Flow::new(program, function);
	// Test the last use at the length read. In this graph the item would be a
	// fresh local each round. Reads through any other alias still count.
	let bindings: HashMap<_, _> = notes
		.iterations
		.iter()
		.map(|it| {
			(
				it.item,
				Statement::Declare {
					local: it.item,
					value: None,
				},
			)
		})
		.collect();
	for step in &mut flow.steps {
		if let Statement::Borrow { local, .. } = step
			&& let Some(binding) = bindings.get(local)
		{
			*step = binding;
		}
	}
	let analysis = Analysis::new(program, function, flow, notes, contracts, types, map);
	let selected = analysis.taken_items();
	if selected.is_empty() {
		return;
	}
	let function = Arc::make_mut(&mut program.functions[index]);
	let mut plan = Plan::default();
	for it in &notes.iterations {
		if selected.contains(&it.item) {
			plan.add(function, *it);
		}
	}
	plan.expand(function, notes);
}

impl Analysis<'_> {
	fn taken_items(&self) -> HashSet<LocalId> {
		let mut lengths = HashMap::new();
		let mut parallel = HashSet::new();
		let mut needed = HashSet::new();
		for (here, &step) in self.flow.steps.iter().enumerate() {
			match step {
				Statement::Declare {
					local,
					value:
						Some(Value::Unary {
							operator: UnaryOperator::Length(LengthUse::Walk),
							..
						}),
				} => {
					lengths.insert(*local, here);
				}
				Statement::Loop {
					label,
					parallel: Some(_),
					..
				} => {
					parallel.insert(*label);
				}
				_ => {}
			}
			if let Some(call) = step.call()
				&& call.callee == Callee::Builtin(Builtin::TaskResult)
				&& let Some(handle) = call.arguments[0].place()
				&& let Some(task) = self.places.source(handle.local)
			{
				needed.insert(task.local);
			}
			for (index, input) in step.inputs().iter().enumerate() {
				if let Operand::Place(place) = input
					&& self.function.local(place.local).ownership == Ownership::Borrowed
					&& self.stores(step, index)
					&& self.category(place, self.notes.statements[here].input(index))
						!= Category::Ordinary
					&& self
						.destination(here, index)
						.is_none_or(|ty| self.types.ownership(ty) != Category::Ordinary)
				{
					needed.insert(place.local);
				}
			}
		}
		// Taking an item of a nested array first needs its enclosing item.
		for it in self.notes.iterations.iter().rev() {
			if needed.contains(&it.item) {
				needed.insert(it.array);
			}
		}
		let mut taken = HashSet::new();
		for it in &self.notes.iterations {
			let Some(&here) = lengths.get(&it.length) else {
				continue;
			};
			let array = self.function.local(it.array);
			let place = it.array.into();
			if needed.contains(&it.item)
				&& !parallel.contains(&it.label)
				&& (array.ownership == Ownership::Owned || taken.contains(&it.array))
				&& !self.places.modules[it.array.index()]
				&& !self.notes.constants.contains(&it.array)
				&& !self.may_be_shown(here, &place)
				&& self.next_use(here, &place).is_none()
			{
				taken.insert(it.item);
			}
		}
		taken
	}
}

/// Move the array once, reverse it in place, and take its last element
/// in constant time. The original loop counter still runs forwards.
#[derive(Default)]
struct Plan {
	starts: HashMap<LocalId, (LocalId, LocalId, LocalId)>,
	items: HashMap<LocalId, (LocalId, LocalId)>,
	ends: HashMap<Label, LocalId>,
}

impl Plan {
	fn add(&mut self, function: &mut Function, it: Iteration) {
		let array = function.local(it.array).value_type.clone();
		let number = function.local(it.length).value_type.clone();
		let rest = cleanup::add(&mut function.locals, array);
		let left = cleanup::add(&mut function.locals, number);
		function.locals[it.item.index()].ownership = Ownership::Owned;
		self.starts.insert(it.length, (it.array, rest, left));
		self.items.insert(it.item, (rest, left));
		self.ends.insert(it.label, rest);
	}

	fn expand(&self, function: &mut Function, notes: &mut Notes) {
		let mut sites = std::mem::take(&mut notes.statements).into_iter();
		let mut ends = Vec::new();
		self.block(&mut function.body, &mut sites, notes, &mut ends);
		for end in notes.ends.iter_mut().flatten() {
			*end = ends[*end];
		}
	}

	fn block(
		&self,
		block: &mut Block,
		sites: &mut impl Iterator<Item = Site>,
		notes: &mut Notes,
		ends: &mut Vec<usize>,
	) {
		let out = &mut block.statements;
		for mut statement in std::mem::take(out) {
			match &mut statement {
				Statement::If {
					then_block: first,
					else_block: second,
					..
				}
				| Statement::Catch {
					body: first,
					handler: second,
					..
				} => {
					self.block(first, sites, notes, ends);
					self.block(second, sites, notes, ends);
				}
				Statement::Loop { body, .. } => self.block(body, sites, notes, ends),
				_ => {}
			}
			let site = sites.next().unwrap();
			let read = |id: LocalId| Operand::Place(id.into());
			if let Statement::Borrow { local, .. } = statement
				&& let Some(&(rest, left)) = self.items.get(&local)
			{
				out.push(Statement::Assign {
					place: left.into(),
					value: binary(
						BinaryOperator::Subtract,
						read(left),
						Operand::Constant(Constant::Integer(1.into())),
					),
				});
				notes.statements.push(site.beside());
				let call = Call::new(
					Callee::Builtin(Builtin::ArrayTake),
					vec![read(rest), read(left)],
				);
				statement = Statement::Declare {
					local,
					value: Some(Value::Call(call)),
				};
			}
			ends.push(notes.statements.len());
			let start = statement
				.declared()
				.and_then(|id| Some((id, *self.starts.get(&id)?)));
			if let Statement::Loop { label, .. } = statement
				&& let Some(&rest) = self.ends.get(&label)
			{
				notes.ends[rest.index()] = Some(ends.len() - 1);
			}
			out.push(statement);
			notes.statements.push(site);
			if let Some((length, (array, rest, left))) = start {
				notes.local(rest, notes.ty(array), true, true);
				notes.local(left, notes.ty(length), true, true);
				notes.reversed.push(rest);
				out.push(Statement::Declare {
					local: rest,
					value: Some(Value::Use(read(array))),
				});
				out.push(Statement::Call(Call::new(
					Callee::Builtin(Builtin::ArrayReverse),
					vec![read(rest)],
				)));
				out.push(Statement::Declare {
					local: left,
					value: Some(Value::Use(read(length))),
				});
				notes
					.statements
					.extend([Site::default(), Site::default(), Site::default()]);
			}
		}
	}
}
