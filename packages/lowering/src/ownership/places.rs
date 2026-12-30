//! A field is independent of its siblings. A collection, in contrast,
//! cannot be left with a hole. Treat a read across an index as keeping the
//! containing collection live. Follow aliases to the place they designate.

use fa_checker::checked::OBSERVER_FIELD;
use fa_ir::{
	Callee, Function, Kind, Local, LocalId, Operand, PathStep, Place, Statement, Type, Value,
};

use super::flow::{Flow, Point};
use super::value;

#[derive(Default)]
pub(super) struct Places {
	aliases: Vec<Option<Place>>,
	pub modules: Vec<bool>,
	/// The values of modules that another code declares.
	received: Vec<LocalId>,
}

impl Places {
	pub fn new(function: &Function, flow: &Flow<'_>) -> Self {
		let mut result = Self {
			aliases: vec![None; function.locals.len()],
			modules: vec![false; function.locals.len()],
			received: Vec::new(),
		};
		for &statement in &flow.steps {
			match statement {
				Statement::Declare {
					local,
					value: Some(Value::Module(_)),
				} => {
					result.modules[local.index()] = true;
					result.received.push(*local);
				}
				Statement::Expose { local, .. } => result.modules[local.index()] = true,
				Statement::Declare {
					local,
					value: Some(Value::Use(Operand::Place(place))),
				} if function.local(*local).ownership == fa_ir::Ownership::View => {
					result.aliases[local.index()] = Some(result.resolve(place));
				}
				Statement::Borrow { local, place, .. }
				| Statement::Resolve {
					local,
					owner: place,
					..
				} => {
					result.aliases[local.index()] = Some(result.resolve(place));
				}
				_ => {}
			}
		}
		result
	}

	pub(super) fn aliases(&self) -> impl Iterator<Item = (LocalId, LocalId)> + '_ {
		self.aliases
			.iter()
			.enumerate()
			.filter_map(|(i, alias)| Some((LocalId(i as u32), alias.as_ref()?.local)))
	}

	/// The place that the local names, when it has none of its own.
	pub(super) fn source(&self, local: LocalId) -> Option<&Place> {
		self.aliases[local.index()].as_ref()
	}

	pub(super) fn is_received(&self, local: LocalId) -> bool {
		self.received.contains(&local)
	}

	pub(super) fn resolve(&self, source: &Place) -> Place {
		let mut place = match &self.aliases[source.local.index()] {
			Some(alias) => {
				let mut place = alias.clone();
				place.path.extend_from_slice(&source.path);
				place
			}
			None => source.clone(),
		};
		whole_collection(&mut place);
		place
	}

	pub fn access(&self, statement: &Statement) -> Access {
		let mut access = Access::default();
		let mut add = |place: &Place| {
			let alias = self.aliases[place.local.index()]
				.as_ref()
				.map(|_| place.local);
			access.reads.push(Read {
				place: self.resolve(place),
				alias,
			});
			for key in place.indices().filter_map(Operand::place) {
				access.reads.push(Read::of(&self.resolve(key)));
			}
		};
		match statement {
			Statement::Declare { local, .. } => access.writes = Some((*local).into()),
			Statement::Assign { place, .. } => {
				let written = self.resolve(place);
				if through_index(place) || self.aliases[place.local.index()].is_some() {
					add(place);
				} else {
					access.writes = Some(written);
				}
			}
			Statement::Borrow { place, .. }
			| Statement::Reborrow { place, .. }
			| Statement::Resolve { owner: place, .. } => add(place),
			Statement::Expose { local, .. } => add(&(*local).into()),
			_ => {}
		}
		if let Some(call) = statement.call()
			&& let Callee::Indirect(local) = call.callee
		{
			add(&local.into());
		}
		for operand in statement.inputs() {
			if let Operand::Gather(parts) = operand {
				for part in parts {
					add(&part.place);
				}
			}
			if let Some(place) = operand.place() {
				add(place);
			}
		}
		if let Some(Value::Select(Some(source))) = value(statement) {
			add(&source.owner);
			add(&source.place);
		}
		reads(statement)
			.into_iter()
			.filter_map(Operand::place)
			.for_each(add);
		access
	}
}

