//! Errors: the type after `throws`, failures of calls and `throw`, what `try` and `catch`
//! cover and what leaves a body.

use fa_parser::{Name, SourceSpan};

use crate::check::Checker;
use crate::checked::{ExpressionKind, Field, LocalId, ObjectPart, Payload, TaggedId, Type};
use crate::codes;
use crate::facts::Facts;
use crate::identity::identity;
use crate::scopes::{Body, Cover, LocalKind, ReturnRule, gather};
use crate::statements;
use crate::values::{BlockValue, Effects, Value, Wants, Way};

/// The declared name and the fields of the single member, in display order.
const BUILTINS: &[(&str, &[&str])] = &[
	("IndexError", &["index", "length"]),
	("CapacityError", &[]),
	("KeyNotFound", &["key"]),
	("DivisionByZero", &[]),
	("ArithmeticError", &["message"]),
	("ParseError", &["input", "message"]),
	("Utf8Error", &["position"]),
	("Cancelled", &[]),
];

/// Only declarations encountered after the first use of `Error` need
/// reservations. The same template can supply several distinct tag groups.
#[derive(PartialEq, Eq)]
pub(crate) struct ErrorShape {
	declaration: u64,
	name: Name,
	members: Vec<ErrorMember>,
}

/// The decisions a use of Error can need before the data of a specialized
/// member is known. A literal is read in the current type table on each pass.
#[derive(PartialEq, Eq)]
pub(crate) struct ErrorMember {
	pub name: Name,
	pub literal: Option<usize>,
	pub lacks_equality: bool,
}

#[derive(Default)]
pub(crate) struct ErrorTypes {
	pub all: Option<Type>,
	/// Whether the check of a body declares or specializes an error.
	pub is_specialized: bool,
	builtins: [Option<TaggedId>; BUILTINS.len()],
	without_equality: Vec<Type>,
	expected: Vec<ErrorShape>,
	pub found: Vec<ErrorShape>,
	reserved: Vec<Type>,
	remainders: Vec<Type>,
}

impl ErrorTypes {
	pub fn new(expected: Vec<ErrorShape>) -> Self {
		Self {
			expected,
			..Self::default()
		}
	}

	pub fn lacks_equality(&self, ty: Type) -> bool {
		self.without_equality.contains(&ty)
	}

	pub fn complete(&self) -> bool {
		self.expected == self.found
	}
}

impl<'tree> Checker<'tree> {
	/// Removing specific errors still leaves room for new specializations.
	/// The remaining type may itself appear inside another union or optional.
	pub fn includes_error_family(&self, ty: Type) -> bool {
		self.error_types
			.all
			.into_iter()
			.chain(self.error_types.remainders.iter().copied())
			.any(|errors| self.types.accepts(ty, errors))
	}

	pub fn record_error_difference(&mut self, left: Type, right: Type, remaining: Type) {
		if remaining != Type::Never
			&& self.includes_error_family(left)
			&& !self.includes_error_family(right)
			&& !self.error_types.remainders.contains(&remaining)
		{
			self.error_types.remainders.push(remaining);
		}
	}

	pub(crate) fn late_error(
		&mut self,
		name: Name,
		members: Vec<(String, Option<Payload>)>,
		shape: Vec<ErrorMember>,
	) -> Option<Type> {
		// Its own arguments can hold every error, and this one with them.
		let position = self.error_types.found.len();
		let declaration = identity((self.name_identity(name), position));
		let shape = ErrorShape {
			declaration,
			name,
			members: shape,
		};
		let reserved = self.error_types.expected.get(position) == Some(&shape);
		self.error_types.found.push(shape);
		if reserved {
			let union = self.error_types.reserved[position];
			if !self.types.define_members(union, members) {
				self.error(
					codes::INFINITE_TYPE,
					"This error has no finite payload",
					name.span(),
				);
				return None;
			}
			self.types.mark_recursive(union, self.text(name).to_owned());
			return Some(union);
		}
		Some(
			self.types
				.add_named_union(self.text(name), declaration, members, true),
		)
	}

