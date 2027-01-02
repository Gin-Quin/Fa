//! The direct translation of section 3 of `design/javascript-output.md`: one JavaScript
//! statement per statement of the IR.

use std::borrow::Cow;

use fa_ir::{
	BinaryOperator, Block, Builtin, Call, Callee, Constant, FloatFunction, FunctionId, Kind,
	LocalId, Location, Operand, Overflow, Place, Program, Range, SourcePath, SourceStep, Start,
	Statement, TaskType, Type, UnaryOperator, Value,
};
use fa_parallel::{BATCH, in_parallel};

use crate::observers::Helper as Observed;
use crate::tasks;
use crate::tree::{self, Duration, Expression, Helper, Iteration, Operator, Read};

pub fn module(program: &Program) -> tree::Module {
	let entry = program.entry;
	let rounds_integers = program
		.functions
		.iter()
		.any(|function| rounds(&function.body));
	let ids: Vec<_> = (0..program.functions.len() as u32)
		.map(FunctionId)
		.collect();
	let translated = in_parallel(ids.chunks(BATCH), |ids| {
		let translate = |&id| translate(program, id, rounds_integers);
		ids.iter().map(translate).collect::<Vec<_>>()
	});
	let mut functions = Vec::with_capacity(ids.len());
	let mut calls = Vec::with_capacity(ids.len());
	let mut incoming = vec![0; ids.len()];
	let mut entry_returns = false;
	let mut loops = false;
	let mut concatenates = false;
	let mut may_exceed_limit = false;
	let mut uses_tasks = false;
	let mut uses_observers = false;
	let mut reads_closing = false;
	for (function, translator) in translated.into_iter().flatten() {
		entry_returns |= function.id == entry && translator.returns;
		loops |= translator.loops;
		concatenates |= translator.concatenates;
		may_exceed_limit |= translator.may_exceed_limit;
		uses_tasks |= translator.uses_tasks;
		uses_observers |= translator.uses_observers;
		reads_closing |= translator.reads_closing;
		for &callee in &translator.calls {
			incoming[callee] += 1;
		}
		functions.push(function);
		calls.push(translator.calls);
	}
	// A `return` cannot stand at the top level, and a call or a task needs a function.
	let is_called = incoming[entry.index()] != 0 || program.function(entry).is_async;
	let top_level = if entry_returns || is_called || !program.tests.is_empty() {
		invocation(program, entry)
	} else {
		report_errors(program, functions.remove(entry.index()))
	};
	let tests = program
		.tests
		.iter()
		.map(|test| invocation(program, test.function))
		.collect();
	tree::Module {
		rounds_integers,
		uses_tasks,
		uses_observers,
		reads_closing,
		catch_limits: may_exceed_limit || (loops && concatenates) || has_cycle(&calls, incoming),
		functions,
		top_level,
		tests,
	}
}

/// Gives the function with what its translator found.
fn translate(
	program: &Program,
	id: FunctionId,
	rounds_integers: bool,
) -> (tree::Function, Translator<'_>) {
	let function = program.function(id);
	let Marks {
		changed,
		returned,
		tracked,
		hidden_tags,
		..
	} = Marks::of(function);
	let mut translator = Translator {
		rounds_integers,
		program,
		testing: !program.tests.is_empty(),
		function,
		changed,
		returned,
		tracked,
		hidden_tags,
		calls: Vec::new(),
		returns: false,
		loops: false,
		concatenates: false,
		may_exceed_limit: false,
		uses_tasks: function.is_async,
		uses_observers: false,
		reads_closing: false,
		handler: None,
	};
	let mut body = Vec::new();
	for (index, &tracked) in translator.tracked.iter().enumerate() {
		if tracked {
			body.push(tree::Statement::Live {
				local: LocalId(index as u32),
				declare: true,
				value: index < function.parameter_count,
			});
		}
	}
	body.extend(translator.block(&function.body));
	(tree::Function { id, body }, translator)
}

/// A rounded Integer can pass through calls and aggregates. Only modules
/// that produce one need guards at uses that rely on the safe interval.
fn rounds(block: &Block) -> bool {
	block.statements.iter().any(|statement| match statement {
		Statement::Declare {
			value: Some(value), ..
		}
		| Statement::Assign { value, .. } => matches!(
			value,
			Value::Binary {
				overflow: Overflow::Round,
				..
			} | Value::Unary {
				overflow: Overflow::Round,
				..
			}
		),
		Statement::If {
			then_block,
			else_block,
			..
		} => rounds(then_block) || rounds(else_block),
		Statement::Loop { body, .. } => rounds(body),
		Statement::Catch { body, handler, .. } => rounds(body) || rounds(handler),
		_ => false,
	})
}

/// The call of an entry and what follows it. An async entry runs as a task, which leaves only the
/// reading of its outcome.
fn invocation(program: &Program, id: FunctionId) -> tree::Function {
	let function = program.function(id);
	if function.is_async && function.result == Type::Void && function.errors.is_none() {
		return tree::Function {
			id,
			body: Vec::new(),
		};
	}
	let call = Expression::Call {
		callee: if function.is_async {
			tree::Callee::Outcome
		} else {
			tree::Callee::Function(id)
		},
		arguments: Vec::new(),
	};
	let call = if function.result == Type::Void {
		call
	} else {
		Expression::Call {
			callee: tree::Callee::Exit,
			arguments: vec![Expression::binary(
				Operator::BitAnd,
				call,
				Expression::Integer(255),
			)],
		}
	};
	report_errors(
		program,
		tree::Function {
			id,
			body: vec![tree::Statement::Expression(call)],
		},
	)
}

fn report_errors(program: &Program, mut entry: tree::Function) -> tree::Function {
	let function = program.function(entry.id);
	if function.errors.is_some() {
		entry.body = vec![report_failure(function, entry.body)];
	}
	entry
}

/// Each entry that may fail gets one more local, the error that [`report_failure`] prints.
pub fn with_entry_error(source: &Program) -> Cow<'_, Program> {
	let mut program = Cow::Borrowed(source);
	let entries =
		std::iter::once(source.entry).chain(source.tests.iter().map(|test| test.function));
	for id in entries {
		let entry = source.function(id);
		let Some(errors) = &entry.errors else {
			continue;
		};
		let mut name = String::from("%error");
		while entry.locals.iter().any(|local| local.name == name) {
			name.push('_');
		}
		let locals = &mut program.to_mut().function_mut(id).locals;
		if locals.len() == entry.locals.len() {
			locals.push(fa_ir::Local::new(
				name,
				fa_ir::Ownership::Owned,
				errors.clone(),
			));
		}
	}
	program
}

/// The top level of an entry that may fail: its statements in a handler that writes the error to
/// the standard error and exits with the status 1.
fn report_failure(entry: &fa_ir::Function, body: Vec<tree::Statement>) -> tree::Statement {
	let error = LocalId(entry.locals.len() as u32 - 1);
	let mut text = Vec::new();
	tree::push_text(&mut text, "error: ");
	let value = Expression::Place(Place::from(error));
	tree::push_value(
		&mut text,
		shown(value, &entry.local(error).value_type, TextContext::Top),
	);
	let call =
		|callee, arguments| tree::Statement::Expression(Expression::Call { callee, arguments });
	tree::Statement::try_catch(
		body,
		error,
		vec![
			call(
				tree::Callee::Builtin(Builtin::ConsoleError),
				vec![Expression::Template(text)],
			),
			call(tree::Callee::Exit, vec![Expression::Integer(1)]),
		],
	)
}

/// Remove functions with no callers until only cycles and their callees remain.
/// The chain of calls can be arbitrarily long, so never follow it on the Rust stack.
fn has_cycle(calls: &[Vec<usize>], mut incoming: Vec<usize>) -> bool {
	let mut ready: Vec<_> = (0..calls.len())
		.filter(|&index| incoming[index] == 0)
		.collect();
	while let Some(caller) = ready.pop() {
		for &callee in &calls[caller] {
			incoming[callee] -= 1;
			if incoming[callee] == 0 {
				ready.push(callee);
			}
		}
	}
	incoming.iter().any(|&count| count > 0)
}

/// Indexed by local, wherever the statement stands.
pub struct Marks {
	/// The function writes through the local.
	changed: Vec<bool>,
	/// The local is at the root of a place that a `return` gives.
	returned: Vec<bool>,
	tracked: Vec<bool>,
	/// The references whose object can have a tag: see [`tree::has_hidden_tag`].
	pub hidden_tags: Vec<bool>,
	/// Each reference with the local that owns its place, and whether it can give the whole local.
	references: Vec<(LocalId, LocalId, bool)>,
}

impl Marks {
	pub fn of(function: &fa_ir::Function) -> Self {
		let count = function.locals.len();
		let mut marks = Self {
			changed: function.locals.iter().map(is_mutable).collect(),
			returned: vec![false; count],
			tracked: vec![false; count],
			hidden_tags: vec![false; count],
			references: Vec::new(),
		};
		marks.block(function, &function.body);
		// A reference and its owner see the writes made through each other.
		let mut settled = false;
		while !settled {
			settled = true;
			for &(reference, owner, whole) in &marks.references {
				if marks.changed[reference.index()] != marks.changed[owner.index()] {
					marks.changed[reference.index()] = true;
					marks.changed[owner.index()] = true;
					settled = false;
				}
				if whole
					&& marks.hidden_tags[owner.index()]
					&& !marks.hidden_tags[reference.index()]
				{
					marks.hidden_tags[reference.index()] = true;
					settled = false;
				}
			}
		}
		marks
	}

	fn block(&mut self, function: &fa_ir::Function, block: &Block) {
		for statement in &block.statements {
			// Transfers and explicit loans can expose writes by the receiver.
			for input in statement.inputs() {
				if let Operand::Gather(parts) = input {
					for part in parts {
						self.changed[part.place.local.index()] = true;
					}
				}
				if let Operand::Move(place) | Operand::Borrow(place) = input {
					self.changed[place.local.index()] = true;
				}
			}
			if let Some(change) = statement.call().and_then(Call::array_change) {
				self.changed[change.place.local.index()] = true;
			}
			match statement {
				Statement::Expose { local, .. } => self.changed[local.index()] = true,
				Statement::Resolve { local, owner, .. } => {
					let object = is_object(&function.local(*local).value_type);
					self.references.push((*local, owner.local, object));
					let owner = &function.local(owner.local).value_type;
					self.hidden_tags[local.index()] |= object && holds_member_data(owner);
				}
				Statement::Borrow { local, place, .. }
				| Statement::Reborrow { local, place, .. } => {
					self.references
						.push((*local, place.local, place.path.is_empty()));
					let owner = &function.local(place.local).value_type;
					self.hidden_tags[local.index()] |= tree::has_hidden_tag(place, owner, false);
				}
				Statement::Defer { local, .. }
				| Statement::Drop {
					local,
					conditional: true,
					..
				} => self.tracked[local.index()] = true,
				Statement::Assign { place, .. }
					if !place.path.is_empty() || function.is_reference(place.local) =>
				{
					self.changed[place.local.index()] = true;
				}
				Statement::Return(Some(Operand::Place(place)))
				| Statement::Throw(Operand::Place(place)) => self.returned[place.local.index()] = true,
				Statement::Catch { body, handler, .. } => {
					self.block(function, body);
					self.block(function, handler);
				}
				Statement::If {
					then_block,
					else_block,
					..
				} => {
					self.block(function, then_block);
					self.block(function, else_block);
				}
				Statement::Loop { body, .. } => self.block(function, body),
				_ => {}
			}
		}
	}
}

