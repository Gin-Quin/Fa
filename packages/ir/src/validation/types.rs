use rustc_hash::FxHashSet as HashSet;

use super::{Rule, Validator};
use crate::*;

/// Only a call can borrow an operand for the duration of the operation.
/// A capture or a constructor keeps the supplied value.
#[derive(Clone, Copy)]
enum Input {
	Parameter,
	Capture,
	Field,
}

impl Validator<'_, '_> {
	pub(super) fn operand(&mut self, operand: &Operand) -> Option<Type> {
		match operand {
			Operand::Constant(constant) => {
				if let Constant::Integer(value) = constant
					&& !Range::INT128.contains(*value)
					&& !Range::UINT128.contains(*value)
				{
					self.report(
						Rule::ValidRange,
						format!("integer constant {value} is beyond 128 bits"),
					);
				}
				Some(constant.value_type())
			}
			Operand::Place(place) => self.place(place, false),
			Operand::Gather(_) => {
				self.report(Rule::Ownership, "gather is a borrowed argument");
				None
			}
			Operand::Forward(place)
			| Operand::Copy(place)
			| Operand::Borrow(place)
			| Operand::Move(place) => {
				self.report(Rule::Ownership, "expected a plain read");
				self.place(place, false)
			}
		}
	}

	pub(super) fn return_value(&mut self, value: Option<&Operand>) {
		let function = self.function;
		let result = &function.result;
		let valid = match value {
			None => *result == Type::Void,
			Some(operand) => {
				let given = self.stored(operand);
				self.check_handle(operand, given.as_ref(), result);
				result.has_values() && given.is_none_or(|given| fits(result, &given, Some(operand)))
			}
		};
		if !valid {
			self.report(
				Rule::ReturnValue,
				format!("return does not match result type {result}"),
			);
		}
		self.check_lent();
	}

	/// The result type of the callee, whatever it is.
	pub(super) fn call(&mut self, call: &Call, as_value: bool) -> Option<Type> {
		let result = self.call_result(call, as_value);
		if self.is_async(call) {
			self.check_lent();
		}
		result
	}

	fn call_result(&mut self, call: &Call, as_value: bool) -> Option<Type> {
		self.waits(call);
		let result = match call.callee {
			Callee::Builtin(method) if method.changes_first_argument() => {
				self.array_call(method, call)?
			}
			Callee::Builtin(method) if method.observes() => {
				self.observer_call(method, &call.arguments);
				Type::Void
			}
			Callee::Builtin(Builtin::WorkerRead) => self.worker_read(&call.arguments)?,
			Callee::Builtin(method)
				if !matches!(method, Builtin::ConsoleLog | Builtin::ConsoleError) =>
			{
				self.task_call(method, &call.arguments)?
			}
			Callee::Builtin(_) => {
				for argument in &call.arguments {
					if self
						.operand(argument)
						.is_some_and(|given| !given.has_values())
					{
						self.report(Rule::CallArguments, "invalid console argument");
					}
				}
				Type::Void
			}
			Callee::Indirect(local) => {
				let value_type = self.place(&local.into(), false);
				let Some(Type::Function(signature)) = value_type else {
					if value_type.is_some() {
						self.report(Rule::KnownCallee, "an indirect call requires a function");
					}
					self.check_operands(&call.arguments);
					return None;
				};
				self.check_contract(
					&call.arguments,
					signature.parameters.iter().map(|p| p.ownership),
				);
				self.arguments(
					&call.arguments,
					signature
						.parameters
						.iter()
						.map(|parameter| ("parameter", &parameter.value_type)),
					Input::Parameter,
				);
				if let Some(errors) = &signature.errors {
					self.failure(errors, None);
				}
				signature.result
			}
			Callee::Function(identifier) => {
				let Some(function) = self.program.functions.get(identifier.index()) else {
					self.report(
						Rule::KnownCallee,
						format!("missing function {}", identifier.0),
					);
					self.check_operands(&call.arguments);
					return None;
				};
				if let Some(parameters) = function.locals.get(..function.parameter_count) {
					self.check_contract(&call.arguments, parameters.iter().map(|p| p.ownership));
					self.arguments(
						&call.arguments,
						parameters
							.iter()
							.map(|parameter| (parameter.name.as_str(), &parameter.value_type)),
						Input::Parameter,
					);
				} else {
					self.check_operands(&call.arguments);
				}
				if let Some(errors) = &function.errors {
					self.failure(errors, None);
				}
				function.result.clone()
			}
		};
		if as_value && !result.has_values() {
			self.report(Rule::CallResult, format!("a {result} call has no value"));
		} else if !as_value && result.has_values() {
			self.report(Rule::CallResult, "a call result must be used");
		}
		Some(result)
	}

	/// Only an async function can wait. The others keep the thread until the call ends.
	fn waits(&mut self, call: &Call) {
		let is_async = self.is_async(call);
		if call.blocks {
			let is_other = matches!(call.callee, Callee::Builtin(builtin)
				if !matches!(builtin, Builtin::Sleep | Builtin::TaskWait));
			if !is_async || is_other {
				self.report(Rule::ValidWait, "a blocking call needs a callee that waits");
			}
		} else if is_async && !self.function.is_async {
			self.report(
				Rule::ValidWait,
				"only an async function makes a call that waits",
			);
		}
	}

	fn is_async(&self, call: &Call) -> bool {
		match call.callee {
			Callee::Builtin(builtin) => builtin.is_async(),
			Callee::Function(id) => {
				(self.program.functions.get(id.index())).is_some_and(|function| function.is_async)
			}
			Callee::Indirect(local) => {
				let local = self.function.locals.get(local.index());
				matches!(local.map(|local| &local.value_type), Some(Type::Function(f)) if f.is_async)
			}
		}
	}

