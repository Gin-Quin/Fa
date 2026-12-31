//! Async code and tasks: what an `await` waits for, and the types it reads.

mod actions;
mod builtins;
mod combined;
mod fresh;
mod owned;
mod starts;
mod waits;

pub(crate) use builtins::call;
pub(crate) use owned::INSTANCE;
pub(crate) use waits::Shared;

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{Block, Callee, Expression, ExpressionKind, FunctionId, Statement, Type};
use crate::codes;
use crate::functions::FunctionEntry;
use crate::scopes::{Body, ReturnRule};
use crate::statements::initialize;
use crate::syntax::{self, View};
use crate::values::{Value, Wants};

impl<'tree> Checker<'tree> {
	/// `Task<T>`, or `Task<T> throws E`.
	pub(crate) fn written_task(
		&mut self,
		arguments: &[usize],
		errors: Option<usize>,
		span: SourceSpan,
	) -> Option<Type> {
		let &[result] = arguments else {
			self.error(
				codes::UNKNOWN_TYPE,
				"`Task` needs one result type, as in `Task<Integer>`",
				span,
			);
			return None;
		};
		let result = self.written_type(result, true)?;
		let errors = match errors {
			Some(errors) => self.declared_errors(errors)?,
			None => Type::Never,
		};
		Some(self.types.task_type(result, errors))
	}

	/// `await` of a call of an async function, or of a task.
	pub(crate) fn await_expression(
		&mut self,
		body: &mut Body<'tree>,
		operand: usize,
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		if !body.is_async {
			self.misplaced_await(body, span);
			return None;
		}
		body.waits = true;
		let is_call = matches!(
			syntax::view(self.tree, operand),
			View::Call { .. } | View::SafeAccess { .. }
		);
		let wants = if is_call { wants } else { Wants::Operand };
		let mut value = self.expression(body, operand, wants)?;
		let is_awaited = is_call && self.mark_awaited(&mut value.expression);
		if !value.effects.completes {
			return Some(value.at(span));
		}
		if is_awaited {
			self.waited(body, span)?;
			return Some(value.at(span));
		}
		let Type::Task(_) = value.value_type() else {
			self.not_awaited(&value);
			return None;
		};
		self.outcome(body, value, span)
	}

	/// Waits for a task and takes its result. The handle stays in a local until then.
	fn outcome(&mut self, body: &mut Body<'tree>, value: Value, span: SourceSpan) -> Option<Value> {
		let can_be_cancelled = !self.is_fresh(body, &value.expression);
		self.waited(body, span)?;
		let effects = value.effects;
		let handle = body.temporary(span, value.value_type())?;
		let (declaration, _) = initialize(self, body, handle, value, None);
		let task = self.local_value(body, handle, span)?.expression;
		let outcome = self.join_task(body, task, can_be_cancelled, span)?;
		let mut block = outcome.into_block();
		block.prepend(declaration, effects);
		Some(block.into_value(span))
	}

	/// Waits for the task of this place, then gives its result or fails with its error.
	fn join_task(
		&mut self,
		body: &mut Body<'tree>,
		place: Expression,
		can_be_cancelled: bool,
		span: SourceSpan,
	) -> Option<Value> {
		let Type::Task(id) = place.value_type else {
			return None;
		};
		let task = self.types.task(id);
		let cancelled = match can_be_cancelled {
			true => Some(self.cancelled(span)?.expression),
			false => None,
		};
		let thrown = cancelled.iter().map(|error| error.value_type);
		let errors = self.types.union([task.errors].into_iter().chain(thrown));
		if errors != Type::Never {
			self.fails(body, errors, Some("await"), span)?;
		}
		let kind = ExpressionKind::Join {
			task: Box::new(place),
			cancelled: cancelled.map(Box::new),
			blocks: false,
		};
		Some(Value::new(kind, task.result, span))
	}