/// What receives a stored value: a local of the function, or the caller for a `return`.
#[derive(Clone, Copy)]
enum Receiver {
	Local(LocalId),
	Caller,
}

/// Record, in the same walk, what decides the shape of the entry (calls, `return`) and whether it
/// needs the `try` (calls, loops, string growth).
pub struct Translator<'program> {
	rounds_integers: bool,
	program: &'program Program,
	testing: bool,
	function: &'program fa_ir::Function,
	/// Indexed by local: see [`Marks`].
	changed: Vec<bool>,
	returned: Vec<bool>,
	/// Only a conditional drop needs a flag, even when the value can be `none`.
	tracked: Vec<bool>,
	hidden_tags: Vec<bool>,
	calls: Vec<usize>,
	returns: bool,
	loops: bool,
	concatenates: bool,
	may_exceed_limit: bool,
	uses_tasks: bool,
	uses_observers: bool,
	reads_closing: bool,
	/// The error of the innermost `do … catch` whose first block is being translated.
	handler: Option<LocalId>,
}

impl<'program> Translator<'program> {
	fn block(&mut self, block: &Block) -> Vec<tree::Statement> {
		let mut body = Vec::new();
		for statement in &block.statements {
			// Even a call that throws takes ownership of all its moved inputs.
			for input in statement.inputs() {
				if let Operand::Move(place) = input
					&& place.path.is_empty()
				{
					self.live(&mut body, place.local, false);
				}
			}
			// An array of JavaScript finds its room itself.
			let reserve = Callee::Builtin(Builtin::ArrayReserve);
			if statement.call().is_none_or(|call| call.callee != reserve) {
				body.push(self.statement(statement));
			}
			match statement {
				Statement::Declare { local, value } => {
					self.live(&mut body, *local, value.is_some())
				}
				Statement::Assign { place, .. } if place.path.is_empty() => {
					self.live(&mut body, place.local, true)
				}
				Statement::Drop { local, .. } => self.live(&mut body, *local, false),
				_ => {}
			}
		}
		body
	}

	fn live(&self, body: &mut Vec<tree::Statement>, local: LocalId, value: bool) {
		if self.tracked[local.index()] {
			body.push(tree::Statement::Live {
				local,
				declare: false,
				value,
			});
		}
	}

	fn statement(&mut self, statement: &Statement) -> tree::Statement {
		match statement {
			Statement::Read(path) => {
				tree::Statement::Expression(self.observed(Observed::Read, path))
			}
			Statement::Change(path) => {
				tree::Statement::Expression(self.observed(Observed::Change, path))
			}
			Statement::DeferDrain => tree::Statement::DeferDrain,
			Statement::Start(start) => tree::Statement::Expression(self.start(start, true)),
			Statement::Expose { local, module } => tree::Statement::Expression(Expression::Call {
				callee: tree::Callee::Expose(*module, *local),
				arguments: Vec::new(),
			}),
			Statement::Resolve {
				local,
				owner,
				selection,
				rebind,
			} => tree::Statement::Resolve {
				local: *local,
				owner: owner.clone(),
				selection: self.operand(selection),
				rebind: *rebind,
			},
			Statement::ClearReference(local) => tree::Statement::ClearReference(*local),
			Statement::Borrow {
				local,
				place,
				guard,
			}
			| Statement::Reborrow {
				local,
				place,
				guard,
			} => tree::Statement::Borrow {
				guard: guard.as_ref().map(|operand| self.operand(operand)),
				rebind: matches!(statement, Statement::Reborrow { .. }),
				local: *local,
				place: place.clone(),
			},
			Statement::Defer { local, destructor } => {
				self.calls.push(destructor.index());
				tree::Statement::Defer {
					local: *local,
					destructor: *destructor,
				}
			}
			Statement::DeferChild { place, destructor } => {
				self.calls.push(destructor.index());
				tree::Statement::DeferChild {
					place: place.clone(),
					destructor: *destructor,
				}
			}
			Statement::Finalize { place, destructor } => {
				self.calls.push(destructor.index());
				if place.path.is_empty() && self.tracked[place.local.index()] {
					return tree::Statement::Drop {
						local: place.local,
						destructor: Some(*destructor),
						conditional: true,
					};
				}
				tree::Statement::Finalize {
					place: place.clone(),
					destructor: *destructor,
				}
			}
			Statement::Drop {
				local,
				destructor,
				conditional,
			} => {
				if let Some(id) = destructor {
					self.calls.push(id.index());
				}
				tree::Statement::Drop {
					local: *local,
					destructor: *destructor,
					conditional: *conditional,
				}
			}
			Statement::Declare { local, value } => tree::Statement::Declare {
				local: *local,
				value: value.as_ref().map(|value| {
					let target = &self.function.local(*local).value_type;
					self.value(Receiver::Local(*local), target, value)
				}),
			},
			Statement::Assign { place, value } => tree::Statement::Assign {
				place: place.clone(),
				value: self.value(
					Receiver::Local(place.local),
					place.value_type(self.function).expect("validated place"),
					value,
				),
			},
			Statement::Call(call) => tree::Statement::Expression(self.call(call)),
			Statement::If {
				condition,
				then_block,
				else_block,
			} => tree::Statement::If {
				condition: self.operand(condition),
				then_block: self.block(then_block),
				else_block: self.block(else_block),
			},
			Statement::Loop { label, body, .. } => {
				self.loops = true;
				tree::Statement::While {
					label: *label,
					condition: Expression::Boolean(true),
					body: self.block(body),
				}
			}
			Statement::Break(label) => tree::Statement::Break(*label),
			Statement::Continue(label) => tree::Statement::Continue(*label),
			Statement::Return(value) => {
				self.returns = true;
				tree::Statement::Return(
					value
						.as_ref()
						.map(|value| self.store(Receiver::Caller, &self.function.result, value)),
				)
			}
			Statement::AssertionFailed(assertion) => self.assertion_failed(assertion),
			Statement::Stop { reason, location } => tree::Statement::Expression(Expression::Call {
				callee: tree::Callee::Stop,
				arguments: vec![Expression::String(reason.clone()), self.place(location)],
			}),
			// The error is stored as a `return` stores its value: into the error of the innermost
			// handler, else into the caller.
			Statement::Throw(operand) => {
				let function = self.function;
				let (receiver, target) = match self.handler {
					Some(error) => (Receiver::Local(error), &function.local(error).value_type),
					None => (
						Receiver::Caller,
						function.errors.as_ref().expect("validated failure"),
					),
				};
				tree::Statement::Throw(self.store(receiver, target, operand))
			}
			Statement::Catch {
				body,
				error,
				handler,
			} => {
				let outer = self.handler.replace(*error);
				let body = self.block(body);
				self.handler = outer;
				let mut caught = Vec::new();
				self.live(&mut caught, *error, true);
				caught.extend(self.block(handler));
				tree::Statement::try_catch(body, *error, caught)
			}
		}
	}

	fn assertion_failed(&self, assertion: &fa_ir::Assertion) -> tree::Statement {
		let mut text = Vec::new();
		tree::push_text(&mut text, &format!("assertion failed: {}", assertion.text));
		for (label, operand) in assertion.values() {
			tree::push_text(&mut text, &format!("\n  {label}: "));
			let value = match operand {
				Operand::Constant(Constant::String(text)) => {
					helper_call(Helper::Quote, vec![Expression::String(text.clone())], false)
				}
				_ => shown(
					self.operand(operand),
					&self.value_type(operand),
					TextContext::Field,
				),
			};
			tree::push_value(&mut text, value);
		}
		let mut arguments = vec![Expression::Template(text), self.place(&assertion.location)];
		if self.testing {
			arguments.push(Expression::Integer(1));
		}
		tree::Statement::Expression(Expression::Call {
			callee: tree::Callee::Stop,
			arguments,
		})
	}

	fn place(&self, location: &Location) -> Expression {
		Expression::String(location.in_file(&self.function.file).to_string())
	}