/// What the statement reads besides its inputs.
pub(super) fn reads(statement: &Statement) -> Vec<&Operand> {
	match statement {
		Statement::If { condition, .. } => vec![condition],
		Statement::AssertionFailed(failure) => failure.operands.iter().collect(),
		Statement::Resolve { selection, .. }
		| Statement::Borrow {
			guard: Some(selection),
			..
		}
		| Statement::Reborrow {
			guard: Some(selection),
			..
		} => vec![selection],
		_ => match value(statement) {
			Some(Value::Select(Some(source))) => source.guard.iter().collect(),
			Some(Value::Binary { left, right, .. }) => vec![left, right],
			Some(Value::Unary { operand, .. } | Value::Is(operand, _)) => vec![operand],
			Some(Value::Slice(operands)) => operands.iter().collect(),
			Some(Value::Transform(_, operands)) => operands.iter().collect(),
			_ => Vec::new(),
		},
	}
}

#[derive(Default)]
pub(super) struct Access {
	pub reads: Vec<Read>,
	pub writes: Option<Place>,
	/// What the closures of a call read while it runs, with the point where each one captures it.
	pub captured: Vec<(Place, Point)>,
}

pub(super) struct Read {
	pub place: Place,
	pub alias: Option<LocalId>,
}

impl Read {
	pub fn of(place: &Place) -> Self {
		Self {
			place: place.clone(),
			alias: None,
		}
	}
}

pub(super) fn contains(outer: &Place, inner: &Place) -> bool {
	outer.local == inner.local && inner.path.starts_with(&outer.path)
}

pub(super) fn overlap(a: &Place, b: &Place) -> bool {
	contains(a, b) || contains(b, a)
}

fn field(step: &PathStep) -> bool {
	matches!(step, PathStep::Position(_) | PathStep::Shared { .. })
}

pub(super) fn through_index(place: &Place) -> bool {
	place.path.iter().any(|step| !field(step))
}

pub(super) fn whole_collection(place: &mut Place) {
	if let Some(index) = place.path.iter().position(|step| !field(step)) {
		place.path.truncate(index);
	}
}

/// The IR numbers the locals of a function that have the same name.
pub(crate) fn written_name(local: &Local) -> &str {
	written(&local.name)
}

/// A name without the number that makes it unique.
pub(crate) fn written(name: &str) -> &str {
	name.split_once('.').map_or(name, |(name, _)| name)
}

/// Whether the value stands beside the observer that computes it.
pub(super) fn is_derived(ty: &Type) -> bool {
	let Type::Record(fields) = ty else {
		return false;
	};
	matches!(&fields[..], [_, observer] if observer.name == OBSERVER_FIELD)
}

pub(super) const UNNAMED: &str = "this value";

pub(super) fn name(function: &Function, place: &Place) -> String {
	let local = function.local(place.local);
	if local.is_temporary() {
		return UNNAMED.to_owned();
	}
	let mut name = written_name(local).to_owned();
	let mut is_payload = false;
	let mut is_entry = false;
	let mut ty = &local.value_type;
	for step in &place.path {
		// Nothing in the program names an element of a pool.
		if ty.is_pool() {
			return UNNAMED.to_owned();
		}
		let Some((record, next)) = step.resolve(ty) else {
			break;
		};
		// A narrowed union gives the fields of its payload directly.
		is_payload = matches!(record.kind(), Kind::Tagged(_));
		match step {
			PathStep::Position(_) if is_payload || is_entry || is_derived(ty) => {}
			PathStep::Position(i) => {
				let field = &record.fields[i - record.offset].name;
				// The links of a relation have no name in the program: they belong to their owner.
				if field.rfind('#').is_some_and(|separator| separator > 0) {
					return name;
				}
				if field.parse::<usize>().is_ok() {
					name.push_str(&format!("[{field}]"));
				} else if !field.starts_with('#') {
					name.push_str(&format!(".{field}"));
				}
			}
			PathStep::Index(_) | PathStep::Byte(_) | PathStep::View(_) => name.push_str("[…]"),
			PathStep::Shared { name: field, .. } => name.push_str(&format!(".{field}")),
			_ => {}
		}
		is_entry = matches!(record.kind(), Kind::Map);
		ty = next;
	}
	if is_payload {
		return UNNAMED.to_owned();
	}
	name
}