	/// The rounds of a parallel loop leave it by its own end or by an error, and never wait.
	pub(super) fn parallel(&mut self, parallel: &Parallel, label: Label, body: &Block) {
		let types = parallel.inputs().map(|local| {
			let local = Operand::Place(local.into());
			self.operand(&local)
		});
		let types: Vec<_> = types.collect();
		let is_whole = matches!(
			types[0],
			Some(Type::Integer(Range::INT53 | Range::NATIVE_INTEGER))
		);
		if !is_whole || types.iter().any(|ty| *ty != types[0]) {
			let message = "a parallel loop counts with the ordinary integers of the target";
			self.report(Rule::ValidParallel, message);
		}
		let mut labels = HashSet::from_iter([label]);
		labels.extend(
			body.all_statements()
				.filter_map(|statement| match statement {
					Statement::Loop { label, .. } => Some(*label),
					_ => None,
				}),
		);
		let leaves = body.all_statements().any(|statement| match statement {
			Statement::Break(label) | Statement::Continue(label) => !labels.contains(label),
			Statement::Return(_) | Statement::Start(_) => true,
			_ => {
				let waits = |call: &Call| !call.blocks && self.is_async(call);
				statement.start().is_some() || statement.call().is_some_and(waits)
			}
		});
		if leaves {
			let message =
				"a round of a parallel loop returns, jumps outside, waits or starts a task";
			self.report(Rule::ValidParallel, message);
		}
	}

	/// An operation on tasks, whose handle never moves, or on the time.
	fn task_call(&mut self, method: Builtin, arguments: &[Operand]) -> Option<Type> {
		use Builtin::*;
		let position = Type::Integer(Range::INT53);
		let (expected, result) = match method {
			TaskYield | TaskTurn => (None, Type::Void),
			TaskTicket => (None, position),
			TaskIsClosing => (None, Type::Boolean),
			TaskIsCancelled => (Some("a task"), Type::Boolean),
			TaskWait | TaskBegin | TaskCancel | TaskResult => (Some("a task"), Type::Void),
			TaskFirst | TaskFirstFailed => (Some("an array of tasks"), position),
			_ => (Some("an integer"), Type::Void),
		};
		if arguments.len() != usize::from(expected.is_some()) {
			self.check_operands(arguments);
			self.report(
				Rule::CallArguments,
				format!("wrong number of arguments for {method}"),
			);
			return None;
		}
		let Some((argument, expected)) = arguments.first().zip(expected) else {
			return Some(result);
		};
		let given = self.operand(argument)?;
		let fits = match (method, &given, argument) {
			(Sleep | TaskPark | TaskWake, _, _) => integer(&given),
			(TaskFirst | TaskFirstFailed, Type::Array(item, _), Operand::Place(_)) => {
				!given.is_pool() && matches!(**item, Type::Task(_))
			}
			(TaskFirst | TaskFirstFailed, ..) => false,
			(_, Type::Task(_), Operand::Place(_)) => true,
			_ => false,
		};
		if !fits {
			self.report(
				Rule::CallArguments,
				format!("{method} requires {expected}, found {given}"),
			);
			return None;
		}
		match given {
			Type::Task(task) if method == TaskResult => {
				if let Some(errors) = &task.errors {
					self.failure(errors, None);
				}
				Some(task.result)
			}
			_ => Some(result),
		}
	}

	/// A worker, then the name of a field that it shows.
	fn worker_read(&mut self, arguments: &[Operand]) -> Option<Type> {
		let worker = self.operand(arguments.first()?)?;
		if let (Type::Cell(cell), [_, Operand::Constant(Constant::String(name))]) =
			(&worker, arguments)
			&& let Some((_, field)) = cell.shown().find(|(_, field)| field.name == *name)
		{
			return Some(field.value_type.clone());
		}
		let message = "worker.read requires a worker and a field that it shows";
		self.report(Rule::CallArguments, message);
		None
	}

	/// An operation on an observer, which keeps the closure that it receives.
	fn observer_call(&mut self, method: Builtin, arguments: &[Operand]) {
		let closure = |result| {
			Type::Function(Box::new(FunctionType {
				parameters: Vec::new(),
				result,
				errors: None,
				is_async: false,
			}))
		};
		let expected = match method {
			Builtin::ObserverWatch => Some(closure(Type::union([closure(Type::Void), Type::None]))),
			Builtin::ObserverDerive => Some(closure(Type::Boolean)),
			_ => None,
		};
		let valid = match (arguments, &expected) {
			([Operand::Place(observer)], None) => self
				.place(observer, false)
				.is_none_or(|ty| ty == Type::Observer),
			([Operand::Place(observer), code @ Operand::Move(_)], Some(expected)) => {
				let observer = self.place(observer, false);
				let code = self.stored(code);
				observer.is_none_or(|ty| ty == Type::Observer)
					&& code.is_none_or(|given| given == *expected)
			}
			_ => {
				self.check_operands(arguments);
				false
			}
		};
		if !valid {
			let code = expected.map_or(String::new(), |code| format!(" and a moved {code}"));
			self.report(
				Rule::CallArguments,
				format!("{method} requires the place of an observer{code}"),
			);
		}
	}

	/// The type of the place, which holds a source or none.
	pub(super) fn source(&mut self, path: &SourcePath) -> Option<Type> {
		for item in path.operands() {
			let given = self.operand(item);
			if given.is_some_and(|given| !integer(&given) && given != Type::String) {
				self.report(
					Rule::OperandTypes,
					"an item of a source is an integer or a string",
				);
			}
		}
		self.source_place(&path.source)
	}