	fn value(&mut self, receiver: Receiver, target: &Type, value: &Value) -> Expression {
		match value {
			Value::Observer => self.observers(Observed::Observer, Vec::new()),
			Value::Source(None) => self.observers(Observed::Source, Vec::new()),
			Value::Source(Some(path)) if path.steps.is_empty() => {
				Expression::Place(path.source.clone())
			}
			Value::Source(Some(path)) => self.observed(Observed::Part, path),
			Value::SourceAmong(places) => {
				let places = places.iter().cloned().map(Expression::Place);
				self.observers(Observed::Among, places.collect())
			}
			Value::Start(start) => self.start(start, false),
			Value::Is(operand, member) => {
				let Operand::Place(place) = operand else {
					unreachable!("union operand")
				};
				test_kind(
					place,
					self.place_type(place),
					member.kind().expect("validated alternative"),
				)
			}
			Value::Use(operand) => self.store(receiver, target, operand),
			Value::Select(Some(source)) => Expression::Select(source.clone()),
			Value::Select(None) => Expression::Undefined,
			Value::Arguments => Expression::Call {
				callee: tree::Callee::Arguments,
				arguments: Vec::new(),
			},
			Value::Module(id) => {
				let result = &self.program.modules[id.index()];
				let value = Expression::Call {
					callee: tree::Callee::Module(*id),
					arguments: Vec::new(),
				};
				if converts_fields(result, target) {
					return Expression::ProjectCall {
						source: tree::Source::Module(*id),
						target: target.clone(),
						value: Box::new(value),
					};
				}
				assigned(value, result, target, self.rounds_integers)
			}
			Value::Closure(id, captures) => {
				self.calls.push(id.index());
				let function = self.program.function(*id);
				let parameters = function.parameters();
				let live = captures.iter().zip(parameters).any(|(arg, parameter)| {
					matches!(arg, Operand::Borrow(_))
						&& parameter.ownership == fa_ir::Ownership::Borrowed
						&& !parameter.is_followed
				});
				let arguments = captures
					.iter()
					.zip(parameters)
					.map(|(operand, parameter)| {
						let ty = &parameter.value_type;
						let duration = duration(parameter.ownership, parameter.is_followed);
						if matches!(operand, Operand::Borrow(_)) {
							return match duration {
								Some(_) => self.passed(operand, ty, duration),
								None => Expression::Lent(Box::new(self.argument(operand, ty))),
							};
						}
						let mut value = self.argument(operand, ty);
						if !matches!(operand, Operand::Move(_)) && ty.records().next().is_some() {
							value = tree::copied(value, ty, false);
						}
						match duration {
							Some(_) => Expression::Boxed(Box::new(value)),
							None => value,
						}
					})
					.collect();
				Expression::Call {
					callee: if live {
						tree::Callee::Capture(*id)
					} else {
						tree::Callee::Bind(*id)
					},
					arguments,
				}
			}
			Value::Array(_) | Value::Record(_) | Value::Tag(..) => {
				let (record, arguments) = value.constructor(target).expect("validated constructor");
				let mut taken = Vec::new();
				let fields = record
					.slots(arguments.len())
					.zip(arguments)
					.map(|((_, target), operand)| {
						if let Some(place) = self.partial_move(operand) {
							taken.push(place.clone());
							self.convert(&Operand::Borrow(place.clone()), target)
						} else {
							let stored = self.store(receiver, target, operand);
							exact_key(record.value_type, target, stored)
						}
					})
					.collect();
				let shape = match record.kind() {
					// An object with one field, which every handle shares. The one of a worker can
					// leave its contents to another lane.
					Kind::Cell if record.value_type.worker().is_none() => {
						Type::Record(record.fields.into())
					}
					_ => record.value_type.clone(),
				};
				let object = Expression::Object(shape, fields);
				if taken.is_empty() {
					object
				} else {
					Expression::Take(Box::new(object), taken)
				}
			}
			// A negation and every float function but the square root give a value of their operand's
			// type, so a `Float32` needs no rounding.
			Value::Unary {
				operator,
				operand,
				overflow,
			} => {
				let result = self.unary(target, *operator, operand, overflow);
				match operator {
					UnaryOperator::FloatFunction(FloatFunction::SquareRoot) => {
						rounded(target, result)
					}
					UnaryOperator::Negate | UnaryOperator::FloatFunction(_) => result,
					_ => rounded(target, result),
				}
			}
			Value::Binary {
				operator,
				left,
				right,
				overflow,
			} => rounded(
				target,
				self.binary(target, *operator, left, right, overflow),
			),
			Value::Call(call) => {
				let value = self.call(call);
				match call.callee {
					Callee::Function(_) | Callee::Indirect(_) => {
						let result = call.callee.result(self.program, self.function);
						if converts_fields(result, target) {
							return Expression::ProjectCall {
								source: tree::Source::Call(call.callee),
								target: target.clone(),
								value: Box::new(value),
							};
						}
						assigned(value, result, target, self.rounds_integers)
					}
					Callee::Builtin(Builtin::TaskResult) => {
						let place = call.arguments[0].place().expect("validated task");
						let result = &task_type(self.place_type(place)).result;
						if converts_fields(result, target) {
							return Expression::ProjectCall {
								source: tree::Source::Task(place.clone()),
								target: target.clone(),
								value: Box::new(value),
							};
						}
						assigned(value, result, target, self.rounds_integers)
					}
					Callee::Builtin(
						Builtin::TaskFirst | Builtin::TaskFirstFailed | Builtin::TaskTicket,
					) => assigned(
						value,
						&Type::Integer(Range::INT53),
						target,
						self.rounds_integers,
					),
					Callee::Builtin(Builtin::TaskIsCancelled | Builtin::TaskIsClosing) => value,
					Callee::Builtin(Builtin::WorkerRead) => {
						let worker = call.arguments[0].place().expect("validated worker");
						let Type::Cell(worker) = self.place_type(worker) else {
							unreachable!("validated worker")
						};
						let name = &call.arguments[1];
						let mut shown = worker.shown();
						let (_, field) = shown
							.find(|(_, field)| {
								*name == Operand::Constant(Constant::String(field.name.clone()))
							})
							.expect("validated field");
						assigned(value, &field.value_type, target, self.rounds_integers)
					}
					Callee::Builtin(_) => {
						let change = call.array_change().expect("value-producing builtin");
						if change.method == Builtin::TablePut {
							return value;
						}
						let (_, item) = self
							.place_type(change.place)
							.sequence()
							.expect("validated array");
						if change.method == Builtin::ArrayPop && !matches!(item, Type::Union(_)) {
							assigned(
								value,
								&Type::Union([Type::None, item.clone()].into()),
								target,
								self.rounds_integers,
							)
						} else {
							assigned(value, item, target, self.rounds_integers)
						}
					}
				}
			}
			Value::Transform(operation, operands) => {
				use fa_ir::StringOperation::*;
				self.may_exceed_limit |= tree::grows_string(*operation);
				self.concatenates |= matches!(operation, UpperCase | LowerCase);
				let arguments = operands
					.iter()
					.enumerate()
					.map(|(index, operand)| {
						if index == 1 && matches!(operation, Repeat | PadStart | PadEnd) {
							self.index(operand)
						} else {
							self.operand(operand)
						}
					})
					.collect();
				let value = Expression::Call {
					callee: tree::Callee::Transform(*operation),
					arguments,
				};
				assigned(value, &operation.result(), target, self.rounds_integers)
			}
			Value::Slice(operands) => {
				let [sequence, start, end] = operands.as_ref();
				if *self.value_type(sequence) == Type::String {
					return Expression::StringSlice(Box::new([
						self.operand(sequence),
						self.index(start),
						self.index(end),
					]));
				}
				let Operand::Place(place) = sequence else {
					unreachable!("array operand")
				};
				let slice = Expression::Slice {
					place: place.clone(),
					bounds: Box::new([self.index(start), self.index(end)]),
					target: None,
				};
				self.copy_for(receiver, target, place, slice)
			}
		}
	}

	fn unary(
		&mut self,
		target: &Type,
		operator: UnaryOperator,
		operand: &Operand,
		overflow: &Overflow,
	) -> Expression {
		let mut value = self.operand(operand);
		if self.rounds_integers
			&& matches!(operator, UnaryOperator::Negate | UnaryOperator::BitNot)
			&& *overflow != Overflow::Round
			&& target.integer_range().is_some()
		{
			value = bounded_integer(value, &self.value_type(operand), Range::INT53);
		}
		match operator {
			UnaryOperator::BitNot => {
				let big = wide(target) || *target == Type::Integer(Range::INT53);
				let value = represent(value, &self.value_type(operand), big);
				let result = word(target, Expression::BitNot(Box::new(value)));
				if big {
					self.wide_result(target, result, overflow)
				} else {
					result
				}
			}
			UnaryOperator::Negate if floating_result(target) => Expression::Negate(Box::new(value)),
			UnaryOperator::Negate
				if matches!(
					overflow,
					Overflow::Wrap | Overflow::Saturate | Overflow::None
				) || wide(target)
					|| wide(&self.value_type(operand)) =>
			{
				let value = represent(value, &self.value_type(operand), true);
				let result = Expression::Negate(Box::new(value));
				self.wide_result(target, result, overflow)
			}
			UnaryOperator::Negate => match overflow {
				// `0 - a` and not `-a`, which makes `-0` from `0`.
				Overflow::Wrap | Overflow::Saturate | Overflow::None => {
					unreachable!("computed using BigInt")
				}
				Overflow::Impossible | Overflow::Round => {
					Expression::binary(Operator::Subtract, Expression::Integer(0), value)
				}
				Overflow::Stop {
					type_name,
					location,
				} => self.checked(target, Helper::Negate, vec![value], type_name, location),
			},
			UnaryOperator::EncodeUtf8 => helper_call(Helper::EncodeUtf8, vec![value], false),
			UnaryOperator::DecodeUtf8 => helper_call(Helper::DecodeUtf8, vec![value], false),
			UnaryOperator::DecodeUtf8Lossy => {
				helper_call(Helper::DecodeUtf8Lossy, vec![value], false)
			}
			UnaryOperator::ToBytes | UnaryOperator::BytesToArray => Expression::Call {
				callee: if operator == UnaryOperator::ToBytes {
					tree::Callee::ToBytes
				} else {
					tree::Callee::BytesToArray
				},
				arguments: vec![value],
			},
			UnaryOperator::Length(reason) => represent(
				if reason != fa_ir::LengthUse::Walk && self.value_type(operand).is_pool() {
					helper_call(Helper::PoolSize, vec![value], false)
				} else {
					Expression::Length(Box::new(value))
				},
				&Type::Integer(Range::INT53),
				wide(target),
			),
			UnaryOperator::FlagBits => assigned(
				value,
				&self.value_type(operand),
				target,
				self.rounds_integers,
			),
			UnaryOperator::FlagNames => {
				let Type::Fields(paths) = &*self.value_type(operand) else {
					unreachable!("validated set")
				};
				flag_names(value, paths)
			}
			UnaryOperator::Not => value.negated(),
			UnaryOperator::ToFloat => represent(value, &self.value_type(operand), false),
			UnaryOperator::ToBigInt => {
				let source = self.value_type(operand);
				let value = if self.rounds_integers {
					bounded_integer(value, &source, Range::INT53)
				} else {
					value
				};
				represent(value, &source, true)
			}
			UnaryOperator::ToInteger if *self.value_type(operand) == Type::BigInt => {
				from_big(value, target)
			}
			UnaryOperator::ToPercentage => Expression::binary(
				Operator::Divide,
				represent(value, &self.value_type(operand), false),
				Expression::Integer(100),
			),
			UnaryOperator::ToInteger if wide(target) => Expression::Call {
				callee: tree::Callee::BigInt,
				arguments: vec![value],
			},
			// A rounded -0 must become the single integer zero.
			UnaryOperator::ToInteger => {
				Expression::binary(Operator::Add, value, Expression::Integer(0))
			}
			UnaryOperator::FloatFunction(function) => Expression::Call {
				callee: tree::Callee::FloatFunction(function),
				arguments: vec![value],
			},
			UnaryOperator::ParseInteger => helper_call(Helper::ParseInteger, vec![value], false),
			UnaryOperator::ParseFloat => helper_call(Helper::ParseFloat, vec![value], false),
			UnaryOperator::ToText => {
				let value_type = self.value_type(operand);
				let shown = shown(value, &value_type, TextContext::Top);
				self.concatenates |= value_type
					.records()
					.any(|record| contains_string(record.value_type));
				if value_type.alternatives().iter().any(|member| {
					matches!(
						member,
						Type::Integer(_) | Type::BigInt | Type::Float64 | Type::Boolean
					)
				}) {
					to_text(shown)
				} else {
					shown
				}
			}
		}
	}

