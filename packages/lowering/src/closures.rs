//! Closures: what a function takes from the code around it. A function that uses a local function
//! does not receive its closure: it receives the places that this one needs, and builds it again.
//! The arguments of each call then tell what it reads and what it changes.

use fa_checker::checked::{self, Category, Expression, ExpressionKind, ObjectPart, Type};
use fa_ir::{Constant, FieldOrigin, FunctionId, Local, LocalId, Operand, Ownership, Place, Value};

use super::{Builder, Destination};

/// What the code around a function gives it.
#[derive(Default)]
pub(super) struct Environment<'source> {
	/// The places that the function names itself come first.
	names: Vec<checked::LocalId>,
	captures: Vec<Capture<'source>>,
	/// The functions that it builds again from these captures.
	functions: Vec<(checked::LocalId, Lent<'source>)>,
}

/// A value that the code builds each time that it uses it, or the operand that stands for it.
#[derive(Clone)]
pub(super) enum Lent<'source> {
	Value(Capture<'source>),
	Closure(Closure<'source>),
	/// The closures of a generic callback.
	Object(Type, Vec<Self>),
}

#[derive(Clone)]
pub(super) struct Closure<'source> {
	function: FunctionId,
	value_type: Type,
	/// What it captured, then the first arguments of an adapter or of a partial application.
	values: Vec<Lent<'source>>,
}

#[derive(Clone)]
pub(super) struct Capture<'source> {
	/// The place or the value, for the code that builds the closure.
	given: Operand,
	name: &'source str,
	value_type: Type,
	is_changed: bool,
	is_followed: bool,
}

impl<'source> Environment<'source> {
	/// That of a function which no code creates.
	pub fn unknown(body: &'source checked::Body) -> Self {
		let captures = body
			.captures()
			.map(|(name, local)| (name, Capture::of(Operand::Constant(Constant::None), local)));
		let (names, captures) = captures.unzip();
		Self {
			names,
			captures,
			functions: Vec::new(),
		}
	}

	pub fn is_empty(&self) -> bool {
		self.captures.is_empty() && self.functions.is_empty()
	}
}

impl<'source> Capture<'source> {
	fn of(given: Operand, local: &'source checked::Local) -> Self {
		Self {
			given,
			name: &local.name,
			value_type: local.value_type,
			is_changed: local.writes_through || local.is_derived,
			is_followed: local.is_followed,
		}
	}

	fn value(given: Operand, value_type: Type) -> Self {
		Self {
			given,
			name: "",
			value_type,
			is_changed: false,
			is_followed: false,
		}
	}

	/// The same place among those that a function receives, which gain what this one needs.
	fn enter(&mut self, received: &mut Vec<Self>, is_followed: bool) {
		let known = received.iter().position(|other| other.given == self.given);
		let position = known.unwrap_or(received.len());
		if known.is_none() {
			received.push(self.clone());
		}
		received[position].is_changed |= self.is_changed;
		received[position].is_followed |= self.is_followed || is_followed;
		self.given = Operand::Place(LocalId(position as u32).into());
	}

	/// The function reads the place each time that an observer runs it.
	fn follow(&mut self) {
		if let Operand::Place(place) = &self.given {
			self.given = Operand::Borrow(place.clone());
		}
	}

	fn operand(self) -> Operand {
		match self.given {
			Operand::Place(place) if self.is_changed || self.is_followed => Operand::Borrow(place),
			given => given,
		}
	}
}

impl Closure<'_> {
	fn types(&self) -> Vec<Type> {
		self.values.iter().map(Lent::value_type).collect()
	}
}

impl<'source> Lent<'source> {
	fn value_type(&self) -> Type {
		match self {
			Self::Value(capture) => capture.value_type,
			Self::Closure(closure) => closure.value_type,
			Self::Object(ty, _) => *ty,
		}
	}

	fn captures_mut(&mut self) -> Vec<&mut Capture<'source>> {
		match self {
			Self::Value(capture) => vec![capture],
			Self::Closure(Closure { values, .. }) | Self::Object(_, values) => {
				values.iter_mut().flat_map(Self::captures_mut).collect()
			}
		}
	}
}