	fn source_place(&mut self, place: &Place) -> Option<Type> {
		let given = self.place(place, false)?;
		if given != Type::Source && !given.is_optional_of(&Type::Source) {
			self.report(
				Rule::OperandTypes,
				format!("expected a source, found {given}"),
			);
			return None;
		}
		Some(given)
	}

	/// The task of a call: its arguments follow the contract of the function, for as long as the
	/// task runs.
	pub(super) fn start(&mut self, start: &Start) -> Option<Type> {
		let Some(function) = self.program.functions.get(start.function.index()) else {
			let message = format!("missing function {}", start.function.0);
			self.report(Rule::KnownCallee, message);
			self.check_operands(&start.arguments);
			return None;
		};
		if (start.arguments.iter())
			.any(|argument| matches!(argument, Operand::Forward(_) | Operand::Gather(_)))
		{
			self.report(
				Rule::CallArguments,
				"a task cannot receive a gathered or forwarded argument",
			);
			return None;
		}
		let parameters = function.locals.get(..function.parameter_count)?;
		self.check_contract(&start.arguments, parameters.iter().map(|p| p.ownership));
		self.arguments(
			&start.arguments,
			parameters
				.iter()
				.map(|parameter| (parameter.name.as_str(), &parameter.value_type)),
			Input::Parameter,
		);
		if let Some(destructor) = start.destructor {
			self.destructor(&function.result, destructor);
		}
		let is_given = |parameter: &Local| {
			!parameter.is_followed
				&& (parameter.ownership == Ownership::Owned || parameter.value_type.is_scalar())
		};
		let worker = parameters
			.first()
			.and_then(|first| first.value_type.worker());
		if start.is_action && (worker.is_none() || !parameters.iter().all(is_given)) {
			let message = "an action receives its worker, then values of its own";
			self.report(Rule::CallArguments, message);
		}
		Some(Type::Task(Box::new(TaskType {
			result: function.result.clone(),
			errors: function.errors.clone(),
		})))
	}

	pub(super) fn index(&mut self, operand: &Operand, rule: Rule) {
		if self.operand(operand).is_some_and(|given| !integer(&given)) {
			self.report(rule, "index requires an integer");
		}
	}

	fn array_call(&mut self, method: Builtin, call: &Call) -> Option<Type> {
		use Builtin::*;
		let Some(change) = call.array_change() else {
			self.check_operands(&call.arguments);
			self.report(
				Rule::CallArguments,
				format!("expected an array place and the arguments of {method}"),
			);
			return None;
		};
		self.write_through(change.place);
		if self.owners.is_part(change.place) {
			self.report(Rule::Ownership, format!("a view cannot receive {method}"));
		}
		let array = self.place(change.place, false);
		for index in change.indices {
			self.index(index, Rule::CallArguments);
		}
		let table = matches!(method, TablePut | TableTake);
		let Some((shape, item)) = array
			.as_ref()
			.and_then(Type::sequence)
			.filter(|(shape, _)| shape.value_type.key().is_some() == table)
		else {
			if let Some(value) = change.value {
				self.operand(value);
			}
			if array.is_some() {
				self.report(
					Rule::CallArguments,
					format!(
						"{method} requires {} place",
						if table { "a table" } else { "an array" }
					),
				);
			}
			return None;
		};
		let refused = match shape.value_type {
			Type::Array(..) if method == ArrayAppend => None,
			Type::Array(_, ArrayStorage::Growing) if method != ArrayPush => {
				Some("would move or remove the items of a growing array")
			}
			Type::Array(_, storage) if storage.is_pool() => {
				(!matches!(method, PoolAdd | ArrayDelete | ArrayTake)).then_some("needs an array")
			}
			_ => (method == PoolAdd).then_some("needs a pool"),
		};
		if let Some(reason) = refused {
			self.report(Rule::CallArguments, format!("{method} {reason}"));
		}
		if method == ArraySort
			&& !matches!(
				item,
				Type::String | Type::Float32 | Type::Float64 | Type::Percentage | Type::BigInt
			)
			&& !item.alternatives().iter().all(integer)
		{
			self.report(
				Rule::CallArguments,
				format!("{method} requires ordered items, got {item}"),
			);
		}
		if let Some(value) = change.value {
			let mut given = self.stored(value);
			if method == ArrayAppend {
				// The engines read the source while the receiver grows.
				let is_other = |source: &Place| {
					let [read, changed] = [source, change.place].map(|place| &place.path);
					source.local != change.place.local
						|| !read.starts_with(changed) && !changed.starts_with(read)
				};
				let source = given
					.as_ref()
					.filter(|_| value.place().is_some_and(is_other));
				let Some((_, given_item)) = source.and_then(Type::collection) else {
					let message = format!("{method} adds the items of another collection");
					self.report(Rule::CallArguments, message);
					return None;
				};
				given = Some(given_item.clone());
			}
			self.argument(
				value,
				given,
				Some(("item", item)),
				false,
				Rule::CallArguments,
			);
		}
		Some(match method {
			ArrayPop if !item.has_none() => Type::union([item.clone(), Type::None]),
			TablePut => Type::Boolean,
			PoolAdd => Type::Integer(Range::new(0, 1_i64 << 48)),
			TableTake | ArrayTake | ArrayPop => item.clone(),
			_ => Type::Void,
		})
	}