	fn binary(
		&mut self,
		target: &Type,
		operator: BinaryOperator,
		left: &Operand,
		right: &Operand,
		overflow: &Overflow,
	) -> Expression {
		if operator == BinaryOperator::KeyIndex {
			let ty = self.value_type(left);
			let key = self.argument(right, ty.key().expect("validated table"));
			let index = helper_call(Helper::KeyIndex, vec![self.operand(left), key], false);
			return represent(index, &Type::Integer(Range::INT53), wide(target));
		}
		if operator == BinaryOperator::IsLive {
			let arguments = vec![self.operand(left), self.index(right)];
			return helper_call(Helper::PoolIsLive, arguments, false);
		}
		if operator == BinaryOperator::Departures {
			let arguments = vec![self.operand(left), self.index(right)];
			let count = helper_call(Helper::PoolDepartures, arguments, false);
			return represent(count, &Type::Integer(Range::INT53), wide(target));
		}
		if operator == BinaryOperator::SlotOf {
			let item = right.place().expect("validated item").clone();
			return represent(
				Expression::SlotOf(Box::new(self.operand(left)), item),
				&Type::Integer(Range::INT53),
				wide(target),
			);
		}
		if operator == BinaryOperator::FilledBytes {
			self.may_exceed_limit = true;
			return helper_call(
				Helper::FilledBytes,
				vec![self.index(left), self.index(right)],
				false,
			);
		}
		if matches!(
			operator,
			BinaryOperator::UnitAt | BinaryOperator::CodeUnitAt | BinaryOperator::CodePointAt
		) {
			let result =
				self.unchecked_binary(target, operator, self.operand(left), self.index(right));
			return if wide(target) {
				represent(result, &Type::Integer(Range::UINT16), true)
			} else {
				result
			};
		}
		if matches!(
			operator,
			BinaryOperator::IndexOf | BinaryOperator::LastIndexOf
		) {
			let read = if operator == BinaryOperator::IndexOf {
				Read::IndexOf
			} else {
				Read::LastIndexOf
			};
			let index = read_string(read, self.operand(left), self.operand(right));
			let position = helper_call(Helper::Position, vec![index], false);
			let source = Type::union([Type::Integer(Range::INT53), Type::None]);
			return represent(position, &source, wide(target));
		}
		// Exponentiation and repeated squaring can hit the engine limit
		// even without a loop in the source.
		self.may_exceed_limit |= *target == Type::BigInt
			&& matches!(operator, BinaryOperator::Power | BinaryOperator::Multiply);
		let types = (self.value_type(left), self.value_type(right));
		let (mut left, mut right) = (self.operand(left), self.operand(right));
		let big = wide(&types.0) || wide(&types.1);
		if *overflow == Overflow::Round && !big {
			let result = self.unchecked_binary(target, operator, left, right);
			return helper_call(Helper::Integer, vec![result], false);
		}
		if self.rounds_integers && target.integer_range().is_some() {
			let range = match overflow {
				Overflow::Wrap | Overflow::Round => {
					Range::wide(Range::INT128.minimum, Range::UINT128.maximum)
				}
				_ => Range::INT53,
			};
			left = bounded_integer(left, &types.0, range);
			right = bounded_integer(right, &types.1, range);
		}
		if let Some(op) = bit_operator(operator, target) {
			let big = wide(target) || *target == Type::Integer(Range::INT53);
			let left = represent(left, &types.0, big);
			let right = represent(right, &types.1, big);
			// A right shift extends the sign of the receiver's word.
			let result = if operator == BinaryOperator::ShiftRight {
				Expression::binary(op, word(target, left), right)
			} else {
				word(target, Expression::binary(op, left, right))
			};
			return if big {
				self.wide_result(target, result, overflow)
			} else {
				result
			};
		}
		if matches!(
			overflow,
			Overflow::Wrap | Overflow::Saturate | Overflow::None
		) || wide(target)
			|| big
		{
			if matches!(operator, BinaryOperator::Equal | BinaryOperator::NotEqual) {
				let equality = if operator == BinaryOperator::Equal {
					Operator::Equal
				} else {
					Operator::NotEqual
				};
				if matches!(
					(&left, &right),
					(Expression::Place(_), Expression::Place(_))
				) {
					return self.equality(equality, left, right);
				}
				return scalar_equality(equality, (left, &types.0), (right, &types.1));
			}
			if *overflow == Overflow::Wrap
				&& !big
				&& let Type::Integer(range) = target
				&& !range.wide
				&& let Some(helper) = wrapping(operator)
			{
				let bounds = [range.minimum, range.maximum].map(|bound| integer(bound, false));
				let arguments = [left, right].into_iter().chain(bounds).collect();
				return helper_call(helper, arguments, false);
			}
			// Wide flag sets also use JavaScript bigint. Their operations
			// keep the declared flag paths and use the flag helpers below.
			if matches!(target.numeric(), Some(Type::Integer(_) | Type::BigInt)) {
				return self.wide_binary(
					target,
					operator,
					represent(left, &types.0, true),
					represent(right, &types.1, true),
					overflow,
				);
			}
		}
		let Overflow::Stop {
			type_name,
			location,
		} = overflow
		else {
			return self.unchecked_binary(target, operator, left, right);
		};
		let helper = match operator {
			BinaryOperator::Add => Helper::Add,
			BinaryOperator::Subtract => Helper::Subtract,
			BinaryOperator::Multiply => Helper::Multiply,
			BinaryOperator::Power => Helper::CheckedPower,
			// A quotient or remainder is exact even when it leaves the destination.
			BinaryOperator::FloorDivide | BinaryOperator::FloorRemainder => {
				let result = self.unchecked_binary(target, operator, left, right);
				return self.checked(target, Helper::Check, vec![result], type_name, location);
			}
			_ => unreachable!("only arithmetic can overflow"),
		};
		self.checked(target, helper, vec![left, right], type_name, location)
	}

	/// BigInt operations stay exact up to the destination check, including a store
	/// back into a number. For powers even the computation of an overflow is bounded.
	fn wide_binary(
		&self,
		target: &Type,
		operator: BinaryOperator,
		left: Expression,
		right: Expression,
		overflow: &Overflow,
	) -> Expression {
		let result = match operator {
			BinaryOperator::Add => Expression::binary(Operator::Add, left, right),
			BinaryOperator::Subtract => Expression::binary(Operator::Subtract, left, right),
			BinaryOperator::Multiply => Expression::binary(Operator::Multiply, left, right),
			BinaryOperator::FloorDivide => helper_call(Helper::BigDivide, vec![left, right], false),
			BinaryOperator::FloorRemainder => {
				helper_call(Helper::BigRemainder, vec![left, right], false)
			}
			BinaryOperator::Power if *overflow == Overflow::Round => {
				let number = helper_call(Helper::RoundedBigPower, vec![left, right], false);
				return helper_call(Helper::Integer, vec![number], false);
			}
			BinaryOperator::Power if matches!(overflow, Overflow::Saturate | Overflow::None) => {
				helper_call(Helper::BoundedPower, vec![left, right], false)
			}
			BinaryOperator::Power if *overflow == Overflow::Wrap => {
				let Type::Integer(range) = target else {
					unreachable!("wrapped arithmetic requires an integer destination");
				};
				let width = Expression::BigInt((range.maximum - range.minimum + 1).to_string());
				helper_call(Helper::WrapPower, vec![left, right, width], false)
			}
			BinaryOperator::Power => {
				if let Overflow::Stop {
					type_name,
					location,
				} = overflow
				{
					let checked = self.checked(
						target,
						Helper::CheckedBigPower,
						vec![left, right],
						type_name,
						location,
					);
					return from_big(checked, target);
				}
				helper_call(Helper::BigPower, vec![left, right], false)
			}
			_ => unreachable!("integer arithmetic"),
		};
		self.wide_result(target, result, overflow)
	}

	fn wide_result(&self, target: &Type, result: Expression, overflow: &Overflow) -> Expression {
		let result = match overflow {
			Overflow::Impossible | Overflow::Round => result,
			Overflow::Wrap | Overflow::Saturate | Overflow::None => {
				let range = target
					.integer_range()
					.expect("validated integer destination");
				let helper = match overflow {
					Overflow::Saturate => Helper::Saturate,
					Overflow::None => Helper::TryInteger,
					_ => Helper::Wrap,
				};
				helper_call(
					helper,
					vec![
						result,
						Expression::BigInt(range.minimum.to_string()),
						Expression::BigInt(range.maximum.to_string()),
					],
					false,
				)
			}
			Overflow::Stop {
				type_name,
				location,
			} => self.checked(target, Helper::Check, vec![result], type_name, location),
		};
		if *overflow == Overflow::None && !wide(target) {
			// Number(undefined) would turn a missing result into NaN.
			helper_call(Helper::ToNumber, vec![result], false)
		} else {
			from_big(result, target)
		}
	}

	fn unchecked_binary(
		&mut self,
		target: &Type,
		operator: BinaryOperator,
		left: Expression,
		right: Expression,
	) -> Expression {
		let float = floating_result(target);
		let operator = match operator {
			BinaryOperator::Add => Operator::Add,
			BinaryOperator::Subtract => Operator::Subtract,
			BinaryOperator::Divide => Operator::Divide,
			BinaryOperator::Multiply if float => Operator::Multiply,
			// Only integer products lose the sign of zero.
			BinaryOperator::Multiply => {
				let product = Expression::binary(Operator::Multiply, left, right);
				return Expression::binary(Operator::Add, product, Expression::Integer(0));
			}
			BinaryOperator::Minimum | BinaryOperator::Maximum => {
				let callee = match operator {
					BinaryOperator::Minimum => tree::Callee::Minimum,
					_ => tree::Callee::Maximum,
				};
				return Expression::Call {
					callee,
					arguments: vec![left, right],
				};
			}
			BinaryOperator::Power if float => {
				return Expression::Call {
					callee: tree::Callee::Power,
					arguments: vec![left, right],
				};
			}
			BinaryOperator::Power => return helper_call(Helper::Power, vec![left, right], false),
			BinaryOperator::FloorDivide if float => {
				return helper_call(Helper::FloorDivide, vec![left, right], false);
			}
			// A nonintegral a/b is at least 1/|b| from an integer. Rounding
			// errs by at most |a/b| / 2^53, strictly less. Add 0 to remove -0.
			BinaryOperator::FloorDivide => {
				let quotient = Expression::Call {
					callee: tree::Callee::FloatFunction(FloatFunction::Floor),
					arguments: vec![Expression::binary(Operator::Divide, left, right)],
				};
				return Expression::binary(Operator::Add, quotient, Expression::Integer(0));
			}
			BinaryOperator::FloorRemainder => {
				return helper_call(Helper::FloorRemainder, vec![left, right], false);
			}
			BinaryOperator::Equal => return self.equality(Operator::Equal, left, right),
			BinaryOperator::NotEqual => return self.equality(Operator::NotEqual, left, right),
			BinaryOperator::Less => Operator::Less,
			BinaryOperator::LessOrEqual => Operator::LessOrEqual,
			BinaryOperator::Greater => Operator::Greater,
			BinaryOperator::GreaterOrEqual => Operator::GreaterOrEqual,
			BinaryOperator::FlagUnion => {
				return helper_call(Helper::FlagUnion, vec![left, right], false);
			}
			BinaryOperator::FlagDifference => {
				return helper_call(Helper::FlagDifference, vec![left, right], false);
			}
			BinaryOperator::FlagSubset => {
				return helper_call(Helper::FlagSubset, vec![left, right], false);
			}
			BinaryOperator::Concatenate => {
				self.concatenates = true;
				Operator::Concatenate
			}
			BinaryOperator::BitAnd
			| BinaryOperator::BitOr
			| BinaryOperator::BitXor
			| BinaryOperator::ShiftLeft
			| BinaryOperator::ShiftRight => unreachable!("handled with the bit width"),
			BinaryOperator::Includes => return read_string(Read::Includes, left, right),
			BinaryOperator::StartsWith => return read_string(Read::StartsWith, left, right),
			BinaryOperator::EndsWith => return read_string(Read::EndsWith, left, right),
			BinaryOperator::IndexOf | BinaryOperator::LastIndexOf => {
				unreachable!("handled with the optional integer representation")
			}
			BinaryOperator::KeyIndex
			| BinaryOperator::IsLive
			| BinaryOperator::SlotOf
			| BinaryOperator::Departures
			| BinaryOperator::FilledBytes => {
				unreachable!("handled as a construction")
			}
			BinaryOperator::UnitAt => return read_string(Read::Unit, left, right),
			BinaryOperator::CodeUnitAt => return read_string(Read::CodeUnit, left, right),
			BinaryOperator::CodePointAt => {
				return Expression::Call {
					callee: tree::Callee::FromCodePoint,
					arguments: vec![read_string(Read::CodePoint, left, right)],
				};
			}
		};
		Expression::binary(operator, left, right)
	}