	/// The prelude uses the same nominal alternatives and ordinary object data as `Errors`.
	pub fn builtin_error(&mut self, name: &str) -> Option<TaggedId> {
		let position = BUILTINS.iter().position(|(builtin, _)| *builtin == name)?;
		let (_, names) = BUILTINS[position];
		if let Some(id) = self.error_types.builtins[position] {
			return Some(id);
		}
		let data = if names.is_empty() {
			None
		} else {
			let fields = names
				.iter()
				.map(|&field| {
					let value_type = match field {
						"index" | "length" | "position" => Type::Integer(self.integer()),
						_ => Type::String,
					};
					Field::new(field.to_owned(), value_type)
				})
				.collect();
			Some(Payload::Record(self.types.add_object(fields)))
		};
		let (qualifier, member) = if name == "CapacityError" {
			(name, "InlineFull")
		} else {
			("", name)
		};
		let Type::Tagged(id) =
			self.types
				.add_named_union(qualifier, 0, vec![(member.to_owned(), data)], true)
		else {
			unreachable!("one error member")
		};
		self.error_types.builtins[position] = Some(id);
		Some(id)
	}

	fn reserve_error(&mut self, position: usize) -> Option<Type> {
		let shape = &self.error_types.expected[position];
		let name = self.text(shape.name);
		let mut members = Vec::with_capacity(shape.members.len());
		for index in 0..shape.members.len() {
			let member = &self.error_types.expected[position].members[index];
			let key = self.text(member.name).to_owned();
			let data = match member.literal {
				Some(node) => Some(Payload::Literal(Box::new(self.member_literal(node)?))),
				None => None,
			};
			members.push((key, data));
		}
		let shape = &self.error_types.expected[position];
		let union = (self.types).add_named_union(name, shape.declaration, members, true);
		for (&tag, member) in self.types.members(&union).iter().zip(&shape.members) {
			if member.lacks_equality {
				self.error_types.without_equality.push(tag);
			}
		}
		self.error_types.reserved.push(union);
		Some(union)
	}

	/// In a single compilation unit `Error` is the union of all its error members.
	pub fn error_type(&mut self, span: SourceSpan) -> Option<Type> {
		if let Some(errors) = self.error_types.all {
			return Some(errors);
		}
		let mut errors = Vec::new();
		for &(name, _) in BUILTINS {
			errors.push(Type::Tagged(self.builtin_error(name)?));
		}
		let mut position = 0;
		while position < self.declared_types.len() {
			if self.declared_errors_at(position) {
				errors.push(self.resolved(position, span)?);
			}
			position += 1;
		}
		for position in 0..self.error_types.expected.len() {
			errors.push(self.reserve_error(position)?);
		}
		let errors = self.types.union(errors);
		self.error_types.all = Some(errors);
		Some(errors)
	}

	/// A failing path of a built-in operation. The operation has already evaluated
	/// its inputs. Only the failure path constructs the error and its data.
	pub fn operation_failure(
		&mut self,
		body: &mut Body<'tree>,
		operation: &str,
		error: &str,
		fields: Vec<Value>,
		span: SourceSpan,
	) -> Option<Value> {
		let id = self.builtin_error(error)?;
		self.fails(body, Type::Tagged(id), Some(operation), span)?;
		let data = self.types.tagged(id).data().map(|value_type| {
			let parts = fields
				.into_iter()
				.enumerate()
				.map(|(position, field)| ObjectPart::Value(position, field.expression))
				.collect();
			Value::new(ExpressionKind::Object(parts), value_type, span)
		});
		Some(Value::tag(id, data, span).thrown(span))
	}

	/// The successful result can carry a record of past errors, but an error itself
	/// leaves through `throws`. Check the alternatives after resolving aliases.
	pub fn success_type(&mut self, result: Type, span: SourceSpan) -> Option<Type> {
		// The code that the compiler writes reads the records too.
		if self.modules.derived_scope() == Some(self.modules.current) {
			return Some(result);
		}
		let error = self
			.types
			.members(&result)
			.iter()
			.copied()
			.find(|&member| self.types.is_error(member));
		if let Some(error) = error {
			let name = self.type_name(error);
			self.error(
				codes::ERROR_IN_RESULT,
				format!(
					"`{name}` is an error. Remove it from the result and declare `throws {name}` to propagate it"
				),
				span,
			);
			return None;
		}
		Some(result)
	}

	/// The type written after `throws`: errors only.
	pub fn declared_errors(&mut self, index: usize) -> Option<Type> {
		let errors = self.written_type(index, false)?;
		let is_error =
			|&error: &Type| self.types.is_error(error) || self.abstract_parameter(error).is_some();
		// The generic parameter of the errors of a function that has none.
		if errors == Type::Never || self.types.members(&errors).iter().all(is_error) {
			return Some(errors);
		}
		let message = format!(
			"`throws` takes errors, and {} is not one: declare an `Errors` type, like `type Failure = Errors {{ Missing }}`",
			self.describe(errors)
		);
		self.error(codes::NOT_AN_ERROR_TYPE, message, self.span(index));
		None
	}