	/// An error goes, as a store does, to the error of the innermost handler around the statement,
	/// else out of the function.
	pub(super) fn failure(&mut self, given: &Type, operand: Option<&Operand>) {
		let function = self.function;
		self.flow.failure();
		if self.flow.handler().is_none() {
			self.check_lent();
		}
		let destination = match self.flow.handler() {
			Some(error) => match function.locals.get(error.index()) {
				Some(local) => Some(&local.value_type),
				// Reported where the handler declares it.
				None => return,
			},
			None => function.errors.as_ref(),
		};
		match destination {
			None => self.report(
				Rule::ErrorTypes,
				format!("nothing receives the error {given}"),
			),
			Some(expected) if !fits(expected, given, operand) => self.report(
				Rule::ErrorTypes,
				format!("{expected} does not accept the error {given}"),
			),
			Some(_) => {}
		}
	}

	fn check_operands(&mut self, operands: &[Operand]) {
		for operand in operands {
			self.operand(operand);
		}
	}

	fn arguments<'a>(
		&mut self,
		arguments: &[Operand],
		mut expected: impl ExactSizeIterator<Item = (&'a str, &'a Type)>,
		input: Input,
	) {
		let rule = match input {
			Input::Parameter | Input::Capture => Rule::CallArguments,
			Input::Field => Rule::ResultType,
		};
		if expected.len() != arguments.len() {
			self.report(
				rule,
				format!(
					"expected {} arguments, found {}",
					expected.len(),
					arguments.len()
				),
			);
		}
		for argument in arguments {
			if let (Input::Parameter, Operand::Gather(parts)) = (input, argument) {
				let Some((_, item)) = expected.next().and_then(|(_, ty)| ty.array()) else {
					self.report(rule, "gather requires an array parameter");
					continue;
				};
				for part in parts {
					if let Some(ty) = self.place(&part.place, false) {
						let given = if part.spread {
							ty.sequence().map(|(_, item)| item)
						} else {
							Some(&ty)
						};
						if !given.is_some_and(|ty| item.accepts(ty)) {
							self.report(rule, "incompatible variadic argument");
						}
					}
				}
				continue;
			}
			let given = match (input, argument) {
				// An aggregate evaluates all its fields before taking
				// ownership of any of them.
				(Input::Field, Operand::Move(place)) => self.place(place, false),
				(Input::Parameter, Operand::Forward(place)) => {
					let mut given = self.place(place, false);
					if let Some(Type::Function(signature)) = &mut given
						&& let Some(errors) = signature.errors.take()
					{
						self.failure(&errors, None);
					} else {
						self.report(
							Rule::CallArguments,
							"only a throwing callback can forward errors",
						);
					}
					given
				}
				(Input::Parameter, Operand::Place(place) | Operand::Borrow(place)) => {
					self.place(place, false)
				}
				// A closure can borrow an owner that lost a field. The ownership pass has checked
				// that it reads the others only.
				(Input::Capture, Operand::Borrow(place)) => self.check_place(place, false, true),
				_ => self.stored(argument),
			};
			let is_lent = match argument {
				Operand::Place(_) => matches!(input, Input::Parameter),
				Operand::Borrow(_) => true,
				_ => false,
			};
			self.argument(argument, given, expected.next(), is_lent, rule);
		}
		if matches!(input, Input::Field) {
			for argument in arguments {
				if let Operand::Move(_) = argument {
					// Recheck availability to reject overlapping transfers.
					self.stored(argument);
				}
			}
		}
	}

	fn argument(
		&mut self,
		argument: &Operand,
		given: Option<Type>,
		expected: Option<(&str, &Type)>,
		is_lent: bool,
		rule: Rule,
	) {
		if let Some((_, value_type)) = expected
			&& !is_lent
		{
			self.check_handle(argument, given.as_ref(), value_type);
		}
		if let (Some(given), Some((name, value_type))) = (given, expected)
			&& (!fits(value_type, &given, Some(argument))
				|| (is_lent && !value_type.accepts_loan(&given)))
		{
			self.report(
				rule,
				format!("argument for {name} requires {value_type}, found {given}"),
			);
		}
	}

	fn string_operation(&mut self, operation: StringOperation, operands: &[Operand]) {
		use StringOperation::*;
		let arity = match operation {
			Replace | ReplaceAll | PadStart | PadEnd => 3,
			Repeat | Split | Join => 2,
			_ => 1,
		};
		if operands.len() != arity {
			self.check_operands(operands);
			self.report(
				Rule::OperandTypes,
				format!("{operation} requires {arity} operands"),
			);
			return;
		}
		for (position, operand) in operands.iter().enumerate() {
			let Some(given) = self.operand(operand) else {
				continue;
			};
			let valid = match (operation, position) {
				(Join, 0) => {
					!given.is_pool()
						&& matches!(&given, Type::Array(item, _) if **item == Type::String)
				}
				(Repeat | PadStart | PadEnd, 1) => integer(&given),
				_ => given == Type::String,
			};
			if !valid {
				self.report(
					Rule::OperandTypes,
					format!("invalid {given} operand for {operation}"),
				);
			}
		}
	}

	fn closure(&mut self, id: FunctionId, captures: &[Operand]) -> Option<Type> {
		let Some(function) = self.program.functions.get(id.index()) else {
			self.report(Rule::KnownCallee, format!("missing function {}", id.0));
			self.check_operands(captures);
			return None;
		};
		let parameters = function.locals.get(..function.parameter_count)?;
		for (parameter, capture) in parameters.iter().zip(captures) {
			match (parameter.ownership, capture) {
				(Ownership::Borrowed, Operand::Borrow(place)) if place.path.is_empty() => {}
				(Ownership::Mutable, Operand::Borrow(place)) if place.path.is_empty() => {
					self.write_through(place)
				}
				(Ownership::Mutable, _) | (Ownership::Owned, _) | (_, Operand::Borrow(_)) => self
					.report(
						Rule::Ownership,
						"a mutable capture borrows a named slot and a stored capture provides a value",
					),
				_ => {}
			}
		}
		self.arguments(
			captures,
			parameters
				.iter()
				.take(captures.len())
				.map(|local| (local.name.as_str(), &local.value_type)),
			Input::Capture,
		);
		let parameters = parameters
			.get(captures.len()..)?
			.iter()
			.map(Parameter::from)
			.collect();
		Some(Type::Function(Box::new(FunctionType {
			parameters,
			result: function.result.clone(),
			errors: function.errors.clone(),
			is_async: function.is_async,
		})))
	}

	pub(super) fn module_type(&mut self, id: ModuleId) -> Option<Type> {
		let ty = self.program.modules.get(id.index()).cloned();
		if ty.is_none() {
			self.report(Rule::KnownModule, format!("unknown module value {}", id.0));
		}
		ty
	}

	pub(super) fn value(&mut self, value: &Value, target: Option<Type>) {
		let result = match value {
			Value::Is(operand, member) => {
				self.written_type(member);
				if let Some(given) = self.operand(operand)
					&& !matches!(&given, Type::Union(types) if types.contains(member))
				{
					self.report(
						Rule::OperandTypes,
						format!("{member} is not an alternative of {given}"),
					);
				}
				Some(Type::Boolean)
			}
			Value::Array(_) | Value::Record(_) | Value::Tag(..) => {
				if let Value::Record(fields) = value {
					for (index, operand) in fields.values.iter().enumerate() {
						if fields.origin(index) != FieldOrigin::Spread {
							continue;
						}
						let step = operand.place().and_then(|place| place.path.last());
						if !matches!(step, Some(PathStep::Position(_) | PathStep::Shared { .. })) {
							self.report(Rule::OperandTypes, "a spread reads a field");
						}
					}
				}
				if let Some((record, arguments)) =
					target.as_ref().and_then(|target| value.constructor(target))
				{
					self.arguments(arguments, record.slots(arguments.len()), Input::Field);
				} else {
					if target.is_some() {
						self.report(Rule::ResultType, "constructor does not match destination");
					}
					match value {
						Value::Tag(_, data) => self.check_operands(data.as_slice()),
						Value::Array(arguments) => self.check_operands(arguments),
						Value::Record(fields) => self.check_operands(&fields.values),
						_ => unreachable!(),
					}
				}
				return;
			}
			Value::Select(source) => {
				self.select(source.as_deref(), target.as_ref());
				return;
			}
			Value::Arguments => Some(Type::dynamic_array(Type::String)),
			Value::Module(id) => self.module_type(*id),
			Value::Closure(id, captures) => self.closure(*id, captures),
			Value::Use(operand) => {
				let given = self.stored(operand);
				if let Some(target) = &target {
					self.check_handle(operand, given.as_ref(), target);
				}
				if let Some(given) = given.as_ref().filter(|given| !given.has_values()) {
					self.report(Rule::OperandTypes, format!("cannot use a {given} operand"));
				}
				given
			}
			Value::Transform(operation, operands) => {
				self.string_operation(*operation, operands);
				Some(operation.result())
			}
			Value::Slice(operands) => {
				let [sequence, start, end] = operands.as_ref();
				let given = self.operand(sequence).map(|ty| ty.unfold().clone());
				self.index(start, Rule::OperandTypes);
				self.index(end, Rule::OperandTypes);
				match given {
					None => None,
					Some(Type::Array(..) | Type::Bytes | Type::String)
						if !given.as_ref().is_some_and(Type::is_pool) =>
					{
						given
					}
					Some(_) => {
						self.report(
							Rule::OperandTypes,
							"slice requires an array, bytes or a string",
						);
						None
					}
				}
			}
			Value::Call(call) => self.call(call, true).filter(|result| result.has_values()),
			Value::Start(start) => self.start(start),
			Value::Observer => Some(Type::Observer),
			Value::Source(None) => Some(Type::Source),
			Value::Source(Some(path)) => self.source(path),
			Value::SourceAmong(places) => {
				for place in places {
					self.source_place(place);
				}
				Some(Type::Source)
			}
			Value::Unary {
				operator,
				operand,
				overflow,
			} => {
				let result = self.unary(*operator, operand, target.as_ref());
				self.operation(result, overflow, target.as_ref())
			}
			Value::Binary {
				operator,
				left,
				right,
				overflow,
			} => {
				let result = self.binary(*operator, left, right, target.as_ref());
				self.operation(result, overflow, target.as_ref())
			}
		};
		let operand = match value {
			Value::Use(operand) => Some(operand),
			_ => None,
		};
		if let (Some(target), Some(result)) = (target, result)
			&& !fits(&target, &result, operand)
		{
			self.report(
				Rule::ResultType,
				format!("cannot store {result} in {target}"),
			);
		}
	}

	/// The type of each operand, a float constant read as a value of the float type the operation
	/// computes in when it is one, as an integer constant is a value of any range that holds it.
	/// That type is the float of a place the operation reads, else the float of its destination.
	fn float_operands<const COUNT: usize>(
		&mut self,
		operands: [&Operand; COUNT],
		target: Option<&Type>,
	) -> [Option<Type>; COUNT] {
		let function = self.function;
		let float = (operands.iter())
			.find_map(|operand| operand.place()?.value_type(function).and_then(Type::float))
			.or_else(|| target.and_then(Type::float));
		operands.map(|operand| match (self.operand(operand), operand) {
			(_, Operand::Constant(Constant::Float64(value)))
				if float == Some(&Type::Float32) && value.is_binary32() =>
			{
				Some(Type::Float32)
			}
			(given, _) => given,
		})
	}

	fn unary(
		&mut self,
		operator: UnaryOperator,
		operand: &Operand,
		target: Option<&Type>,
	) -> Output {
		let [given] = self.float_operands([operand], target);
		let given = given.as_ref();
		let (valid, output) = match operator {
			UnaryOperator::Negate if let Some(float) = given.filter(|given| given.is_float()) => {
				(true, Output::Float(float.clone()))
			}
			UnaryOperator::Negate if given == Some(&Type::BigInt) => {
				(true, Output::Exact(Type::BigInt))
			}
			UnaryOperator::Negate | UnaryOperator::FloatFunction(FloatFunction::Absolute)
				if given == Some(&Type::Percentage) =>
			{
				(true, Output::Exact(Type::Percentage))
			}
			UnaryOperator::Negate => (given.is_none_or(integer), Output::IntegerArithmetic),
			UnaryOperator::BitNot => (given.is_none_or(integer), Output::Bits),
			UnaryOperator::EncodeUtf8 => (
				given.is_none_or(|ty| *ty == Type::String),
				Output::Exact(Type::Bytes),
			),
			UnaryOperator::DecodeUtf8 | UnaryOperator::DecodeUtf8Lossy => (
				given.is_none_or(|ty| *ty == Type::Bytes),
				if operator == UnaryOperator::DecodeUtf8 {
					Output::Decoded
				} else {
					Output::Exact(Type::String)
				},
			),
			UnaryOperator::ToBytes => (
				given.is_none_or(|given| {
					!given.is_pool()
						&& matches!(given, Type::Array(item, _) if **item == Type::Integer(Range::UINT8))
				}),
				Output::Exact(Type::Bytes),
			),
			UnaryOperator::BytesToArray => (
				given.is_none_or(|given| *given == Type::Bytes),
				Output::ByteArray,
			),
			UnaryOperator::Length(_) => (
				given.is_none_or(|given| {
					matches!(
						given.unfold(),
						Type::Array(..) | Type::Map(_) | Type::Set(_) | Type::Bytes | Type::String
					)
				}),
				Output::Exact(Type::Integer(Range::new(0, 1_i64 << 48))),
			),
			UnaryOperator::Not => (
				given.is_none_or(|given| *given == Type::Boolean),
				Output::Exact(Type::Boolean),
			),
			UnaryOperator::ToPercentage => (
				given.is_none_or(|given| integer(given) || given.is_float()),
				Output::Exact(Type::Percentage),
			),
			UnaryOperator::ToBigInt => (given.is_none_or(integer), Output::Exact(Type::BigInt)),
			UnaryOperator::ToInteger => (
				given.is_none_or(|given| given.is_float() || *given == Type::BigInt),
				Output::IntegerConversion,
			),
			UnaryOperator::ToFloat => (
				given.is_none_or(|given| {
					integer(given)
						|| given.is_float()
						|| matches!(given, Type::BigInt | Type::Percentage)
				}),
				Output::Float(
					target
						.and_then(Type::float)
						.unwrap_or(&Type::Float64)
						.clone(),
				),
			),
			UnaryOperator::FlagNames => (
				given.is_none_or(|t| matches!(t, Type::Fields(_))),
				Output::Exact(Type::dynamic_array(Type::String)),
			),
			UnaryOperator::FlagBits => match given {
				Some(Type::Fields(paths)) => (true, Output::FlagBits(paths.len())),
				_ => (given.is_none(), Output::FlagBits(0)),
			},
			UnaryOperator::ParseInteger | UnaryOperator::ParseFloat => {
				let number = if operator == UnaryOperator::ParseInteger {
					Type::BigInt
				} else {
					Type::Float64
				};
				(
					given.is_none_or(|ty| *ty == Type::String),
					Output::Parsed(number),
				)
			}
			UnaryOperator::ToText => (
				given.is_none_or(Type::has_values),
				Output::Exact(Type::String),
			),
			UnaryOperator::FloatFunction(function) => (
				given.is_none_or(Type::is_float),
				if function.is_test() {
					Output::Exact(Type::Boolean)
				} else {
					Output::Float(
						given
							.filter(|given| given.is_float())
							.unwrap_or(&Type::Float64)
							.clone(),
					)
				},
			),
		};
		if !valid {
			self.report(
				Rule::OperandTypes,
				format!("invalid operand for {operator}"),
			);
		}
		output
	}

	/// The left operand is a pool. The right one is a slot of it, or a place in it.
	fn pool_operation(
		&mut self,
		operator: BinaryOperator,
		pool: &Operand,
		right: &Operand,
	) -> Output {
		if self.operand(pool).is_some_and(|given| !given.is_pool()) {
			self.report(Rule::OperandTypes, format!("{operator} requires a pool"));
		} else if operator != BinaryOperator::SlotOf {
			self.index(right, Rule::OperandTypes);
		} else if self.operand(right).is_some() {
			let is_item = |place: &Place| {
				self.function.local(place.local).ownership != Ownership::Owned
					|| (place.path.iter()).any(|step| matches!(step, PathStep::Index(_)))
			};
			if !right.place().is_some_and(is_item) {
				self.report(Rule::OperandTypes, "slot_of requires an item of the pool");
			}
		}
		Output::Exact(match operator {
			BinaryOperator::IsLive => Type::Boolean,
			_ => Type::Integer(Range::new(0, 1_i64 << 48)),
		})
	}

	fn binary(
		&mut self,
		operator: BinaryOperator,
		left: &Operand,
		right: &Operand,
		target: Option<&Type>,
	) -> Output {
		use BinaryOperator::*;
		if let Operand::Constant(Constant::Integer(value)) = right
			&& let Some(reason) = operator.invalid_right_operand(*value)
		{
			self.report(Rule::OperandTypes, format!("{reason} for {operator}"));
		}
		if let Operand::Constant(Constant::BigInt(value)) = right
			&& let Some(reason) = operator.invalid_big_operand(value)
		{
			self.report(Rule::OperandTypes, format!("{reason} for {operator}"));
		}
		if matches!(operator, ShiftLeft | ShiftRight)
			&& let Some(Type::Integer(range)) = target
			&& let Some(width) = range.bit_width()
			&& let Operand::Constant(Constant::Integer(amount)) = right
			&& (*amount < 0 || *amount >= i128::from(width))
		{
			self.report(Rule::OperandTypes, format!("shift outside 0..{width}"));
		}
		if operator == KeyIndex {
			let receiver = self.operand(left);
			let key = receiver.as_ref().and_then(Type::key);
			if receiver.is_some() && key.is_none() {
				self.report(Rule::OperandTypes, "key_index requires a set or map");
			}
			let given = self.operand(right);
			let key = key.map(|ty| ("key", ty));
			self.argument(right, given, key, false, Rule::OperandTypes);
			return Output::Exact(Type::Integer(Range::new(-1, 1_i64 << 48)));
		}
		if matches!(operator, IsLive | Departures | SlotOf) {
			return self.pool_operation(operator, left, right);
		}
		if operator == FilledBytes
			&& (matches!(left, Operand::Constant(Constant::Integer(n)) if *n < 0)
				|| matches!(right, Operand::Constant(Constant::Integer(n)) if !(0..=255).contains(n)))
		{
			self.report(
				Rule::OperandTypes,
				"invalid length or byte for filled_bytes",
			);
		}
		let [left, right] = self.float_operands([left, right], target);
		let (left, right) = (left.as_ref(), right.as_ref());
		let float = [left, right]
			.into_iter()
			.flatten()
			.find(|given| given.is_float());
		let floats = float.is_some_and(|float| both(left, right, float));
		let percentages = both(left, right, &Type::Percentage);
		let (valid, output) = match operator {
			KeyIndex | IsLive | SlotOf | Departures => unreachable!("checked above"),
			FilledBytes => (integers(left, right), Output::Exact(Type::Bytes)),
			Add | Subtract | Multiply | Minimum | Maximum if percentages => {
				(true, Output::Exact(Type::Percentage))
			}
			Divide if percentages => (true, Output::Float(Type::Float64)),
			Multiply
				if let Some(float) = float
					&& [left, right].contains(&Some(&Type::Percentage)) =>
			{
				(true, Output::Float(float.clone()))
			}
			Add | Subtract | Multiply | FloorDivide | FloorRemainder | Power
				if let Some(float) = float =>
			{
				(floats, Output::Float(float.clone()))
			}
			Add | Subtract | Multiply | FloorDivide | FloorRemainder | Power
				if left == Some(&Type::BigInt) || right == Some(&Type::BigInt) =>
			{
				(
					both(left, right, &Type::BigInt),
					Output::Exact(Type::BigInt),
				)
			}
			Add | Subtract | Multiply | FloorDivide | FloorRemainder | Power => {
				(integers(left, right), Output::IntegerArithmetic)
			}
			Divide | Minimum | Maximum => (
				floats,
				Output::Float(float.unwrap_or(&Type::Float64).clone()),
			),
			BitAnd | BitOr | BitXor | ShiftLeft | ShiftRight => {
				(integers(left, right), Output::Bits)
			}
			FlagUnion | FlagDifference | FlagSubset => {
				let set = left.or(right).cloned().unwrap_or(Type::None);
				let valid = matches!(set, Type::Fields(_)) && both(left, right, &set);
				let result = if operator == FlagSubset {
					Type::Boolean
				} else {
					set
				};
				(valid, Output::Exact(result))
			}
			Concatenate => (
				both(left, right, &Type::String),
				Output::Exact(Type::String),
			),
			Includes | StartsWith | EndsWith => (
				both(left, right, &Type::String),
				Output::Exact(Type::Boolean),
			),
			IndexOf | LastIndexOf => (both(left, right, &Type::String), Output::Position),
			// The validator trusts the proof of the index, as for an array.
			UnitAt | CodePointAt => (text_index(left, right), Output::Exact(Type::String)),
			CodeUnitAt => (
				text_index(left, right),
				Output::Exact(Type::Integer(Range::UINT16)),
			),
			// Two integers, two floats of one type, two percentages or two strings.
			Less | LessOrEqual | Greater | GreaterOrEqual => (
				integers(left, right)
					|| floats
					|| percentages
					|| both(left, right, &Type::String)
					|| both(left, right, &Type::BigInt),
				Output::Exact(Type::Boolean),
			),
			Equal | NotEqual => (
				left.zip(right)
					.is_none_or(|(left, right)| left.comparable(right)),
				Output::Exact(Type::Boolean),
			),
		};
		if !valid {
			self.report(
				Rule::OperandTypes,
				format!("invalid operands for {operator}"),
			);
		}
		output
	}

	fn operation(
		&mut self,
		output: Output,
		overflow: &Overflow,
		target: Option<&Type>,
	) -> Option<Type> {
		let may_stop = matches!(output, Output::Bits)
			&& target == Some(&Type::Integer(Range::INT53))
			&& matches!(overflow, Overflow::Stop { .. });
		if !matches!(output, Output::IntegerArithmetic)
			&& !may_stop
			&& *overflow != Overflow::Impossible
		{
			self.report(
				Rule::OverflowOnArithmeticOnly,
				"only integer arithmetic can overflow",
			);
		}
		match output {
			Output::Exact(result) => Some(result),
			Output::Decoded => {
				// The position of the first invalid byte, or the decoded string.
				let holds_position = |range: &Range| {
					!range.wide && range.minimum <= 0 && range.maximum >= (Integer::ONE << 48)
				};
				if target.is_some_and(|ty| {
					!matches!(
						ty.alternatives(),
						[Type::Integer(range), Type::String] if holds_position(range)
					)
				}) {
					self.report(
						Rule::ResultType,
						"decode_utf8 requires a string or byte position destination",
					);
				}
				None
			}
			Output::ByteArray => {
				if target
					.is_some_and(|ty| !matches!(ty.array(), Some((_, Type::Integer(Range::UINT8)))))
				{
					self.report(
						Rule::ResultType,
						"bytes_to_array requires an Array<UInt8> destination",
					);
				}
				None
			}
			Output::Position => {
				if target.is_some_and(|ty| !ty.has_none() || ty.integer_range().is_none()) {
					self.report(
						Rule::ResultType,
						"a search position requires an integer or none",
					);
				}
				None
			}
			Output::Parsed(number) => {
				let optional = Type::union([number, Type::None]);
				if target.is_some_and(|target| *target != optional) {
					self.report(
						Rule::ResultType,
						format!("parsing requires a {optional} destination"),
					);
				}
				None
			}
			Output::Bits => {
				if let Some(target) = target
					&& !matches!(target, Type::Integer(range) if range.bit_width().is_some())
				{
					self.report(
						Rule::ResultType,
						"a bit operation requires a whole integer type",
					);
				}
				None
			}
			Output::FlagBits(count) => {
				let largest = (Integer::ONE << count.min(128)) - 1;
				if let Some(target) = target
					&& !matches!(
						target.numeric(),
						Some(Type::Integer(range))
							if range.minimum <= 0 && range.maximum >= largest
					) {
					self.report(
						Rule::ResultType,
						format!("flag_bits requires an integer that can hold {count} flags"),
					);
				}
				None
			}
			// The engines round where the destination asks it, so the operation stores into its
			// own float type, never into a wider one.
			Output::Float(float) => {
				if !target.is_none_or(|target| target.float() == Some(&float)) {
					self.report(
						Rule::ResultType,
						format!("a {float} operation requires a {float} destination"),
					);
				}
				None
			}
			// The checker supplies the proof for Impossible. Otherwise the
			// destination determines the bounds or the rounding semantics.
			Output::IntegerArithmetic if *overflow == Overflow::None => {
				if let Some(target) = target
					&& (!target.has_none()
						|| target.alternatives().len() != 2
						|| target.integer_range().is_none())
				{
					self.report(
						Rule::ResultType,
						"arithmetic with `or none` requires an optional integer destination",
					);
				}
				None
			}
			Output::IntegerArithmetic | Output::IntegerConversion => {
				if *overflow == Overflow::Round
					&& target.is_some_and(|target| *target != Type::Integer(Range::INT53))
				{
					self.report(
						Rule::ResultType,
						"rounded integer arithmetic requires an Int53 destination",
					);
				} else if !target.is_none_or(integer) {
					self.report(
						Rule::ResultType,
						"an integer operation requires an integer destination",
					);
				}
				None
			}
		}
	}
}