	/// Each operand is a constant or a place, so reading a field never repeats a call.
	fn equality(&self, operator: Operator, left: Expression, right: Expression) -> Expression {
		let (Expression::Place(left_place), Expression::Place(right_place)) = (&left, &right)
		else {
			return Expression::binary(operator, left, right);
		};
		Self::compare(
			(operator, false),
			(left_place, self.place_type(left_place)),
			(right_place, self.place_type(right_place)),
		)
	}

	/// The flag tells that the values belong to two keys, where NaN is the same as itself.
	fn compare(
		(operator, keys): (Operator, bool),
		(left_place, left_type): (&Place, &Type),
		(right_place, right_type): (&Place, &Type),
	) -> Expression {
		if left_type.recursive_member() && right_type.recursive_member()
			|| tree::is_large(left_type, right_type, false)
		{
			let sides = [left_place, right_place].map(|place| Expression::Place(place.clone()));
			let [left, right] = sides;
			let sides = vec![left, right, Expression::Boolean(keys)];
			let same = helper_call(Helper::TreeEqual, sides, false);
			return if operator == Operator::Equal {
				same
			} else {
				same.negated()
			};
		}
		Self::compare_members(
			(operator, keys),
			(left_place, left_type),
			(right_place, right_type),
		)
	}

	/// The equality inside the function of two recursive or large types.
	pub fn compare_members(
		(operator, keys): (Operator, bool),
		(left_place, left_type): (&Place, &Type),
		(right_place, right_type): (&Place, &Type),
	) -> Expression {
		let scalar = left_type
			.shared(right_type)
			.any(|(member, _)| member.fields().is_none());
		let direct = || {
			let [left, right] =
				[left_place, right_place].map(|place| Expression::Place(place.clone()));
			if keys && left_type.float().is_some() && right_type.float().is_some() {
				return helper_call(Helper::SameFloat, vec![left, right], false);
			}
			scalar_equality(operator, (left, left_type), (right, right_type))
		};
		let mut result = scalar.then(direct);
		for (first, second) in left_type.shared_records(right_type) {
			let left = (left_place, left_type, first);
			let right = (right_place, right_type, second);
			let (left, right) = if first.value_type.accepts_for_equality(second.value_type) {
				(left, right)
			} else {
				(right, left)
			};
			result = Some(Self::record_equality((operator, keys), left, right, result));
		}
		result.unwrap_or_else(direct)
	}

	/// Read the accepting record's fields only after both kind tests succeed.
	fn record_equality(
		(operator, keys): (Operator, bool),
		(left, left_type, first): (&Place, &Type, fa_ir::Record),
		(right, right_type, second): (&Place, &Type, fa_ir::Record),
		otherwise: Option<Expression>,
	) -> Expression {
		let equal = operator == Operator::Equal;
		let kind = first.kind();
		let mut tests = Vec::new();
		if otherwise.is_none() {
			tests.extend(record_guard(left, left_type, kind, equal));
		}
		if left != right {
			tests.extend(record_guard(right, right_type, kind, equal));
		}
		if *first.value_type == Type::Bytes || first.value_type.key().is_some() {
			let is_bytes = *first.value_type == Type::Bytes;
			let side = |place: &Place| {
				let place = Expression::Place(place.clone());
				if is_bytes {
					place
				} else {
					tree::copied(place, first.value_type, true)
				}
			};
			let mut sides = vec![side(left), side(right)];
			let helper = if is_bytes {
				Helper::EqualBytes
			} else {
				if keys {
					sides.push(Expression::Boolean(true));
				}
				Helper::TableEqual
			};
			let test = helper_call(helper, sides, false);
			tests.push(if equal { test } else { test.negated() });
		}
		if let (Type::Array(left_item, _), Type::Array(right_item, _)) =
			(first.value_type, second.value_type)
		{
			let is_pool = first.value_type.is_pool();
			if !is_pool {
				tests.push(Expression::binary(
					operator,
					Expression::Length(Box::new(Expression::Place(left.clone()))),
					Expression::Length(Box::new(Expression::Place(right.clone()))),
				));
			}
			let body = Self::compare(
				(if is_pool { Operator::Equal } else { operator }, keys),
				(&tree::ITEM.into(), left_item),
				(&tree::PEER.into(), right_item),
			);
			let mut array = left.clone();
			array.path.push(fa_ir::PathStep::AsArray);
			let method = match equal {
				_ if is_pool => Iteration::Pair(right.clone()),
				true => Iteration::Every(right.clone()),
				false => Iteration::Some(right.clone()),
			};
			let test = Expression::Iterate {
				place: array,
				method,
				body: Box::new(body),
			};
			tests.push(if is_pool && !equal {
				test.negated()
			} else {
				test
			});
		}
		for (index, member) in first.fields.iter().enumerate() {
			if member.is_private() {
				continue;
			}
			let position = member
				.position_in(second.fields, index)
				.expect("validated field");
			let test = Self::compare(
				(operator, keys),
				(&field_place(left, first.offset + index), &member.value_type),
				(
					&field_place(right, second.offset + position),
					&second.fields[position].value_type,
				),
			);
			if !matches!(test, Expression::Boolean(_)) {
				tests.push(test);
			}
		}
		let compared = combine(tests, equal);
		let Some(other) = otherwise else {
			return compared;
		};
		if matches!(left_type.alternatives(), [_, Type::None]) {
			Expression::conditional(
				test_none(left, Operator::Equal),
				test_none(right, operator),
				compared,
			)
		} else {
			Expression::conditional(test_kind(left, left_type, kind), compared, other)
		}
	}

	/// The destination gives the bounds. The source type name is only for the message.
	fn checked(
		&self,
		target: &Type,
		helper: Helper,
		mut arguments: Vec<Expression>,
		type_name: &str,
		location: &Location,
	) -> Expression {
		arguments.push(Expression::String(type_name.to_string()));
		arguments.push(self.place(location));
		let Type::Integer(range) = target else {
			unreachable!("checked arithmetic requires an integer destination");
		};
		let explicit_bounds =
			*range != Range::INT53 || matches!(helper, Helper::Check | Helper::CheckedBigPower);
		if explicit_bounds {
			arguments.push(integer(range.minimum, range.wide));
			arguments.push(integer(range.maximum, range.wide));
		}
		helper_call(helper, arguments, explicit_bounds)
	}

	fn call(&mut self, call: &Call) -> Expression {
		if let Some(change) = call.array_change() {
			let place = change.place;
			let mut arguments = vec![Expression::Place(place.clone())];
			for index in change.indices {
				arguments.push(self.index(index));
			}
			if let Some(value) = change.value {
				let (_, item) = self
					.place_type(place)
					.sequence()
					.expect("validated sequence");
				arguments.push(match change.method {
					Builtin::ArrayAppend => self.spread(item, value),
					_ => {
						let stored = self.store(Receiver::Local(place.local), item, value);
						exact_key(self.place_type(place), item, stored)
					}
				});
			}
			return Expression::Call {
				callee: tree::Callee::Builtin(change.method),
				arguments,
			};
		}
		let operands = &call.arguments;
		let (callee, arguments) = match call.callee {
			Callee::Indirect(local) => {
				self.may_exceed_limit = true;
				let signature = self.function.signature(local);
				let pass = |(operand, parameter): (&Operand, &fa_ir::Parameter)| {
					let duration = duration(parameter.ownership, parameter.is_followed);
					self.passed(operand, &parameter.value_type, duration)
				};
				let arguments = operands
					.iter()
					.zip(&signature.parameters)
					.map(pass)
					.collect();
				(tree::Callee::Indirect(local), arguments)
			}
			Callee::Function(function) => {
				self.calls.push(function.index());
				let arguments = self.arguments(function, operands, false);
				(tree::Callee::Function(function), arguments)
			}
			Callee::Builtin(Builtin::Sleep) => {
				self.uses_tasks = true;
				let duration = self.index(&operands[0]);
				let helper = match call.blocks {
					true => tasks::Helper::Pause,
					false => tasks::Helper::Sleep,
				};
				(tree::Callee::Task(helper), vec![duration])
			}
			Callee::Builtin(builtin) if let Some(callee) = task_callee(builtin) => {
				self.uses_tasks = true;
				self.reads_closing |= builtin == Builtin::TaskIsClosing;
				let arguments = operands.iter().map(|operand| self.operand(operand));
				(callee, arguments.collect())
			}
			Callee::Builtin(builtin) if let Some(helper) = observers_helper(builtin) => {
				let arguments = operands.iter().map(|operand| self.operand(operand));
				return self.observers(helper, arguments.collect());
			}
			Callee::Builtin(builtin) => {
				let arguments = if self.needs_template(operands) {
					vec![self.joined(operands)]
				} else {
					operands
						.iter()
						.map(|operand| self.console_argument(operand))
						.collect()
				};
				(tree::Callee::Builtin(builtin), arguments)
			}
		};
		let result = Expression::Call { callee, arguments };
		if !self.can_wait(call.callee) || callee == tree::Callee::Task(tasks::Helper::Pause) {
			return result;
		}
		if call.blocks {
			return Expression::Call {
				callee: tree::Callee::Task(tasks::Helper::Block),
				arguments: vec![result],
			};
		}
		Expression::Wait(Box::new(result))
	}

	/// The items that an append takes from a collection, in the form that the receiver holds.
	fn spread(&self, target: &Type, source: &Operand) -> Expression {
		let mut place = source.place().expect("a validated source").clone();
		let (record, item) = (self.place_type(&place).collection()).expect("a validated source");
		let moves = matches!(source, Operand::Move(_)) && !converts_fields(item, target);
		let is_given = moves || tree::copied_records(item, target).next().is_none();
		let body = match is_given && !converts_number(item, target) {
			true => Expression::Place(tree::ITEM.into()),
			false => Expression::Copy {
				place: tree::ITEM.into(),
				target: target.clone(),
				exact: false,
			},
		};
		place
			.path
			.extend(fa_ir::PathStep::for_sequence(record.value_type));
		Expression::Iterate {
			place,
			method: Iteration::Append {
				takes: self.partial_move(source).is_some(),
			},
			body: Box::new(body),
		}
	}

	fn observers(&mut self, helper: Observed, arguments: Vec<Expression>) -> Expression {
		self.uses_observers = true;
		observers_call(helper, arguments)
	}

	/// The call receives the source of the path, then the steps from it. No identifier of Fa holds
	/// a `$`, so a step that is not a field has a name of its own.
	fn observed(&mut self, helper: Observed, path: &SourcePath) -> Expression {
		let mut arguments = vec![Expression::Place(path.source.clone())];
		arguments.extend(path.steps.iter().map(|step| match step {
			SourceStep::Field(name) => Expression::String(name.clone()),
			SourceStep::Length => Expression::String("$length".into()),
			SourceStep::Items => Expression::String("$items".into()),
			SourceStep::Present => Expression::String("$present".into()),
			SourceStep::Item(item @ Operand::Constant(_)) => self.operand(item),
			SourceStep::Item(item) if wide(&self.value_type(item)) => {
				observers_call(Observed::Key, vec![self.operand(item)])
			}
			SourceStep::Item(item) => self.operand(item),
		}));
		self.observers(helper, arguments)
	}

	fn can_wait(&self, callee: Callee) -> bool {
		match callee {
			Callee::Builtin(builtin) => builtin.is_async(),
			Callee::Function(id) => self.program.function(id).is_async,
			Callee::Indirect(local) => self.function.signature(local).is_async,
		}
	}

