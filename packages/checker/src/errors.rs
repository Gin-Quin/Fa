//! Errors: the type after `throws`, `throw`, `try`, the calls that can fail and the errors that
//! leave a body.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{ExpressionKind, Type};
use crate::codes;
use crate::scopes::{Body, Cover};
use crate::values::{Effects, Value, Wants};

impl<'tree> Checker<'tree> {
	/// The type written after `throws`: errors only.
	pub fn declared_errors(&mut self, index: usize) -> Option<Type> {
		let errors = self.written_type(index, false)?;
		if self.types.is_error(errors) {
			return Some(errors);
		}
		let message = format!(
			"`throws` takes errors, and {} is not one: declare an `Errors` type, like `type Failure = Errors {{ Missing }}`",
			self.describe(errors)
		);
		self.error(codes::NOT_AN_ERROR_TYPE, message, self.span(index));
		None
	}

	/// `throw error`: the error leaves the body, and the code after it is never reached.
	pub fn throw(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		span: SourceSpan,
	) -> Option<Value> {
		let error = self.operand(body, index, Wants::Value)?;
		let errors = error.value_type();
		if !self.types.is_error(errors) {
			let message = format!(
				"`throw` takes an error, and this is {}: declare an `Errors` type and throw one of its members",
				self.describe(errors)
			);
			self.error(codes::NOT_AN_ERROR, message, error.span());
			return None;
		}
		self.leave(body, errors, codes::UNDECLARED_THROW, span)?;
		body.facts.never_reached();
		let effects = error.effects.then(Effects::effect(false, false));
		let kind = ExpressionKind::Throw(Box::new(error.expression));
		Some(Value::new(kind, Type::Never, span).with(None, effects))
	}

	/// The code that a `try` covers: the errors of its calls leave the body.
	pub fn propagating<T>(
		&mut self,
		body: &mut Body<'tree>,
		span: SourceSpan,
		check: impl FnOnce(&mut Self, &mut Body<'tree>) -> Option<T>,
	) -> Option<T> {
		let enclosing = body.cover.replace(Cover::Try(Type::Never));
		let checked = check(self, body);
		let covered = std::mem::replace(&mut body.cover, enclosing);
		// code with an error may have covered less than it holds
		let (Some(_), Some(Cover::Try(errors))) = (&checked, covered) else {
			return checked;
		};
		if errors == Type::Never {
			let message = "This code can't fail: remove `try`";
			self.warning(codes::NEEDLESS_TRY, message, span);
		} else {
			self.leave(body, errors, codes::UNDECLARED_PROPAGATION, span)?;
		}
		checked
	}

	/// A call of `function`, which can fail with `errors`: what covers it receives them.
	pub fn fails(
		&mut self,
		body: &mut Body<'tree>,
		errors: Type,
		function: &str,
		span: SourceSpan,
	) -> Option<()> {
		if let Some(Cover::Try(covered)) = &mut body.cover {
			*covered = self.types.union([*covered, errors]);
			return Some(());
		}
		let message = format!(
			"`{function}` can fail with `{}`. Use `try` to propagate the error, or `catch` to handle it.",
			self.type_name(errors)
		);
		self.error(codes::UNHANDLED_ERROR, message, span);
		None
	}

	/// Errors that leave the body: the function must declare them, unless they are inferred.
	fn leave(
		&mut self,
		body: &mut Body<'tree>,
		errors: Type,
		code: &'static str,
		span: SourceSpan,
	) -> Option<()> {
		if let Some(declared) = body.declared_errors {
			let undeclared: Vec<Type> = self
				.types
				.members(&errors)
				.iter()
				.copied()
				.filter(|&error| !self.types.accepts(declared, error))
				.collect();
			if !undeclared.is_empty() {
				let undeclared = self.types.union(undeclared);
				let function = self.caller.map_or("", |caller| self.functions[caller].name);
				let message = format!(
					"`{function}` does not declare `{}`: add it after `throws`",
					self.type_name(undeclared)
				);
				self.error(code, message, span);
				return None;
			}
		}
		body.errors = self.types.union([body.errors, errors]);
		Some(())
	}

	/// The errors of a function whose body is checked: those that leave it. Written ones must all
	/// leave, down to each member.
	pub fn exact_errors(
		&mut self,
		function: &str,
		body: &Body<'tree>,
		written: Option<usize>,
	) -> Option<Type> {
		let (Some(declared), Some(written)) = (body.declared_errors, written) else {
			return Some(body.errors);
		};
		let never_leaving: Vec<Type> = self
			.types
			.members(&declared)
			.iter()
			.copied()
			.filter(|&error| !self.types.accepts(body.errors, error))
			.collect();
		if never_leaving.is_empty() {
			return Some(body.errors);
		}
		let message = if body.errors == Type::Never {
			format!(
				"`{function}` never fails: remove `throws {}`",
				self.type_name(declared)
			)
		} else {
			let never_leaving = self.types.union(never_leaving);
			format!(
				"`{function}` never fails with `{}`: remove it from `throws`",
				self.type_name(never_leaving)
			)
		};
		self.error(codes::ERROR_NEVER_LEAVES, message, self.span(written));
		None
	}
}
