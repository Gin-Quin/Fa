//! Closures: what a function takes from the code around it. A function that uses a local function
//! does not receive its closure: it receives the places that this one needs, and builds it again.
//! The arguments of each call then tell what it reads and what it changes.

use fa_checker::checked::{self, Category, Expression, ExpressionKind, ObjectPart, Type};
use fa_ir::{
	Constant, FieldOrigin, FunctionId, Local, LocalId, Operand, Ownership, Place, Statement, Value,
};

use super::ownership::Root;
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
	/// The name of the place in this code, for the checker. A generated function has none.
	known: Option<checked::LocalId>,
	name: &'source str,
	value_type: Type,
	is_changed: bool,
	is_followed: bool,
	is_live: bool,
	/// The function has its own copy of the value.
	is_snapshot: bool,
	/// Observers follow the place.
	is_state: bool,
	/// The owner of the place, when the function can also change it by this other name.
	shared: Option<Root>,
}

impl<'source> Environment<'source> {
	/// That of a function which no code creates.
	pub fn unknown(body: &'source checked::Body) -> Self {
		let none = || Operand::Constant(Constant::None);
		let captures = body.captures();
		let captures = captures.map(|(name, local)| (name, Capture::of(none(), None, local)));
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
	fn of(given: Operand, known: Option<checked::LocalId>, local: &'source checked::Local) -> Self {
		Self {
			given,
			known,
			name: &local.name,
			value_type: local.value_type,
			is_changed: local.is_changed(),
			is_followed: local.is_followed,
			is_live: local.is_live,
			is_snapshot: local.is_snapshot,
			is_state: local.is_state,
			shared: None,
		}
	}

	fn value(given: Operand, value_type: Type) -> Self {
		Self {
			given,
			known: None,
			name: "",
			value_type,
			is_changed: false,
			is_followed: false,
			is_live: false,
			is_snapshot: false,
			is_state: false,
			shared: None,
		}
	}

	/// The name of the place in a function that receives it, when the checker read its code.
	fn known_in(&self, locals: &[checked::Local]) -> Option<checked::LocalId> {
		let known = self.known?;
		let mut locals = (0..).map(checked::LocalId).zip(locals);
		locals.find_map(|(id, local)| (local.names == Some(known)).then_some(id))
	}

	/// The same place among those that a function receives, which gain what this one needs. The
	/// checker knows what the function changes, by any name. A generated one calls all that it uses.
	fn enter(&mut self, received: &mut Vec<Self>, locals: &[checked::Local], is_followed: bool) {
		let known = self.known_in(locals);
		let is_changed = known.map_or(self.is_changed, |known| {
			locals[known.0 as usize].is_changed()
		});
		let position = received.iter().position(|other| other.given == self.given);
		let position = position.unwrap_or_else(|| {
			received.push(Self {
				is_changed,
				..self.clone()
			});
			received.len() - 1
		});
		received[position].is_changed |= is_changed;
		received[position].is_followed |= self.is_followed || is_followed;
		received[position].is_live |= self.is_live;
		self.given = Operand::Place(LocalId(position as u32).into());
		self.known = known;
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

	/// Lends the `state` values to a call: an observer that makes it follows those that the
	/// function reads, and not all that it receives.
	pub(super) fn lend_state(&mut self) {
		let captures = self.values.iter_mut().flat_map(Lent::captures_mut);
		let states = captures.filter(|capture| capture.is_state);
		states.for_each(Capture::follow);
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
		for mut capture in environment.captures {
			let name = names.next();
			let local = match name {
				Some(name) => self.parameter(name),
				None => self.receive(&capture),
			};
			let ownership = match capture.is_changed {
				true => Ownership::Mutable,
				false => Ownership::Borrowed,
			};
			self.lend_from(local, ownership);
			let parameter = &mut self.locals[local.index()];
			parameter.is_followed = capture.is_followed;
			parameter.is_live = capture.is_live && capture.is_followed;
			parameter.is_shared = capture.shared.is_some();
			(self.owners).extend(capture.shared.map(|owner| (local, owner)));
			capture.known = name.or_else(|| capture.known_in(self.source));
			capture.given = Operand::Place(local.into());
			self.received.push(capture);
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
				let built = self.lent.get(local).cloned();
				// A component calls a function of its code where the places are.
				let is_lent = built.is_some() && self.context.types.is_lent(value.value_type);
				let mut lent = built.unwrap_or_else(|| {
					let place = self.bindings[local].clone();
					Lent::Value(Capture::of(Operand::Place(place), Some(*local), source))
				});
				if is_observed || is_lent {
					let mut captures = lent.captures_mut();
					captures.retain(|capture| !self.is_constant(capture));
					captures.into_iter().for_each(Capture::follow);
				}
				lent
			}
			ExpressionKind::Closure(function, captures) => {
				let is_observed = is_observed || self.context.types.is_lent(value.value_type);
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

	/// The function that holds this number never changes it, so a value does for its place, which can
	/// end first.
	fn is_constant(&self, capture: &Capture) -> bool {
		capture.is_snapshot && !self.context.types.may_have_places(capture.value_type)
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
		if function.0 == self.id.0 {
			let values = self.received.iter().cloned().map(Lent::Value);
			return Closure {
				function: self.id,
				value_type,
				values: values.collect(),
			};
		}
		let code = &self.context.functions[function.0 as usize];
		let locals = &code.body.locals;
		let is_lent = self.context.types.is_lent(value_type);
		let mut values = values.into_iter();
		let mut environment = Environment::default();
		for ((name, local), value) in code.body.captures().zip(&mut values) {
			let (given, known) = match value {
				Lent::Value(capture) => (capture.given, capture.known),
				built if local.is_snapshot => (self.build(built, Destination::Temporary), None),
				built => {
					environment.functions.push((name, built));
					continue;
				}
			};
			let capture = Capture::of(given, known, local);
			environment.names.push(name);
			environment.captures.push(capture);
		}
		for (name, function) in &mut environment.functions {
			let is_observed = locals[name.0 as usize].is_followed;
			for capture in function.captures_mut() {
				// The value of a number would be that of the call which declares the observer.
				let is_number = !self.context.types.may_have_places(capture.value_type);
				let is_followed =
					(is_lent || is_observed && is_number) && !self.is_constant(capture);
				capture.enter(&mut environment.captures, locals, is_followed);
			}
		}
		self.share(&mut environment.captures);
		let arguments = code.body.parameters(code.parameter_count).zip(values);
		let arguments = arguments.map(|(local, value)| match value {
			Lent::Value(argument) => {
				let local = &locals[local.0 as usize];
				Lent::Value(Capture::of(argument.given, argument.known, local))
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

	/// Finds the places that the function can change by two names, which its own code can't see. It
	/// receives their owner too.
	fn share(&self, captures: &mut Vec<Capture<'source>>) {
		let owners = captures.iter().map(|capture| {
			let place = capture.given.place().filter(|_| capture.is_changed)?;
			Some(self.owner(place.local))
		});
		let owners: Vec<_> = owners.collect();
		for (position, &owner) in owners.iter().enumerate() {
			let Some(Root::Local(local)) = owner else {
				captures[position].shared = owner;
				continue;
			};
			let whole = Place::from(local);
			let is_whole = |capture: &Capture| capture.given.place() == Some(&whole);
			let names = owners.iter().filter(|other| **other == owner).count();
			if names == 1 || is_whole(&captures[position]) {
				continue;
			}
			let received = captures.iter().position(is_whole);
			let received = received.unwrap_or_else(|| {
				captures.push(self.whole(local));
				captures.len() - 1
			});
			captures[position].shared = Some(Root::Local(LocalId(received as u32)));
		}
	}

	/// The owner of a place, which the function changes by the names of its parts.
	fn whole(&self, local: LocalId) -> Capture<'source> {
		let place = Place::from(local);
		let names = self.bindings.iter().filter(|(_, named)| **named == place);
		let known = names.map(|(name, _)| *name).min();
		Capture {
			known,
			name: known.map_or("", |known| &self.source[known.0 as usize].name),
			is_changed: true,
			..Capture::value(Operand::Place(place), self.notes.locals[local.index()])
		}
	}

	/// The owner of the place that the local names.
	fn owner(&self, local: LocalId) -> Root {
		let owner = self.owners.get(&local).copied();
		owner.unwrap_or(Root::Local(local))
	}

	/// Notes the place that a local of this statement names.
	pub(super) fn follow_owner(&mut self, statement: &Statement) {
		let (local, owner) = match statement {
			Statement::Borrow { local, place, .. }
			| Statement::Resolve {
				local,
				owner: place,
				..
			} => (local, self.owner(place.local)),
			Statement::Declare {
				local,
				value: Some(Value::Module(module)),
			}
			| Statement::Expose { local, module } => (local, Root::Module(*module)),
			_ => return,
		};
		self.owners.insert(*local, owner);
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