	/// The arguments are evaluated now and wait in an array for the first turn of the task.
	fn start(&mut self, start: &Start, is_detached: bool) -> Expression {
		self.uses_tasks = true;
		let helper = match is_detached {
			_ if start.is_action => tasks::Helper::Send,
			true => tasks::Helper::Detach,
			false => tasks::Helper::Start,
		};
		self.calls.push(start.function.index());
		(self.calls).extend(start.destructor.iter().map(|destructor| destructor.index()));
		Expression::Call {
			arguments: self.arguments(start.function, &start.arguments, true),
			callee: tree::Callee::Start {
				function: start.function,
				destructor: start.destructor,
				helper,
			},
		}
	}

	fn arguments(
		&self,
		function: FunctionId,
		operands: &[Operand],
		is_task: bool,
	) -> Vec<Expression> {
		let function = self.program.function(function);
		let pass = |(operand, parameter): (&Operand, &fa_ir::Local)| {
			let lasts = parameter.is_followed || is_task && is_mutable(parameter);
			let duration = duration(parameter.ownership, lasts);
			self.passed(operand, &parameter.value_type, duration)
		};
		operands.iter().zip(&function.locals).map(pass).collect()
	}

	fn console_argument(&self, operand: &Operand) -> Expression {
		let value_type = self.value_type(operand);
		let shown = shown(self.operand(operand), &value_type, TextContext::Top);
		if value_type.alternatives().contains(&Type::Float64) || wide(&value_type) {
			to_text(shown)
		} else {
			shown
		}
	}

	/// Bun prints at most 255 console arguments and interprets directives such as `%s`
	/// in a string followed by another argument. One joined string avoids both limits.
	fn needs_template(&self, arguments: &[Operand]) -> bool {
		let mut followed = arguments.iter().rev().skip(1);
		let may_format = |argument: &Operand| match argument {
			Operand::Constant(Constant::String(text)) => text.contains('%'),
			operand => contains_string(&self.value_type(operand)),
		};
		arguments.len() > 255 || followed.any(may_format)
	}

	/// The arguments of a console call as one template, separated by one space as the console
	/// separates them.
	fn joined(&self, arguments: &[Operand]) -> Expression {
		let mut parts = Vec::new();
		for (index, argument) in arguments.iter().enumerate() {
			if index > 0 {
				tree::push_text(&mut parts, " ");
			}
			let value = shown(
				self.operand(argument),
				&self.value_type(argument),
				TextContext::Top,
			);
			tree::push_value(&mut parts, value);
		}
		Expression::Template(parts)
	}

	fn place_type(&self, place: &Place) -> &'program Type {
		place.value_type(self.function).expect("validated place")
	}

	fn value_type(&self, operand: &Operand) -> Cow<'program, Type> {
		match operand {
			Operand::Gather(_) => unreachable!("a gathered argument uses the parameter type"),
			Operand::Constant(constant) => Cow::Owned(constant.value_type()),
			Operand::Place(place)
			| Operand::Copy(place)
			| Operand::Move(place)
			| Operand::Forward(place)
			| Operand::Borrow(place) => Cow::Borrowed(self.place_type(place)),
		}
	}

	/// The callee receives a place when it uses one for this duration, and a value otherwise.
	fn passed(&self, operand: &Operand, target: &Type, duration: Option<Duration>) -> Expression {
		match (operand, duration) {
			(Operand::Gather(parts), _) => Expression::Gather {
				parts: parts.clone(),
				item: target.sequence_item().expect("variadic items").clone(),
				mutable: duration.is_some(),
			},
			(Operand::Forward(place), _) => Expression::Forward(place.clone()),
			(Operand::Borrow(place) | Operand::Place(place), Some(duration)) => Expression::Loan {
				place: place.clone(),
				target: target.clone(),
				duration,
			},
			(_, Some(_)) => Expression::Boxed(Box::new(self.argument(operand, target))),
			(_, None) => self.argument(operand, target),
		}
	}

	fn argument(&self, operand: &Operand, target: &Type) -> Expression {
		let value = self.convert(operand, target);
		if let Operand::Copy(place) = operand
			&& tree::copied_records(self.place_type(place), target)
				.next()
				.is_some()
		{
			return tree::copied(value, target, false);
		}
		value
	}

	/// A part that leaves its owner must not be destroyed again with it.
	fn partial_move<'operand>(&self, operand: &'operand Operand) -> Option<&'operand Place> {
		match operand {
			Operand::Move(place) if !place.path.is_empty() && self.tracked[place.local.index()] => {
				Some(place)
			}
			_ => None,
		}
	}

	fn has_hidden_tag(&self, place: &Place) -> bool {
		let root = &self.function.local(place.local).value_type;
		tree::has_hidden_tag(place, root, self.hidden_tags[place.local.index()])
	}

	/// Reading the object itself drops the enclosing tag, even for a borrowed argument.
	fn convert(&self, operand: &Operand, target: &Type) -> Expression {
		if let Some(place) = self.partial_move(operand) {
			let value = self.convert(&Operand::Borrow(place.clone()), target);
			return Expression::Take(Box::new(value), vec![place.clone()]);
		}
		if let Some(place) = operand.place()
			&& converts_fields(self.place_type(place), target)
		{
			return Expression::Copy {
				place: place.clone(),
				target: target.clone(),
				exact: false,
			};
		}
		if let Some(place) = operand.place()
			&& self.has_hidden_tag(place)
		{
			let object = self.place_type(place);
			let Some(fields) = object.fields() else {
				return Expression::View {
					place: place.clone(),
					target: target.clone(),
				};
			};
			return Expression::Object(
				object.clone(),
				(0..fields.len()).map(|index| field(place, index)).collect(),
			);
		}
		assigned(
			self.operand(operand),
			&self.value_type(operand),
			target,
			self.rounds_integers,
		)
	}

	/// A store of a record read from a place copies it, unless no change can be seen through
	/// either name. A call argument needs a copy only when a field changes representation.
	fn store(&self, receiver: Receiver, target: &Type, operand: &Operand) -> Expression {
		let value = self.argument(operand, target);
		match operand {
			Operand::Place(place) => self.copy_for(receiver, target, place, value),
			Operand::Constant(_)
			| Operand::Gather(_)
			| Operand::Forward(_)
			| Operand::Copy(_)
			| Operand::Borrow(_)
			| Operand::Move(_) => value,
		}
	}

	fn copy_for(
		&self,
		receiver: Receiver,
		target: &Type,
		place: &Place,
		value: Expression,
	) -> Expression {
		// Any handle can change the contents of a cell.
		let is_common = place.path.contains(&fa_ir::PathStep::Contents);
		if tree::copied_records(self.place_type(place), target)
			.next()
			.is_some()
			&& (is_common
				|| !self.shares(receiver, place.local)
				|| converts_fields(self.place_type(place), target))
		{
			return tree::copied(value, target, false);
		}
		value
	}

	/// The rule of `design/javascript-output.md` (record sharing): a local shares when neither it
	/// nor its source is changed and it is not returned; a `return` shares unless it gives a
	/// parameter.
	fn shares(&self, receiver: Receiver, source: LocalId) -> bool {
		match receiver {
			Receiver::Local(local) => {
				!self.changed[local.index()]
					&& !self.returned[local.index()]
					&& !self.changed[source.index()]
			}
			Receiver::Caller => {
				source.index() >= self.function.parameter_count
					&& !self.function.is_reference(source)
					&& !self
						.function
						.mutable_modules()
						.any(|(module, _)| module == source)
			}
		}
	}

	/// String methods and array mutators require Number indices. An in-bounds
	/// index fits exactly even when the source has an explicit wide type.
	fn index(&self, operand: &Operand) -> Expression {
		represent(self.operand(operand), &self.value_type(operand), false)
	}

	fn operand(&self, operand: &Operand) -> Expression {
		match operand {
			Operand::Gather(_) => unreachable!("a gathered argument uses the parameter type"),
			Operand::Constant(Constant::BigInt(value)) => Expression::BigInt(value.to_string()),
			Operand::Constant(Constant::Integer(value)) => {
				integer(*value, !Range::INT53.contains(*value))
			}
			Operand::Constant(Constant::Float64(value)) => Expression::Float64(*value),
			Operand::Constant(Constant::Boolean(value)) => Expression::Boolean(*value),
			Operand::Constant(Constant::String(text)) => Expression::String(text.clone()),
			Operand::Constant(Constant::None) => Expression::Undefined,
			Operand::Place(place)
			| Operand::Copy(place)
			| Operand::Forward(place)
			| Operand::Borrow(place)
			| Operand::Move(place) => Expression::Place(place.clone()),
		}
	}
}

pub fn task_type(value_type: &Type) -> &TaskType {
	match value_type.unfold() {
		Type::Task(task) => task,
		_ => unreachable!("validated task"),
	}
}

fn is_mutable(local: &fa_ir::Local) -> bool {
	local.ownership == fa_ir::Ownership::Mutable
}

/// How long a call uses the place of an argument. `None` when it receives the value.
fn duration(ownership: fa_ir::Ownership, lasts: bool) -> Option<Duration> {
	match (ownership, lasts) {
		(fa_ir::Ownership::Mutable, true) => Some(Duration::Later),
		(fa_ir::Ownership::Mutable, false) => Some(Duration::Call),
		(_, true) => Some(Duration::ReadLater),
		(_, false) => None,
	}
}

fn observers_call(helper: Observed, arguments: Vec<Expression>) -> Expression {
	Expression::Call {
		callee: tree::Callee::Observers(helper),
		arguments,
	}
}

fn observers_helper(builtin: Builtin) -> Option<Observed> {
	Some(match builtin {
		Builtin::ObserverWatch => Observed::Watch,
		Builtin::ObserverDerive => Observed::Derive,
		Builtin::ObserverRefresh => Observed::Refresh,
		Builtin::ObserverEnd => Observed::Dispose,
		Builtin::WorkerRead => Observed::Look,
		_ => return None,
	})
}

/// What an operation on tasks or on the turns calls.
fn task_callee(builtin: Builtin) -> Option<tree::Callee> {
	let helper = match builtin {
		Builtin::TaskWait => tasks::Helper::Wait,
		Builtin::TaskResult => tasks::Helper::Result,
		Builtin::TaskCancel => tasks::Helper::Cancel,
		Builtin::TaskFirst => tasks::Helper::First,
		Builtin::TaskFirstFailed => tasks::Helper::FirstFailed,
		Builtin::TaskBegin => tasks::Helper::TakeTurn,
		Builtin::TaskTicket => tasks::Helper::Ticket,
		Builtin::TaskPark => tasks::Helper::Park,
		Builtin::TaskWake => tasks::Helper::Wake,
		Builtin::TaskYield => tasks::Helper::Yield,
		Builtin::TaskTurn => tasks::Helper::YieldIfLong,
		Builtin::TaskIsCancelled => tasks::Helper::IsCancelled,
		Builtin::TaskIsClosing => tasks::Helper::IsClosing,
		_ => return None,
	};
	Some(tree::Callee::Task(helper))
}

