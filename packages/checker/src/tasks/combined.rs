//! `Task.all`, `Task.any` and `Task.settled`: each one is a task that owns the others and waits
//! for them. Its end cancels those that still run.

use fa_parser::SourceSpan;

use crate::check::{Checker, checked_body};
use crate::checked::{
	Block, Builtin, Callee, ComparisonOperator, ExpressionKind, Integer, LocalId, Statement,
	TaskId, TaskType, Type,
};
use crate::codes;
use crate::scopes::{Body, Cover, LocalKind, ReturnRule};
use crate::syntax::{self, View};
use crate::values::{Effects, Value, Wants};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Combinator {
	All,
	Any,
	Settled,
}

impl Combinator {
	pub(super) fn named(name: &str) -> Option<Self> {
		Some(match name {
			"all" => Self::All,
			"any" => Self::Any,
			"settled" => Self::Settled,
			_ => return None,
		})
	}
}

/// The tasks to combine: a parameter of the function that does it.
struct Tasks {
	local: LocalId,
	task: TaskType,
	/// The type of a handle.
	handle: Type,
	can_be_cancelled: bool,
	can_be_absent: bool,
	span: SourceSpan,
}

impl<'tree> Checker<'tree> {
	pub(super) fn combine(
		&mut self,
		body: &mut Body<'tree>,
		(combinator, name): (Combinator, &str),
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let name = format!("Task.{name}");
		let argument = self.single_argument(&name, span, arguments, "tasks")?;
		let wants = self.common_task(body, argument);
		let given = self.value(body, argument, wants)?;
		let item = self.types.array_item(given.value_type());
		let Some(handle @ Type::Task(id)) = item else {
			let ty = self.type_name(given.value_type());
			let message = format!("`{name}` takes an array of tasks of one type, not {ty}");
			self.error(codes::TYPE_MISMATCH, message, given.span());
			return None;
		};
		let can_be_cancelled = !self.is_fresh(body, &given.expression);
		let can_be_absent = given.side().interval.minimum < Integer::ONE;
		self.owner_task((given, span), None, |checker, inner, local| {
			let tasks = Tasks {
				local,
				task: checker.types.task(id),
				handle,
				can_be_cancelled,
				can_be_absent,
				span,
			};
			match combinator {
				Combinator::All => checker.every_result(inner, &tasks),
				Combinator::Any => checker.first_outcome(inner, &tasks),
				Combinator::Settled => checker.every_outcome(inner, &tasks),
			}
		})
	}

	/// A handle has the type of the task that it names. One that this code made can become the
	/// task of another type, which waits for the first one.
	pub(crate) fn converted_task(
		&mut self,
		body: &Body<'tree>,
		given: Value,
		expected: TaskId,
	) -> Option<Value> {
		let (span, ty) = (given.span(), Type::Task(expected));
		let wanted = self.types.task(expected);
		if !self.is_fresh(body, &given.expression) {
			let message = format!(
				"This task was received as {}. Give it the type {} where it starts",
				self.type_name(given.value_type()),
				self.type_name(ty),
			);
			self.error(codes::TYPE_MISMATCH, message, span);
			return None;
		}
		self.owner_task((given, span), Some(wanted), |checker, inner, local| {
			let task = checker.local_value(inner, local, span)?.expression;
			let outcome = checker.join_task(inner, task, false, span)?;
			if wanted.result == Type::Void {
				return Some(outcome);
			}
			checker.typed(inner, outcome, Wants::Type(wanted.result), false)
		})
	}

