//! The operations that every engine provides: `task.cancel()`, `Task.yield()` and
//! `std.time.sleep(milliseconds)`.

use fa_parser::{Name, SourceSpan};

use super::combined::Combinator;
use crate::check::{Checker, checked_body};
use crate::checked::{
	Builtin, Callee, Expression, ExpressionKind, FieldPath, FunctionType, LocalId, PathStep, Type,
};
use crate::codes;
use crate::iteration::{place, place_root};
use crate::references::Change;
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::values::{Effects, Value, Wants};

const AN_EFFECT: Effects = Effects::effect(false, true);

pub(crate) fn call(
	builtin: Builtin,
	arguments: Vec<Expression>,
	ty: Type,
	span: SourceSpan,
) -> Value {
	let callee = Callee::Builtin(builtin);
	let kind = ExpressionKind::Call { callee, arguments };
	Value::new(kind, ty, span).with(None, AN_EFFECT)
}

impl<'tree> Checker<'tree> {
	/// A method of a task. Its result comes from `await`.
	pub(crate) fn task_method(
		&mut self,
		body: &mut Body<'tree>,
		task: Value,
		name: Name,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		if self.text(name) != "cancel" {
			let message = format!(
				"A task has no member `{}`: `await` gives its result, and `cancel()` ends it",
				self.text(name)
			);
			self.error(codes::UNKNOWN_MEMBER, message, name.span());
			return None;
		}
		self.argument_count("cancel", span, arguments, std::iter::empty())?;
		body.ends_task |= self.can_display(task.value_type());
		if place_root(&task.expression).is_none() {
			return self.held(body, task, span, |checker, body, local| {
				let task = checker.local_value(body, local, span)?.expression;
				Some(call(Builtin::TaskCancel, vec![task], Type::Void, span))
			});
		}
		let mut path = FieldPath::new();
		let local = place(&task.expression, Some(&mut path))?;
		self.check_change(body, local, &path, span, Change::Cancel)?;
		let effects = task.effects;
		let cancelled = call(Builtin::TaskCancel, vec![task.expression], Type::Void, span);
		Some(cancelled.with(None, effects.then(AN_EFFECT)))
	}

	/// The handle keeps its place, but an `await` of the task can now fail.
	pub(crate) fn cancel_change(
		&mut self,
		body: &mut Body,
		local: LocalId,
		path: &[PathStep],
		span: SourceSpan,
	) -> Option<()> {
		let (root, _) = body.expand_paths(&self.types, local, path);
		body.facts.set_fresh(root, false);
		if body.local(local)?.capture_from.is_some() {
			self.record_change(body, local, path, &Change::Cancel, span)?;
		}
		Some(())
	}

	/// `Task.yield()`, or a combination of several tasks.
	pub(crate) fn task_function(
		&mut self,
		body: &mut Body<'tree>,
		name: Name,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		match self.text(name) {
			"yield" => {
				self.argument_count("Task.yield", span, arguments, std::iter::empty())?;
				Some(call(Builtin::TaskYield, Vec::new(), Type::Void, span))
			}
			text if let Some(combinator) = Combinator::named(text) => {
				self.combine(body, (combinator, text), arguments, span)
			}
			text => {
				let message = format!(
					"`Task` has no function `{text}`: use `all`, `any`, `settled` or `yield`"
				);
				self.error(codes::UNKNOWN_MEMBER, message, name.span());
				None
			}
		}
	}

	/// `@taskTicket()`, `@taskPark(ticket)` and `@taskWake(ticket)`.
	pub(crate) fn ticket_call(
		&mut self,
		body: &mut Body<'tree>,
		name: &str,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		self.library_mark(name, span)?;
		let integer = Type::Integer(self.integer());
		let (builtin, parameters, result) = match name {
			"@taskTicket" => (Builtin::TaskTicket, [].as_slice(), integer),
			"@taskPark" => (Builtin::TaskPark, ["ticket"].as_slice(), Type::Void),
			_ => (Builtin::TaskWake, ["ticket"].as_slice(), Type::Void),
		};
		self.argument_count(name, span, arguments, parameters.iter().copied())?;
		let mut values = Vec::new();
		for &argument in arguments {
			values.push((self.value(body, argument, Wants::Type(integer))?).expression);
		}
		Some(call(builtin, values, result, span))
	}

	/// The function `std.time.sleep`.
	pub(crate) fn sleep(&mut self, span: SourceSpan) -> Option<Value> {
		let mut body = Body::new(ReturnRule::NotWritten);
		body.is_async = true;
		let duration = Type::Integer(self.integer());
		let local = (body.declare("", span, LocalKind::Parameter, Some(duration))).ok()?;
		let duration_value = self.local_value(&mut body, local, span)?.expression;
		let mut wait = call(Builtin::Sleep, vec![duration_value], Type::Void, span);
		self.mark_awaited(&mut wait.expression);
		let checked = checked_body(body, wait.into_block().block)?;
		let function = self.generated_function("sleep", span, 1, Type::Void, checked);
		let ty = self.add_signature(FunctionType {
			is_async: true,
			parameters: vec![duration],
			..FunctionType::of_block(Type::Void)
		});
		let kind = ExpressionKind::Closure(function, Vec::new());
		Some(Value::new(kind, ty, span).with(None, Effects::NONE))
	}
}