/// Number operations give a signed 32-bit word. Keep the low bits and restore
/// the receiver's sign. BigInt operations use the full width before an Int53 check.
fn word(target: &Type, result: Expression) -> Expression {
	let Type::Integer(range) = target else {
		unreachable!("validated bit operation")
	};
	let width = range.bit_width().expect("whole integer type");
	let signed = range.minimum < 0;
	if width > 32 {
		return Expression::Call {
			callee: if signed {
				tree::Callee::AsIntN
			} else {
				tree::Callee::AsUintN
			},
			arguments: vec![Expression::Integer(width.into()), result],
		};
	}
	if width == 32 {
		return if signed {
			result
		} else {
			Expression::binary(Operator::UnsignedShiftRight, result, Expression::Integer(0))
		};
	}
	if !signed {
		return Expression::binary(
			Operator::BitAnd,
			result,
			Expression::Integer(range.maximum.as_i128()),
		);
	}
	let shift = i128::from(32 - width);
	let extended = Expression::binary(Operator::ShiftLeft, result, Expression::Integer(shift));
	Expression::binary(Operator::ShiftRight, extended, Expression::Integer(shift))
}

/// Unsigned BigInts use the arithmetic shift on an already nonnegative value.
fn bit_operator(operator: BinaryOperator, target: &Type) -> Option<Operator> {
	Some(match operator {
		BinaryOperator::BitAnd => Operator::BitAnd,
		BinaryOperator::BitOr => Operator::BitOr,
		BinaryOperator::BitXor => Operator::BitXor,
		BinaryOperator::ShiftLeft => Operator::ShiftLeft,
		BinaryOperator::ShiftRight if matches!(target, Type::Integer(range) if range.minimum == 0 && !range.wide) => {
			Operator::UnsignedShiftRight
		}
		BinaryOperator::ShiftRight => Operator::ShiftRight,
		_ => return None,
	})
}

fn bounded_integer(value: Expression, source: &Type, range: Range) -> Expression {
	if source.alternative(Kind::Number) != Some(&Type::Integer(Range::INT53)) {
		return value;
	}
	helper_call(
		Helper::Integer,
		vec![
			value,
			integer(range.minimum, range.wide),
			integer(range.maximum, range.wide),
		],
		false,
	)
}

/// These products and negations preserve the sign of a zero.
fn floating_result(target: &Type) -> bool {
	target.float().is_some() || target.alternative(Kind::Number) == Some(&Type::Percentage)
}

fn scalar_equality(
	operator: Operator,
	(left, left_type): (Expression, &Type),
	(right, right_type): (Expression, &Type),
) -> Expression {
	let big = wide(left_type) || wide(right_type);
	let mut guards = Vec::new();
	let equal = operator == Operator::Equal;
	if distinct_numeric_kinds(left_type) || distinct_numeric_kinds(right_type) {
		let cross = left_type.shared(right_type).any(|(a, b)| {
			matches!((a, b), (Type::Integer(_), Type::Integer(_))) && a.kind() != b.kind()
		});
		if !cross {
			return Expression::binary(operator, left, right);
		}
		// Exclude a different numeric alternative before conversion. For
		// instance `1n` in Integer | BigInt never equals a fixed Int64.
		for (value, ty) in [(&left, left_type), (&right, right_type)] {
			if distinct_numeric_kinds(ty)
				&& let Expression::Place(place) = value
			{
				let other = if matches!(ty.alternative(Kind::Number), Some(Type::Integer(_))) {
					"bigint"
				} else {
					"number"
				};
				guards.push(Expression::binary(
					if equal {
						Operator::NotEqual
					} else {
						Operator::Equal
					},
					Expression::TypeOf(Box::new(Expression::Place(place.clone()))),
					Expression::String(other.into()),
				));
			}
		}
	}
	guards.push(Expression::binary(
		operator,
		represent(left, left_type, big),
		represent(right, right_type, big),
	));
	combine(guards, equal)
}

/// Only two fixed-width integer alternatives permit an equality across
/// representations. Other mixed unions use their kind to distinguish values.
fn distinct_numeric_kinds(value_type: &Type) -> bool {
	value_type.both_numeric_kinds() && !value_type.both_integer_kinds()
}

fn wide(value_type: &Type) -> bool {
	value_type.alternative(Kind::Wide).is_some()
}

fn integer(value: fa_ir::Integer, big: bool) -> Expression {
	if big {
		Expression::BigInt(value.to_string())
	} else {
		Expression::Integer(value.as_i128())
	}
}

fn from_big(value: Expression, target: &Type) -> Expression {
	if wide(target) {
		value
	} else {
		Expression::Call {
			callee: tree::Callee::Number,
			arguments: vec![value],
		}
	}
}

/// A search in a table reads every field of its keys, including those that a shared object hides.
fn exact_key(table: &Type, item: &Type, value: Expression) -> Expression {
	if table
		.key()
		.is_some_and(|key| key.records().next().is_some())
	{
		tree::copied(value, item, true)
	} else {
		value
	}
}

/// A record may be shared only when its numeric fields and the data of its members keep their
/// representation.
pub fn converts_fields(source: &Type, target: &Type) -> bool {
	converts_pair(source, target, &mut Vec::new())
}

fn converts_pair<'a>(
	source: &'a Type,
	target: &'a Type,
	recursive: &mut Vec<(&'a Type, &'a Type)>,
) -> bool {
	if source == target || recursive.contains(&(source, target)) {
		return false;
	}
	if source.recursive_member() && target.recursive_member() {
		recursive.push((source, target));
	}
	tree::copied_records(source, target).any(|(given, expected)| {
		if tree::inline_data(given.value_type) != tree::inline_data(expected.value_type) {
			return true;
		}
		if let (Type::Array(given, _), Type::Array(expected, _)) =
			(given.value_type, expected.value_type)
		{
			return converts_number(given, expected) || converts_pair(given, expected, recursive);
		}
		expected.fields.iter().enumerate().any(|(index, field)| {
			let position = field
				.position_in(given.fields, index)
				.expect("accepted field");
			let source = &given.fields[position].value_type;
			converts_number(source, &field.value_type)
				|| converts_pair(source, &field.value_type, recursive)
		})
	})
}

pub fn converts_number(source: &Type, target: &Type) -> bool {
	!target.both_numeric_kinds()
		&& (source.both_integer_kinds() || wide(source) != wide(target))
		&& source.numeric().is_some()
		&& target.numeric().is_some()
}

pub fn assigned(mut value: Expression, source: &Type, target: &Type, rounds: bool) -> Expression {
	if target.both_numeric_kinds() {
		// A store into a union preserves an existing representation. An
		// untyped constant can instead fit only the other alternative.
		if let Type::Integer(source_range) = source
			&& let Some(Type::Integer(expected)) = target.alternative(source.kind().unwrap())
			&& source_range.minimum == source_range.maximum
			&& !expected.contains(source_range.minimum)
		{
			return represent(value, source, !source_range.wide);
		}
		return value;
	}
	if rounds
		&& let Some(Type::Integer(range)) = target.numeric()
		&& *range != Range::INT53
	{
		value = bounded_integer(value, source, Range::INT53);
	}
	if target.numeric().is_some() {
		represent(value, source, wide(target))
	} else {
		value
	}
}

/// Convert only the integer alternative of a union. A literal always gets the
/// right spelling directly, even when it lies outside the safe number range.
fn represent(value: Expression, source: &Type, big: bool) -> Expression {
	if (!source.both_numeric_kinds() && wide(source) == big) || source.numeric().is_none() {
		return value;
	}
	if let Expression::Integer(number) = value {
		return Expression::BigInt(number.to_string());
	}
	if matches!(source, Type::Union(_)) {
		return helper_call(
			if big {
				Helper::ToBigInt
			} else {
				Helper::ToNumber
			},
			vec![value],
			false,
		);
	}
	Expression::Call {
		callee: if big {
			tree::Callee::BigInt
		} else {
			tree::Callee::Number
		},
		arguments: vec![value],
	}
}

/// A `Float32` operation is the `Float64` operation rounded to the nearest binary32 value, where
/// its destination is a `Float32`.
fn rounded(target: &Type, result: Expression) -> Expression {
	if target.float() != Some(&Type::Float32) {
		return result;
	}
	Expression::Call {
		callee: tree::Callee::RoundToFloat32,
		arguments: vec![result],
	}
}

fn to_text(value: Expression) -> Expression {
	Expression::Call {
		callee: tree::Callee::String,
		arguments: vec![value],
	}
}

fn flag_names(value: Expression, paths: &[String]) -> Expression {
	let names = Expression::Object(
		Type::dynamic_array(Type::String),
		paths.iter().cloned().map(Expression::String).collect(),
	);
	helper_call(Helper::FlagNames, vec![value, names], false)
}

/// The helper that wraps the result of numbers without `BigInt` when it fits.
fn wrapping(operator: BinaryOperator) -> Option<Helper> {
	Some(match operator {
		BinaryOperator::Add => Helper::WrapAdd,
		BinaryOperator::Subtract => Helper::WrapSubtract,
		BinaryOperator::Multiply => Helper::WrapMultiply,
		_ => return None,
	})
}

fn helper_call(helper: Helper, arguments: Vec<Expression>, explicit_bounds: bool) -> Expression {
	Expression::Call {
		callee: tree::Callee::Helper {
			helper,
			explicit_bounds,
		},
		arguments,
	}
}

fn read_string(read: Read, text: Expression, argument: Expression) -> Expression {
	Expression::ReadString {
		read,
		text: Box::new(text),
		argument: Box::new(argument),
	}
}

fn field(place: &Place, index: usize) -> Expression {
	Expression::Place(field_place(place, index))
}

fn field_place(place: &Place, index: usize) -> Place {
	let mut field = place.clone();
	field.push_field(index);
	field
}

fn record_guard(place: &Place, value_type: &Type, kind: Kind, equal: bool) -> Option<Expression> {
	let test = match value_type.alternatives() {
		[_] => return None,
		[_, Type::None] => test_none(place, Operator::NotEqual),
		_ => test_kind(place, value_type, kind),
	};
	Some(if equal { test } else { test.negated() })
}