	fn cancelled(&mut self, span: SourceSpan) -> Option<Value> {
		let cancelled = self.builtin_error("Cancelled")?;
		self.bare_member(cancelled, span)
	}

	/// The call that gives the value becomes awaited. A call through `?.`, or of a method that
	/// several types share, has one in each branch.
	pub(crate) fn mark_awaited(&self, expression: &mut Expression) -> bool {
		let mark = |block: &mut Block| {
			let last = match (&mut block.result, block.statements.last_mut()) {
				(Some(result), _) => Some(&mut **result),
				(None, Some(Statement::Expression(call))) => Some(call),
				_ => None,
			};
			last.is_some_and(|last| self.mark_awaited(last))
		};
		match &mut expression.kind {
			ExpressionKind::Do(block) | ExpressionKind::Sequence(block) => mark(block),
			ExpressionKind::If {
				then_block,
				else_block,
				..
			} => {
				let first = mark(then_block);
				else_block.as_mut().is_some_and(mark) || first
			}
			ExpressionKind::Join { blocks, .. } => std::mem::take(blocks),
			ExpressionKind::Index { index, .. } => self.mark_awaited(&mut index.operand),
			ExpressionKind::Call {
				callee: Callee::Builtin(builtin),
				..
			} if builtin.can_wait() => {
				expression.wrap(ExpressionKind::Await);
				true
			}
			ExpressionKind::Call {
				callee: Callee::Function(function),
				..
			} if self.is_async_function(*function) => {
				expression.wrap(ExpressionKind::Await);
				true
			}
			ExpressionKind::IndirectCall { callee, .. } if matches!(callee.value_type, Type::Function(id) if self.types.function(id).is_async) =>
			{
				expression.wrap(ExpressionKind::Await);
				true
			}
			_ => false,
		}
	}

	/// The call of generated code waits when the function that it stands for can.
	pub(crate) fn awaited(&self, mut value: Value) -> Value {
		self.mark_awaited(&mut value.expression);
		value
	}

	pub(crate) fn is_async_function(&self, function: FunctionId) -> bool {
		let entry = self.functions.get(function.0 as usize);
		entry.is_some_and(FunctionEntry::is_async)
	}

	fn misplaced_await(&mut self, body: &Body, span: SourceSpan) {
		let advice = match body.return_rule {
			_ if body.in_rounds => {
				"the rounds of a `for parallel` keep their threads. Call the function without `await`"
			}
			ReturnRule::Initializer | ReturnRule::FieldDefault => {
				"a default or a module value is computed without waiting. Call the function without `await`"
			}
			ReturnRule::Watch => {
				"a `watch` or a `mount` block can't wait. Start a task inside it, with `start do { … }`"
			}
			ReturnRule::Derived => {
				"a `derived` value can't wait. Let a task change a `state` value"
			}
			ReturnRule::Property | ReturnRule::Component => {
				"a component and its properties are computed without waiting. Let a task change a `state` value"
			}
			_ => "write `async` before this function, or call without `await` to keep the thread",
		};
		let message = format!("`await` needs an async function: {advice}");
		self.error(codes::AWAIT_CONTEXT, message, span);
	}

	fn not_awaited(&mut self, value: &Value) {
		let message = match value.value_type() {
			ty if self
				.types
				.members(&ty)
				.iter()
				.any(|ty| matches!(ty, Type::Task(_))) =>
			{
				let ty = self.type_name(ty);
				format!("{ty} may hold no task: select the task before you wait for it")
			}
			_ => "This never waits: write it without `await`".to_owned(),
		};
		self.error(codes::AWAIT_OPERAND, message, value.span());
	}
}

impl Expression {
	/// Puts this expression in another one of the same type.
	pub(crate) fn wrap(&mut self, around: impl FnOnce(Box<Expression>) -> ExpressionKind) {
		let kind = std::mem::replace(&mut self.kind, ExpressionKind::None);
		self.kind = around(Box::new(Expression { kind, ..*self }));
	}
}
