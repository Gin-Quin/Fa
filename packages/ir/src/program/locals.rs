//! The locals that a function names. A pass that declares more of them numbers them all again.

use std::collections::BTreeSet;

use super::{
	Block, Callee, Function, LocalId, Operand, PathStep, Place, SourcePath, SourceStep, Statement,
	Value,
};
use crate::walk::{Step, walk};

impl Function {
	/// Puts these parameters first, then the other locals in the order of their declarations.
	pub fn order_locals(&mut self, parameters: Vec<LocalId>) {
		self.parameter_count = parameters.len();
		let mut order = parameters;
		order.extend(walk(&self.body).filter_map(|step| match step {
			Step::Handler(error) => Some(error),
			Step::Statement(statement) => statement.declared(),
			_ => None,
		}));
		let mut places = vec![LocalId(0); self.locals.len()];
		for (place, local) in (0..).map(LocalId).zip(&order) {
			places[local.index()] = place;
		}
		let locals = std::mem::take(&mut self.locals).into_iter();
		let mut locals: Vec<_> = locals.map(Some).collect();
		let ordered = order.iter().map(|local| locals[local.index()].take());
		self.locals = ordered
			.map(|local| local.expect("one declaration"))
			.collect();
		let mut place = |local: &mut LocalId| *local = places[local.index()];
		self.body.each_local(&mut place);
	}
}

impl Statement {
	/// The local that starts to exist here.
	pub fn declared(&self) -> Option<LocalId> {
		match self {
			Self::Declare { local, .. }
			| Self::Borrow { local, .. }
			| Self::Resolve {
				local,
				rebind: false,
				..
			} => Some(*local),
			_ => None,
		}
	}

	fn each_local(&mut self, visit: &mut impl FnMut(&mut LocalId)) {
		match self {
			Self::Expose { local, .. }
			| Self::ClearReference(local)
			| Self::Defer { local, .. }
			| Self::Drop { local, .. } => visit(local),
			Self::Declare { local, value } => {
				visit(local);
				value.iter_mut().for_each(|value| value.each_local(visit));
			}
			Self::Resolve {
				local,
				owner,
				selection,
				..
			} => {
				visit(local);
				owner.each_local(visit);
				selection.each_local(visit);
			}
			Self::Borrow {
				local,
				place,
				guard,
			}
			| Self::Reborrow {
				local,
				place,
				guard,
			} => {
				visit(local);
				place.each_local(visit);
				guard.iter_mut().for_each(|guard| guard.each_local(visit));
			}
			Self::DeferChild { place, .. } | Self::Finalize { place, .. } => {
				place.each_local(visit);
			}
			Self::Assign { place, value } => {
				place.each_local(visit);
				value.each_local(visit);
			}
			Self::Call(call) => {
				call.callee.each_local(visit);
				each_operand(&mut call.arguments, visit);
			}
			Self::Start(start) => each_operand(&mut start.arguments, visit),
			Self::Read(path) | Self::Change(path) => path.each_local(visit),
			Self::If {
				condition,
				then_block,
				else_block,
			} => {
				condition.each_local(visit);
				then_block.each_local(visit);
				else_block.each_local(visit);
			}
			Self::Loop { parallel, body, .. } => {
				if let Some(parallel) = parallel {
					visit(&mut parallel.counter);
					visit(&mut parallel.end);
					parallel.threads.iter_mut().for_each(&mut *visit);
				}
				body.each_local(visit);
			}
			Self::Catch {
				body,
				error,
				handler,
			} => {
				body.each_local(visit);
				visit(error);
				handler.each_local(visit);
			}
			Self::Return(operand) => each_operand(operand.as_mut_slice(), visit),
			Self::Throw(operand) => operand.each_local(visit),
			Self::AssertionFailed(assertion) => each_operand(&mut assertion.operands, visit),
			Self::DeferDrain | Self::Break(_) | Self::Continue(_) | Self::Stop { .. } => {}
		}
	}
}

impl Block {
	/// The locals that the block names, once each.
	pub fn locals(&self) -> BTreeSet<LocalId> {
		let mut locals = BTreeSet::new();
		// The only walk through the names can change them.
		(self.clone()).each_local(&mut |local| _ = locals.insert(*local));
		locals
	}

	pub fn each_local(&mut self, visit: &mut impl FnMut(&mut LocalId)) {
		let statements = self.statements.iter_mut();
		statements.for_each(|statement| statement.each_local(visit));
	}
}

impl Value {
	fn each_local(&mut self, visit: &mut impl FnMut(&mut LocalId)) {
		match self {
			Self::Select(Some(selected)) => {
				selected.owner.each_local(visit);
				selected.place.each_local(visit);
				each_operand(selected.guard.as_mut_slice(), visit);
			}
			Self::Use(operand) | Self::Is(operand, _) | Self::Unary { operand, .. } => {
				operand.each_local(visit);
			}
			Self::Record(fields) => each_operand(&mut fields.values, visit),
			Self::Closure(_, operands) | Self::Array(operands) | Self::Transform(_, operands) => {
				each_operand(operands, visit);
			}
			Self::Slice(operands) => each_operand(&mut operands[..], visit),
			Self::Tag(_, data) => each_operand(data.as_mut_slice(), visit),
			Self::Binary { left, right, .. } => {
				left.each_local(visit);
				right.each_local(visit);
			}
			Self::Call(call) => {
				call.callee.each_local(visit);
				each_operand(&mut call.arguments, visit);
			}
			Self::Start(start) => each_operand(&mut start.arguments, visit),
			Self::Source(path) => path.iter_mut().for_each(|path| path.each_local(visit)),
			Self::SourceAmong(places) => {
				places.iter_mut().for_each(|place| place.each_local(visit))
			}
			Self::Select(None) | Self::Arguments | Self::Module(_) | Self::Observer => {}
		}
	}
}

impl Callee {
	fn each_local(&mut self, visit: &mut impl FnMut(&mut LocalId)) {
		if let Self::Indirect(local) = self {
			visit(local);
		}
	}
}

impl Operand {
	fn each_local(&mut self, visit: &mut impl FnMut(&mut LocalId)) {
		match self {
			Self::Constant(_) => {}
			Self::Place(place)
			| Self::Copy(place)
			| Self::Move(place)
			| Self::Borrow(place)
			| Self::Forward(place) => place.each_local(visit),
			Self::Gather(items) => {
				let items = items.iter_mut();
				items.for_each(|item| item.place.each_local(visit));
			}
		}
	}
}

impl Place {
	fn each_local(&mut self, visit: &mut impl FnMut(&mut LocalId)) {
		visit(&mut self.local);
		for step in &mut self.path {
			match step {
				PathStep::Index(index) | PathStep::Byte(index) => index.each_local(visit),
				PathStep::View(bounds) => each_operand(&mut bounds[..], visit),
				_ => {}
			}
		}
	}
}

impl SourcePath {
	fn each_local(&mut self, visit: &mut impl FnMut(&mut LocalId)) {
		self.source.each_local(visit);
		for step in &mut self.steps {
			if let SourceStep::Item(item) = step {
				item.each_local(visit);
			}
		}
	}
}

fn each_operand(operands: &mut [Operand], visit: &mut impl FnMut(&mut LocalId)) {
	let operands = operands.iter_mut();
	operands.for_each(|operand| operand.each_local(visit));
}