pub(crate) fn test_kind(place: &Place, value_type: &Type, kind: Kind) -> Expression {
	let value = || Expression::Place(place.clone());
	let has = |kind| value_type.alternative(kind).is_some();
	let bytes = || Expression::Call {
		callee: tree::Callee::IsBytes,
		arguments: vec![value()],
	};
	let array = || Expression::Call {
		callee: tree::Callee::IsArray,
		arguments: vec![value()],
	};
	let is_task = || Expression::Call {
		callee: tree::Callee::Task(tasks::Helper::IsTask),
		arguments: vec![value()],
	};
	let is_observer = || observers_call(Observed::IsObserver, vec![value()]);
	let type_of = |name: &str| {
		Expression::binary(
			Operator::Equal,
			Expression::TypeOf(Box::new(value())),
			Expression::String(name.into()),
		)
	};
	let tagged = value_type
		.alternatives()
		.iter()
		.any(|member| matches!(member, Type::Tagged(_)));
	match kind {
		Kind::Tagged(tag) => Expression::binary(
			Operator::Equal,
			Expression::Tag {
				place: place.clone(),
				optional: value_type.has_none(),
			},
			Expression::TagIdentifier(tag.into()),
		),
		Kind::Number | Kind::Pointer => type_of("number"),
		Kind::Wide => type_of("bigint"),
		Kind::String => type_of("string"),
		Kind::Selection => unreachable!("selections cannot appear in Fa unions"),
		Kind::Function => type_of("function"),
		Kind::Task if value_type.records().next().is_some() || has(Kind::Observer) => is_task(),
		Kind::Observer if value_type.records().next().is_some() || has(Kind::Task) => is_observer(),
		Kind::Task | Kind::Observer | Kind::Source | Kind::Cell => type_of("object"),
		Kind::Boolean => type_of("boolean"),
		Kind::None => test_none(place, Operator::Equal),
		Kind::Bytes => bytes(),
		Kind::Set | Kind::Map => Expression::binary(
			Operator::Equal,
			Expression::TableKind(place.clone()),
			Expression::Boolean(kind == Kind::Map),
		),
		Kind::Tuple if has(Kind::Set) || has(Kind::Map) => combine(
			vec![
				array(),
				Expression::binary(
					Operator::Equal,
					Expression::TableKind(place.clone()),
					Expression::Undefined,
				),
			],
			true,
		),
		Kind::Tuple
			if has(Kind::Object)
				|| has(Kind::Bytes)
				|| has(Kind::Task)
				|| has(Kind::Observer)
				|| tagged =>
		{
			array()
		}
		Kind::Object
			if tagged
				|| has(Kind::Task)
				|| has(Kind::Observer)
				|| has(Kind::Bytes)
				|| has(Kind::Tuple)
				|| has(Kind::Set)
				|| has(Kind::Map) =>
		{
			let mut tests = Vec::new();
			if value_type
				.alternatives()
				.iter()
				.any(|member| member.fields().is_none())
			{
				tests.push(type_of("object"));
			}
			if tagged {
				tests.push(Expression::binary(
					Operator::Equal,
					Expression::Tag {
						place: place.clone(),
						optional: false,
					},
					Expression::Undefined,
				));
			}
			if has(Kind::Bytes) {
				tests.push(bytes().negated());
			}
			if has(Kind::Task) {
				tests.push(is_task().negated());
			}
			if has(Kind::Observer) {
				tests.push(is_observer().negated());
			}
			if has(Kind::Tuple) || has(Kind::Set) || has(Kind::Map) {
				tests.push(array().negated());
			}
			combine(tests, true)
		}
		Kind::Tuple | Kind::Object => type_of("object"),
	}
}

fn test_none(place: &Place, operator: Operator) -> Expression {
	Expression::binary(
		operator,
		Expression::Place(place.clone()),
		Expression::Undefined,
	)
}

/// A balanced tree keeps the expression depth logarithmic in the number of fields.
fn combine(mut tests: Vec<Expression>, equal: bool) -> Expression {
	match tests.len() {
		0 => Expression::Boolean(equal),
		1 => tests.pop().unwrap(),
		count => {
			let right = tests.split_off(count / 2);
			let operator = if equal { Operator::And } else { Operator::Or };
			Expression::binary(operator, combine(tests, equal), combine(right, equal))
		}
	}
}

/// Whether the value is an object, or `none`.
fn is_object(value_type: &Type) -> bool {
	let mut records = value_type.records();
	records
		.next()
		.is_some_and(|record| record.kind() == Kind::Object)
		&& records.next().is_none()
}

fn holds_member_data(value_type: &Type) -> bool {
	value_type.alternatives().iter().any(|member| match member {
		Type::Recursive(_) => true,
		Type::Array(item, _) | Type::Set(item) | Type::Map(item) => holds_member_data(item),
		_ => {
			tree::inline_data(member)
				|| member.fields().is_some_and(|fields| {
					fields
						.iter()
						.any(|field| holds_member_data(&field.value_type))
				})
		}
	})
}

fn contains_string(value_type: &Type) -> bool {
	value_type.alternatives().iter().any(|member| match member {
		Type::String | Type::Recursive(_) => true,
		Type::Array(item, _) | Type::Set(item) | Type::Map(item) => contains_string(item),
		_ if let Some(fields) = member.fields() => fields
			.iter()
			.any(|field| contains_string(&field.value_type)),
		_ => false,
	})
}

enum TextContext<'a> {
	Top,
	Field,
	Data(&'a str),
}

fn framed(before: &str, value: Expression, after: &str) -> Expression {
	let mut parts = Vec::new();
	tree::push_text(&mut parts, before);
	tree::push_value(&mut parts, value);
	tree::push_text(&mut parts, after);
	Expression::Template(parts)
}

/// Branch by kind only for alternatives that need their own printed form.
pub(super) fn layout_text(ty: &Type) -> Expression {
	shown(Expression::Place(tree::ITEM.into()), ty, TextContext::Field)
}

fn shown(value: Expression, value_type: &Type, context: TextContext<'_>) -> Expression {
	let inside_record = !matches!(context, TextContext::Top);
	let none = || Expression::String("none".into());
	let place = match &value {
		Expression::Undefined => return none(),
		Expression::Place(place) => place,
		_ => return value,
	};
	let plain = *value_type == Type::None
		|| value_type.alternatives().iter().any(|member| match member {
			Type::Function(_)
			| Type::Task(_)
			| Type::Observer
			| Type::Cell(_)
			| Type::Pointer
			| Type::Fields(_)
			| Type::Enumeration(_)
			| Type::Float32
			| Type::Percentage
			| Type::None => false,
			_ if member.fields().is_some() => false,
			Type::String => !inside_record,
			_ => true,
		});
	let mut result = plain.then(|| {
		if value_type.has_none() {
			Expression::binary(Operator::Coalesce, Expression::Place(place.clone()), none())
		} else {
			Expression::Place(place.clone())
		}
	});
	let mut branch = |kind, text| {
		result = Some(match result.take() {
			None => text,
			Some(other) => Expression::conditional(test_kind(place, value_type, kind), text, other),
		});
	};
	for number in value_type.alternatives() {
		match number {
			Type::Function(_) => branch(Kind::Function, Expression::String("<function>".into())),
			Type::Task(_) => branch(Kind::Task, Expression::String("<Task>".into())),
			Type::Observer => branch(Kind::Observer, Expression::String("<Subscription>".into())),
			Type::Cell(_) => branch(Kind::Cell, Expression::String("<shared>".into())),
			Type::Pointer => branch(Kind::Pointer, Expression::String("<pointer>".into())),
			flags @ Type::Fields(paths) => branch(
				flags.kind().unwrap(),
				helper_call(
					Helper::FlagText,
					vec![flag_names(Expression::Place(place.clone()), paths)],
					false,
				),
			),
			Type::Enumeration(members) => branch(
				Kind::Number,
				Expression::MemberName(members.clone(), Box::new(Expression::Place(place.clone()))),
			),
			Type::Float32 | Type::Percentage => {
				let helper = if *number == Type::Percentage {
					Helper::PercentageText
				} else {
					Helper::Float32Text
				};
				branch(
					Kind::Number,
					helper_call(helper, vec![Expression::Place(place.clone())], false),
				);
			}
			_ => {}
		}
	}
	if inside_record && value_type.alternatives().contains(&Type::String) {
		branch(
			Kind::String,
			helper_call(Helper::Quote, vec![Expression::Place(place.clone())], false),
		);
	}
	// Only object data follows a space. Keep that branch apart so the
	// parentheses can surround the whole choice of the other alternatives.
	let mut object = None;
	for record in value_type.records() {
		let text = match value_type
			.alternatives()
			.iter()
			.find(|ty| ty.kind() == Some(record.kind()))
		{
			Some(Type::Recursive(edge)) => helper_call(
				Helper::TreeText,
				vec![
					Expression::Layout(edge.key()),
					Expression::Place(place.clone()),
				],
				false,
			),
			_ => record_text(place, record, inside_record),
		};
		if matches!(context, TextContext::Data(_)) && record.kind() == Kind::Object {
			object = Some(text);
		} else {
			branch(record.kind(), text);
		}
	}
	if !plain && value_type.has_none() {
		result = Some(match result {
			Some(text) => Expression::conditional(test_none(place, Operator::Equal), none(), text),
			None => none(),
		});
	}
	let TextContext::Data(tag) = context else {
		return result.expect("printable alternative");
	};
	let other = result.map(|text| framed(&format!("{tag}("), text, ")"));
	let Some(object) = object else {
		return other.expect("member data");
	};
	let text = framed(&format!("{tag} "), object, "");
	match other {
		Some(other) => {
			Expression::conditional(test_kind(place, value_type, Kind::Object), text, other)
		}
		None => text,
	}
}

fn record_text(place: &Place, record: fa_ir::Record, inside_record: bool) -> Expression {
	if *record.value_type == Type::Bytes {
		return helper_call(
			Helper::BytesText,
			vec![Expression::Place(place.clone())],
			false,
		);
	}
	if let Some(item) = record.value_type.sequence_item() {
		let body = shown(
			Expression::Place(tree::ITEM.into()),
			item,
			TextContext::Field,
		);
		let mut sequence = place.clone();
		sequence
			.path
			.push(fa_ir::PathStep::for_sequence(record.value_type).unwrap());
		return framed(
			"[",
			Expression::Iterate {
				place: sequence,
				method: Iteration::Join,
				body: Box::new(body),
			},
			"]",
		);
	}
	let fields = record.fields;
	if let Type::Tagged(member) = record.value_type {
		if member.is_transparent() {
			let context = if inside_record {
				TextContext::Field
			} else {
				TextContext::Top
			};
			return to_text(shown(
				field(place, record.offset),
				&fields[0].value_type,
				context,
			));
		}
		let tag = fa_ir::tag_label(&member.tag);
		return match fields.first() {
			Some(data) => shown(
				field(place, record.offset),
				&data.value_type,
				TextContext::Data(tag),
			),
			None => Expression::String(tag.into()),
		};
	}
	if record.is_range() {
		return range_text(place, record.offset);
	}
	if fields.iter().all(fa_ir::Field::is_private) {
		return Expression::String("{}".into());
	}
	let tuple = fa_ir::is_tuple(fa_ir::field_names(fields));
	let mut parts = Vec::new();
	tree::push_text(&mut parts, if tuple { "(" } else { "{ " });
	for (position, (index, member)) in fields
		.iter()
		.enumerate()
		.filter(|(_, field)| !field.is_private())
		.enumerate()
	{
		if position > 0 {
			tree::push_text(&mut parts, ", ");
		}
		if !tuple {
			tree::push_text(&mut parts, &format!("{} = ", member.name));
		}
		tree::push_value(
			&mut parts,
			shown(
				field(place, record.offset + index),
				&member.value_type,
				TextContext::Field,
			),
		);
	}
	tree::push_text(&mut parts, if tuple { ")" } else { " }" });
	Expression::Template(parts)
}

fn range_text(place: &Place, offset: usize) -> Expression {
	let empty = || Expression::String("".into());
	let end = field_place(place, offset + 1);
	let start = Expression::binary(Operator::Coalesce, field(place, offset), empty());
	let inclusive = Expression::conditional(
		field(place, offset + 2),
		Expression::String("=".into()),
		empty(),
	);
	let mut tail = Vec::new();
	tree::push_value(&mut tail, inclusive);
	tree::push_value(&mut tail, Expression::Place(end.clone()));
	let mut parts = Vec::new();
	tree::push_value(&mut parts, start);
	tree::push_text(&mut parts, "..");
	tree::push_value(
		&mut parts,
		Expression::conditional(
			test_none(&end, Operator::Equal),
			empty(),
			Expression::Template(tail),
		),
	);
	Expression::Template(parts)
}
