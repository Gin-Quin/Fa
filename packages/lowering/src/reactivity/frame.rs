//! What the names of a function stand for while the code of an observer runs it.

use std::rc::Rc;

use fa_ir::{Function, FunctionId, LocalId, ModuleId, Operand, SourceStep, Statement, Value};
use rustc_hash::FxHashMap as HashMap;

use super::code::{Access, Code, Receiver, is_name};
use super::parts::{Part, Reach};
use super::sources::import;

/// A part of a place that exists before the run.
#[derive(Clone, PartialEq)]
pub(super) struct Spot {
	/// The function that declares the place, also for a value of a module.
	pub function: FunctionId,
	pub part: Part,
}

impl Spot {
	pub fn of(function: FunctionId, local: LocalId) -> Self {
		let part = Part {
			// What a name leads to says if it is in a `state` field.
			reach: Reach::Around,
			..Part::of(local)
		};
		Self { function, part }
	}
}

/// How many places a name that moves can stand for.
const PLACES: usize = 8;

/// What a name stands for: nothing when the run itself creates the value.
#[derive(Clone, Default)]
pub(super) struct Meaning {
	spots: Vec<Spot>,
	closure: Option<Rc<Closure>>,
}

impl PartialEq for Meaning {
	/// Two closures are the same when one statement made them once. Those that a function gives to
	/// itself share what they capture, so a comparison of all of it could take forever.
	fn eq(&self, other: &Self) -> bool {
		let closures = (self.closure.as_ref()).zip(other.closure.as_ref());
		self.spots == other.spots
			&& self.closure.is_some() == other.closure.is_some()
			&& closures.is_none_or(|(first, second)| Rc::ptr_eq(first, second))
	}
}

/// A function, with what its first parameters stand for.
#[derive(PartialEq)]
pub(super) struct Closure {
	pub function: FunctionId,
	pub given: Vec<Meaning>,
}

impl Closure {
	/// Whether no parameter leads to something that exists before the run.
	pub fn is_alone(&self) -> bool {
		let mut given = self.given.iter();
		given.all(|name| name.spots.is_empty() && name.closure.is_none())
	}
}

/// The local that holds each value of the modules, or the places that it designates.
pub(super) type Modules = HashMap<ModuleId, Vec<Spot>>;

pub(super) struct Frame<'c, 'a> {
	code: &'c Code<'a>,
	modules: &'c Modules,
	names: Vec<Meaning>,
}

impl<'c, 'a> Frame<'c, 'a> {
	/// The names of a function that the code of an observer runs.
	pub fn new(code: &'c Code<'a>, modules: &'c Modules, mut names: Vec<Meaning>) -> Self {
		names.resize(code.function.locals.len(), Meaning::default());
		Self {
			code,
			modules,
			names,
		}
	}

	/// Those of a function that declares observers: its places exist before their runs. The first
	/// parameters are what the function captured.
	pub fn declaring(
		code: &'c Code<'a>,
		modules: &'c Modules,
		id: FunctionId,
		captured: Vec<Meaning>,
	) -> Self {
		let Function {
			locals,
			parameter_count,
			..
		} = code.function;
		let mut captured = captured.into_iter();
		let names = (0..).map(LocalId).zip(locals).map(|(local, declared)| {
			let is_place = local.index() < *parameter_count
				|| !is_name(declared.ownership, &declared.value_type);
			let mut name = captured.next().unwrap_or_default();
			if name.spots.is_empty() && is_place {
				name.spots.push(Spot::of(id, local));
			}
			name
		});
		Self::new(code, modules, names.collect())
	}

	/// Follows what the statement names.
	pub fn name(&mut self, statement: &Statement, accesses: &[Access]) {
		if let Some((local, part)) = self.code.alias(statement) {
			let spots: Vec<_> = self.spots(&part).collect();
			let known = &mut self.names[local.index()].spots;
			known.extend(spots);
			known.truncate(PLACES);
		}
		let module = match statement {
			Statement::Expose { local, module } => Some((*local, *module)),
			_ => import(statement),
		};
		if let Some((local, module)) = module {
			self.names[local.index()].spots =
				self.modules.get(&module).cloned().unwrap_or_default();
		}
		match statement {
			Statement::Declare {
				local,
				value: Some(Value::Closure(function, captures)),
			} => {
				let given = self.given(captures, accesses);
				let function = *function;
				self.names[local.index()].closure = Some(Rc::new(Closure { function, given }));
			}
			Statement::Declare {
				local,
				value: Some(Value::Use(operand)),
			} => self.names[local.index()].closure = self.closure(operand),
			_ => {}
		}
	}

	pub fn owners(&self, local: LocalId) -> impl Iterator<Item = &Spot> {
		self.names[local.index()].spots.iter()
	}

	pub fn spots(&self, part: &Part) -> impl Iterator<Item = Spot> {
		let mut part = part.clone();
		for step in &mut part.steps {
			if let SourceStep::Item(item) = step
				&& let Some(constant) = self.code.constant(item)
			{
				*item = Operand::Constant(constant);
			}
		}
		self.owners(part.root).map(move |owner| Spot {
			function: owner.function,
			part: owner.part.join(&part),
		})
	}

	pub fn closure(&self, operand: &Operand) -> Option<Rc<Closure>> {
		let place = operand.place().filter(|place| place.path.is_empty())?;
		self.names[place.local.index()].closure.clone()
	}

	/// What the parameters that receive the operands stand for.
	pub fn given(&self, operands: &[Operand], accesses: &[Access]) -> Vec<Meaning> {
		let given = operands.iter().map(|operand| Meaning {
			spots: Vec::new(),
			closure: self.closure(operand),
		});
		let mut given: Vec<_> = given.collect();
		for access in accesses {
			if let Access::Lend(part, Receiver::Parameter(_, position)) = access {
				given[*position].spots.extend(self.spots(part));
			}
		}
		given
	}
}