enum Output {
	Decoded,
	ByteArray,
	/// The operation itself can fail, so its destination must include none.
	Parsed(Type),
	Position,
	IntegerArithmetic,
	Bits,
	FlagBits(usize),
	IntegerConversion,
	/// A float operation, which computes in this type.
	Float(Type),
	Exact(Type),
}

/// Whether a value of the type `given`, read from `operand`, goes where `expected` is expected. An
/// integer constant must fit the range or name a member of the enumeration, a float constant must
/// be a value of the float type. Other values follow `Type::accepts`.
fn fits(expected: &Type, given: &Type, operand: Option<&Operand>) -> bool {
	match operand {
		Some(Operand::Constant(Constant::Integer(value))) => {
			if expected.both_integer_kinds() {
				return expected
					.alternatives()
					.iter()
					.any(|ty| matches!(ty, Type::Integer(range) if range.contains(*value)));
			}
			let member = if expected.both_numeric_kinds() {
				expected.alternative(given.kind().expect("an integer constant"))
			} else {
				expected.numeric()
			};
			match member {
				Some(Type::Integer(range)) => range.contains(*value),
				Some(Type::Fields(paths)) => {
					*value >= 0 && *value < (Integer::ONE << paths.len().min(128))
				}
				Some(number) => number.member(*value).is_some(),
				None => false,
			}
		}
		Some(Operand::Constant(Constant::Float64(value))) => {
			match expected.alternative(Kind::Number) {
				Some(Type::Float32) => value.is_binary32(),
				number => matches!(number, Some(Type::Float64 | Type::Percentage)),
			}
		}
		_ => expected.accepts(given),
	}
}

fn integer(value_type: &Type) -> bool {
	matches!(value_type, Type::Integer(_))
}

fn integers(left: Option<&Type>, right: Option<&Type>) -> bool {
	left.is_none_or(integer) && right.is_none_or(integer)
}

/// A plain string and an integer index into it.
fn text_index(text: Option<&Type>, index: Option<&Type>) -> bool {
	text.is_none_or(|text| *text == Type::String) && index.is_none_or(integer)
}

fn both(left: Option<&Type>, right: Option<&Type>, expected: &Type) -> bool {
	left.is_none_or(|given| given == expected) && right.is_none_or(|given| given == expected)
}