impl<'source> Builder<'source> {
	/// The code receives what the code around it gives.
	pub(super) fn enter(&mut self, environment: Environment<'source>) {
		let mut names = environment.names.into_iter();
		for capture in environment.captures {
			let local = match names.next() {
				Some(name) => self.parameter(name),
				None => self.receive(&capture),
			};
			let ownership = match capture.is_changed {
				true => Ownership::Mutable,
				false => Ownership::Borrowed,
			};
			self.lend_from(local, ownership);
			self.locals[local.index()].is_followed = capture.is_followed;
		}
		self.lent.extend(environment.functions);
	}

	/// A place that only the functions built here need.
	fn receive(&mut self, capture: &Capture<'source>) -> LocalId {
		let local = LocalId(self.locals.len() as u32);
		let name = self.unique(capture.name);
		self.notes.local(local, capture.value_type, false, false);
		let value_type = self.storage_type(capture.value_type);
		self.locals
			.push(Local::new(name, Ownership::Owned, value_type));
		local
	}

	/// The value of a name or of an expression that a closure captures.
	pub(super) fn lend(&mut self, value: &Expression, is_observed: bool) -> Lent<'source> {
		match &value.kind {
			ExpressionKind::Local(local) => {
				let source = &self.source[local.0 as usize];
				let mut lent = self.lent.get(local).cloned().unwrap_or_else(|| {
					let place = self.bindings[local].clone();
					Lent::Value(Capture::of(Operand::Place(place), source))
				});
				if is_observed {
					lent.captures_mut().into_iter().for_each(Capture::follow);
				}
				lent
			}
			ExpressionKind::Closure(function, captures) => {
				let values = self.first_values(*function, captures, is_observed);
				Lent::Closure(self.closure(*function, values, value.value_type))
			}
			ExpressionKind::Object(parts) if value.is_lent_closure() => {
				let mut parts: Vec<_> = (parts.iter())
					.map(|part| match part {
						ObjectPart::Value(position, part) => {
							(*position, self.lend(part, is_observed))
						}
						_ => unreachable!("a generic callback gives each closure"),
					})
					.collect();
				parts.sort_by_key(|(position, _)| *position);
				let parts = parts.into_iter().map(|(_, part)| part);
				Lent::Object(value.value_type, parts.collect())
			}
			ExpressionKind::Copy(source) if is_observed => Lent::Value(self.snapshot(source)),
			_ => Lent::Value(Capture::value(self.operand(value), value.value_type)),
		}
	}

	/// The code of an observer. That of a derived value also receives the place that keeps it.
	pub(super) fn observer(&mut self, code: &Expression, kept: Option<Place>) -> Operand {
		let ExpressionKind::Closure(function, captures) = &code.kind else {
			unreachable!("the checker gives an observer its own function")
		};
		let mut values = self.first_values(*function, captures, true);
		let kept = kept.map(|place| Capture::value(Operand::Borrow(place), code.value_type));
		values.extend(kept.map(Lent::Value));
		let closure = self.closure(*function, values, code.value_type);
		self.build(Lent::Closure(closure), Destination::Temporary)
	}

	/// A copy that an observer keeps, which never changes.
	fn snapshot(&mut self, source: &Expression) -> Capture<'source> {
		let ty = source.value_type;
		let given = match self.operand(source) {
			Operand::Place(place) if self.context.types.ownership(ty) != Category::Ordinary => {
				Operand::Copy(place)
			}
			value => value,
		};
		Capture::value(given, ty)
	}

	/// What the code gives to a function that it creates.
	fn first_values(
		&mut self,
		function: checked::FunctionId,
		captures: &[Expression],
		is_observed: bool,
	) -> Vec<Lent<'source>> {
		let inputs = self.context.functions[function.0 as usize].inputs();
		let values = inputs.zip(captures).map(|(input, value)| match value.kind {
			ExpressionKind::Local(local)
				if self.source[local.0 as usize].is_derived && !input.is_derived =>
			{
				Lent::Value(Capture::value(self.operand(value), value.value_type))
			}
			_ => self.lend(value, is_observed),
		});
		values.collect()
	}

	/// The closure of a function, given its first values.
	fn closure(
		&mut self,
		function: checked::FunctionId,
		values: Vec<Lent<'source>>,
		value_type: Type,
	) -> Closure<'source> {
		let code = &self.context.functions[function.0 as usize];
		let mut values = values.into_iter();
		let mut environment = Environment::default();
		for ((name, local), value) in code.body.captures().zip(&mut values) {
			let given = match value {
				Lent::Value(capture) => capture.given,
				built if local.is_snapshot => self.build(built, Destination::Temporary),
				built => {
					environment.functions.push((name, built));
					continue;
				}
			};
			environment.names.push(name);
			environment.captures.push(Capture::of(given, local));
		}
		for (name, function) in &mut environment.functions {
			let is_observed = code.body.locals[name.0 as usize].is_followed;
			for capture in function.captures_mut() {
				// The value of a number would be that of the call which declares the observer.
				let is_number = !self.context.types.may_have_places(capture.value_type);
				capture.enter(&mut environment.captures, is_observed && is_number);
			}
		}
		let arguments = code.body.parameters(code.parameter_count).zip(values);
		let arguments = arguments.map(|(local, value)| match value {
			Lent::Value(argument) => {
				let local = &code.body.locals[local.0 as usize];
				Lent::Value(Capture::of(argument.given, local))
			}
			built => built,
		});
		let captures = environment.captures.iter().cloned().map(Lent::Value);
		let values = captures.chain(arguments).collect();
		let function = FunctionId(function.0);
		if !environment.is_empty() {
			self.environments.push((function, environment));
		}
		Closure {
			function,
			value_type,
			values,
		}
	}

	pub(super) fn build(&mut self, lent: Lent<'source>, destination: Destination) -> Operand {
		let value_type = lent.value_type();
		let inputs = match &lent {
			Lent::Value(_) => Vec::new(),
			Lent::Closure(closure) => closure.types(),
			Lent::Object(_, parts) => parts.iter().map(Lent::value_type).collect(),
		};
		let previous = self.notes.enter_captures(inputs);
		let value = match lent {
			Lent::Value(capture) => Value::Use(capture.given),
			Lent::Closure(closure) => {
				let values = closure.values.into_iter().map(|value| match value {
					Lent::Value(capture) => self.named_capture(capture),
					built => self.build(built, Destination::Temporary),
				});
				Value::Closure(closure.function, values.collect())
			}
			Lent::Object(_, parts) => {
				let parts = parts.into_iter();
				let parts = parts.map(|part| self.build(part, Destination::Temporary));
				Value::Record(parts.map(|part| (part, FieldOrigin::Written)).collect())
			}
		};
		let built = self.write(destination, value_type, value);
		self.notes.leave(previous);
		built
	}

	/// An item of a loop is a place inside its collection. The closure needs a name for it, to read
	/// and change it when it runs.
	fn named_capture(&mut self, capture: Capture<'source>) -> Operand {
		let ty = capture.value_type;
		let mut operand = capture.operand();
		if let Operand::Place(place) | Operand::Borrow(place) = &mut operand
			&& !place.path.is_empty()
		{
			let named = std::mem::replace(place, LocalId(0).into());
			*place = (self.borrow_at(Destination::Temporary, ty, named, None)).into();
		}
		operand
	}

	/// The arguments of a call or of a task that runs the closure, which nothing else holds.
	pub(super) fn enter_call(
		&mut self,
		closure: Closure<'source>,
		arguments: Vec<Operand>,
	) -> (FunctionId, Vec<Operand>) {
		self.notes.capture(closure.types());
		let values = closure.values.into_iter().map(|value| match value {
			Lent::Value(capture) => capture.operand(),
			built => self.build(built, Destination::Temporary),
		});
		(closure.function, values.chain(arguments).collect())
	}
}