	/// A task that owns the tasks it waits for, with the outcomes that it was asked for or else
	/// its own.
	fn owner_task(
		&mut self,
		(given, span): (Value, SourceSpan),
		wanted: Option<TaskType>,
		wait: impl FnOnce(&mut Self, &mut Body<'tree>, LocalId) -> Option<Value>,
	) -> Option<Value> {
		let ty = given.value_type();
		let mut inner = Body::new(ReturnRule::NotWritten);
		inner.is_async = true;
		let local = (inner.declare("", span, LocalKind::Parameter, Some(ty))).ok()?;
		let output =
			self.wrapper_operation(&mut inner, |checker, inner| wait(checker, inner, local))?;
		let TaskType { result, errors } = wanted.unwrap_or(TaskType {
			result: output.value_type(),
			errors: inner.errors,
		});
		inner.errors = errors;
		let mut checked = checked_body(inner, output.into_block().block)?;
		checked.locals[0].is_taken = true;
		let function = self.generated_function("join", span, 1, result, checked);
		let call = ExpressionKind::Call {
			callee: Callee::Function(function),
			arguments: vec![given.expression],
		};
		let call = Value::new(call, result, span).expression;
		let ty = self.types.task_type(result, errors);
		let effects = given.effects.then(Effects::effect(false, true));
		let kind = ExpressionKind::Start {
			call: Box::new(call),
			is_action: false,
		};
		Some(Value::new(kind, ty, span).with(None, effects))
	}

	/// The type that can hold every task of a literal, when they differ.
	fn common_task(&mut self, body: &Body<'tree>, argument: usize) -> Wants {
		let View::List(items) = syntax::view(self.tree, argument) else {
			return Wants::Value;
		};
		let mut tasks = Vec::new();
		for &item in items {
			match self.probe_type(body, item) {
				Some(Type::Task(id)) => tasks.push(self.types.task(id)),
				_ => return Wants::Value,
			}
		}
		if tasks.windows(2).all(|pair| pair[0] == pair[1])
			|| tasks.iter().any(|task| !task.result.has_values())
		{
			return Wants::Value;
		}
		let result = self.types.union(tasks.iter().map(|task| task.result));
		let errors = self.types.union(tasks.iter().map(|task| task.errors));
		let task = self.types.task_type(result, errors);
		Wants::Type(self.types.array(task))
	}

	fn every_result(&mut self, body: &mut Body<'tree>, tasks: &Tasks) -> Option<Value> {
		let span = tasks.span;
		let has_results = tasks.task.result.has_values();
		let mut statements = Vec::new();
		if !has_results || tasks.can_be_cancelled || tasks.task.errors != Type::Never {
			let failed =
				self.ended_position(body, Builtin::TaskFirstFailed, tasks, &mut statements)?;
			let zero = Value::integer(Integer::ZERO, failed.value_type(), span);
			let is_failure = [ComparisonOperator::GreaterOrEqual];
			let is_failure = self.compared(vec![failed.clone(), zero], &is_failure, span)?;
			let failure = self.outcome_at(body, tasks, failed, tasks.can_be_cancelled)?;
			let kind = ExpressionKind::If {
				condition: Box::new(is_failure.expression),
				then_block: Block {
					statements: vec![Statement::Expression(failure.expression)],
					result: None,
				},
				else_block: None,
			};
			let test = Value::new(kind, Type::Void, span);
			statements.push(Statement::Expression(test.expression));
		}
		let mut results = None;
		if has_results {
			let result = tasks.task.result;
			let array = self.fold_tasks(body, tasks, result, |checker, body, position| {
				checker.outcome_at(body, tasks, position, false)
			})?;
			results = Some(Box::new(array.expression));
		}
		let ty = (results.as_ref()).map_or(Type::Void, |results| results.value_type);
		let block = Block {
			statements,
			result: results,
		};
		Some(Value::new(ExpressionKind::Sequence(block), ty, span))
	}

	fn first_outcome(&mut self, body: &mut Body<'tree>, tasks: &Tasks) -> Option<Value> {
		let span = tasks.span;
		let mut statements = Vec::new();
		if tasks.can_be_absent {
			let all = self.local_value(body, tasks.local, span)?;
			let length = self.length(all, span);
			let zero = Value::integer(Integer::ZERO, length.value_type(), span);
			let is_empty = self.compared(vec![length, zero], &[ComparisonOperator::Equal], span)?;
			let cancelled = self.cancelled(span)?;
			self.fails(body, cancelled.value_type(), None, span)?;
			let kind = ExpressionKind::If {
				condition: Box::new(is_empty.expression),
				then_block: cancelled.thrown(span).into_block().block,
				else_block: None,
			};
			let test = Value::new(kind, Type::Void, span);
			statements.push(Statement::Expression(test.expression));
		}
		let first = self.ended_position(body, Builtin::TaskFirst, tasks, &mut statements)?;
		let outcome = self.outcome_at(body, tasks, first, tasks.can_be_cancelled)?;
		let ty = outcome.value_type();
		let mut block = outcome.into_block().block;
		block.statements.splice(..0, statements);
		Some(Value::new(ExpressionKind::Sequence(block), ty, span))
	}

	/// A task without a result gives `none`.
	fn every_outcome(&mut self, body: &mut Body<'tree>, tasks: &Tasks) -> Option<Value> {
		let span = tasks.span;
		let mut members = vec![match tasks.task.result {
			result if result.has_values() => result,
			_ => Type::None,
		}];
		members.push(tasks.task.errors);
		if tasks.can_be_cancelled {
			members.push(self.cancelled(span)?.value_type());
		}
		let outcome = self.types.union(members);
		self.fold_tasks(body, tasks, outcome, |checker, body, position| {
			let cover = Cover::Catch {
				errors: Type::Never,
				failures: Box::default(),
			};
			let (value, errors, _) = checker.covered(body, cover, |checker, body| {
				checker.outcome_at(body, tasks, position, tasks.can_be_cancelled)
			})?;
			let mut first = value.into_block().block;
			if first.result.is_none() {
				let none = Value::new(ExpressionKind::None, Type::None, span);
				first.result = Some(Box::new(none.expression));
			}
			checker.joined_block(body, &mut first, outcome)?;
			if errors == Type::Never {
				return Some(Value::new(ExpressionKind::Sequence(first), outcome, span));
			}
			let error = body.temporary(span, errors)?;
			let caught = Value::new(ExpressionKind::Local(error), errors, span);
			let mut handler = caught.into_block().block;
			checker.joined_block(body, &mut handler, outcome)?;
			let kind = ExpressionKind::Catch {
				body: first,
				error,
				handler,
			};
			Some(Value::new(kind, outcome, span))
		})
	}

	/// Waits until one of the tasks has ended in this way, and holds its position.
	fn ended_position(
		&mut self,
		body: &mut Body<'tree>,
		wait: Builtin,
		tasks: &Tasks,
		statements: &mut Vec<Statement>,
	) -> Option<Value> {
		let ty = Type::Integer(self.integer());
		let place = self.local_value(body, tasks.local, tasks.span)?.expression;
		let call = ExpressionKind::Call {
			callee: Callee::Builtin(wait),
			arguments: vec![place],
		};
		let mut value = Value::new(call, ty, tasks.span).expression;
		self.mark_awaited(&mut value);
		let local = body.temporary(tasks.span, ty)?;
		statements.push(Statement::Declare { local, value });
		Some(Value::new(ExpressionKind::Local(local), ty, tasks.span))
	}

	fn outcome_at(
		&mut self,
		body: &mut Body<'tree>,
		tasks: &Tasks,
		position: Value,
		can_be_cancelled: bool,
	) -> Option<Value> {
		let span = tasks.span;
		let all = self.local_value(body, tasks.local, span)?;
		let place = Value::array_read(all, None, position, tasks.handle, span);
		self.join_task(body, place.expression, can_be_cancelled, span)
	}

	/// The array of the values that each task gives, in order.
	fn fold_tasks(
		&mut self,
		body: &mut Body<'tree>,
		tasks: &Tasks,
		item: Type,
		read: impl FnOnce(&mut Self, &mut Body<'tree>, Value) -> Option<Value>,
	) -> Option<Value> {
		let span = tasks.span;
		let ty = self.types.array(item);
		let empty = Value::new(ExpressionKind::Array(Vec::new()), ty, span);
		let all = self.local_value(body, tasks.local, span)?;
		self.fold_collection(body, all, empty, |checker, body, _, output, _, position| {
			let value = read(checker, body, position)?;
			let push = crate::array_methods::Change::Push;
			let push = push.call(vec![output, value], Type::Void, span);
			Some(push.into_block().block)
		})
	}
}