	/// `throw error`: the code after it is never reached.
	pub fn throw(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		span: SourceSpan,
	) -> Option<Value> {
		let error = self.value(body, index, Wants::Value)?;
		if !error.effects.completes {
			return Some(error.at(span));
		}
		let errors = error.value_type();
		if !self.types.is_error(errors) {
			let message = format!(
				"`throw` takes an error, and this is {}: declare an `Errors` type and throw one of its members",
				self.describe(errors)
			);
			self.error(codes::NOT_AN_ERROR, message, error.span());
			return None;
		}
		self.fails(body, errors, None, span)?;
		body.facts.never_reached();
		Some(error.thrown(span))
	}

	/// Collect failures only while checking the operand, even when checking fails.
	pub(crate) fn covered<T>(
		&mut self,
		body: &mut Body<'tree>,
		cover: Cover,
		check: impl FnOnce(&mut Self, &mut Body<'tree>) -> Option<T>,
	) -> Option<(T, Type, Option<Facts>)> {
		let enclosing = body.cover.replace(cover);
		let checked = check(self, body);
		match std::mem::replace(&mut body.cover, enclosing)? {
			Cover::Try(errors) => Some((checked?, errors, None)),
			Cover::Catch { errors, failures } => Some((checked?, errors, *failures)),
		}
	}

	/// A generated built-in wrapper forwards every failure of its operation.
	/// There is no written try to diagnose when the operation cannot fail.
	pub fn wrapper_operation(
		&mut self,
		body: &mut Body<'tree>,
		operation: impl FnOnce(&mut Self, &mut Body<'tree>) -> Option<Value>,
	) -> Option<Value> {
		let (result, errors, _) = self.covered(body, Cover::Try(Type::Never), operation)?;
		body.errors = errors;
		Some(result)
	}

	/// The errors that a `try` covers leave the body.
	pub fn propagating<T>(
		&mut self,
		body: &mut Body<'tree>,
		span: SourceSpan,
		check: impl FnOnce(&mut Self, &mut Body<'tree>) -> Option<T>,
	) -> Option<T> {
		if matches!(body.cover, Some(Cover::Catch { .. })) {
			self.error(
				codes::TRY_INSIDE_CATCH,
				"This `catch` handles the errors that `try` would propagate: remove `try`",
				span,
			);
			return None;
		}
		let (checked, errors, _) = self.covered(body, Cover::Try(Type::Never), check)?;
		if errors != Type::Never {
			self.leave(body, errors, codes::UNDECLARED_PROPAGATION, span)?;
		} else {
			self.needless(
				codes::NEEDLESS_TRY,
				"This code can't fail: remove `try`",
				span,
			);
		}
		Some(checked)
	}

	/// Warns about code that can't fail. Another use of a generic function can have errors where this
	/// one has none.
	fn needless(&mut self, code: &'static str, message: &str, span: SourceSpan) {
		let never = |ty| ty == Type::Never;
		if !self.generics.active.types().any(never) {
			self.warning(code, message, span);
		}
	}

	/// A failure in the assigned value alone belongs to a `try` on that value.
	pub fn misplaced_store_try(&mut self, span: SourceSpan) {
		self.error(
			codes::TRY_ON_STORE,
			"The assignment itself can't fail. Remove `try` or put it before the value that can fail",
			span,
		);
	}

	/// When the target is safe, only the operation can justify the prefix.
	/// Collect its failures separately, even if the right operand can fail
	/// with the same error.
	pub fn try_operator(
		&mut self,
		body: &mut Body<'tree>,
		span: SourceSpan,
		operation: impl FnOnce(&mut Self, &mut Body<'tree>) -> Option<Value>,
	) -> Option<Value> {
		let (result, errors, _) = self.covered(body, Cover::Try(Type::Never), operation)?;
		if errors == Type::Never {
			self.misplaced_store_try(span);
			return None;
		}
		self.fails(body, errors, None, span)?;
		Some(result)
	}

	/// A handler is the second branch. It starts where the first one can fail.
	pub fn catch(
		&mut self,
		body: &mut Body<'tree>,
		left: usize,
		name: Name,
		handler: usize,
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		let wants = wants.branch();
		let cover = Cover::Catch {
			errors: Type::Never,
			failures: Box::default(),
		};
		let declared = body.locals.len();
		let (mut first, errors, failures) = self.covered(body, cover, |checker, body| {
			statements::expression_block(checker, body, left, wants)
		})?;
		let Some(failures) = failures else {
			self.needless(
				codes::NEEDLESS_CATCH,
				"This code can't fail: remove `catch`",
				span,
			);
			let mut dead = body.clone();
			dead.facts.never_reached();
			// There is no error type to check uses of the binding against.
			self.handler(&mut dead, name, None, handler, Wants::Any);
			return Some(first.into_value(span));
		};
		let success = std::mem::replace(&mut body.facts, failures);
		self.locals_end(body, declared, span)?;
		let handled = self.handler(body, name, Some(errors), handler, wants);
		body.facts.join(success);
		let (error, mut second) = handled?;
		let joined = self.join(
			Way::of_branch(&first, self.span(left)),
			Way::of_branch(&second, self.span(handler)),
			wants,
		)?;
		self.joined_block(body, &mut first.block, joined.value_type())?;
		self.joined_block(body, &mut second.block, joined.value_type())?;
		let effects = first.effects.either(second.effects);
		let kind = ExpressionKind::Catch {
			body: first.block,
			error,
			handler: second.block,
		};
		Some(Value::new(kind, joined.value_type(), span).with(joined.interval, effects))
	}

	fn handler(
		&mut self,
		body: &mut Body<'tree>,
		name: Name,
		errors: Option<Type>,
		handler: usize,
		wants: Wants,
	) -> Option<(LocalId, BlockValue)> {
		body.open_scope();
		let error = self.declare(body, name, LocalKind::Parameter, errors);
		if let Some(error) = error {
			body.mark_read(error);
		}
		let block = statements::branch_body(self, body, handler, wants, None);
		body.close_scope();
		error.zip(block)
	}

	/// A failure of a call or an explicit `throw` goes to the innermost cover.
	pub fn fails(
		&mut self,
		body: &mut Body<'tree>,
		errors: Type,
		function: Option<&str>,
		span: SourceSpan,
	) -> Option<()> {
		if let Some(task) = body.starting(span) {
			task.errors = self.types.union([task.errors, errors]);
			return Some(());
		}
		let covered = match (&mut body.cover, function) {
			(Some(Cover::Try(covered)), _) => covered,
			(Some(Cover::Catch { errors, failures }), _) => {
				gather(failures, body.facts.clone());
				errors
			}
			(None, None) => return self.leave(body, errors, codes::UNDECLARED_THROW, span),
			(None, Some(function)) => {
				let message = format!(
					"`{function}` can fail with `{}`. Use `try` to propagate the error, or `catch` to handle it.",
					self.type_name(errors)
				);
				self.error(codes::UNHANDLED_ERROR, message, span);
				return None;
			}
		};
		*covered = self.types.union([*covered, errors]);
		Some(())
	}

	/// Errors that leave the body: the function must declare them, unless they are inferred.
	fn leave(
		&mut self,
		body: &mut Body<'tree>,
		errors: Type,
		code: &'static str,
		span: SourceSpan,
	) -> Option<()> {
		let subject = match body.return_rule {
			ReturnRule::Watch => "a `watch` block",
			ReturnRule::Derived => "a `derived` value",
			ReturnRule::Property => "the property of an element",
			ReturnRule::Component => "a component",
			_ => "",
		};
		if !subject.is_empty() {
			let message = format!(
				"Nothing receives the error of {subject}, and this one can fail with `{}`: handle it with `catch`",
				self.type_name(errors)
			);
			self.error(codes::OBSERVER_ERROR, message, span);
			return None;
		}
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
				let function = if body.lambda.is_some() {
					"lambda"
				} else {
					self.caller.map_or("", |caller| self.functions[caller].name)
				};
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
		// The code that an `@if` drops can throw them for another constant, with the same signature.
		if body.drops_code {
			return Some(declared);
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

impl Value {
	pub(crate) fn thrown(self, span: SourceSpan) -> Self {
		let effects = self.effects.then(Effects::effect(false, false));
		let kind = ExpressionKind::Throw(Box::new(self.expression));
		Value::new(kind, Type::Never, span).with(None, effects)
	}

	/// The two paths of an operation. Their type is determined by the operation.
	pub fn choice(
		condition: Self,
		yes: Self,
		no: Self,
		value_type: Type,
		span: SourceSpan,
	) -> Self {
		let effects = condition.effects.then(yes.effects.either(no.effects));
		let kind = ExpressionKind::If {
			condition: Box::new(condition.expression),
			then_block: yes.into_block().block,
			else_block: Some(no.into_block().block),
		};
		Value::new(kind, value_type, span).with(None, effects)
	}
}
