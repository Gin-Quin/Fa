//! A binding pattern reads one saved value. Its declarations share the surrounding
//! scope, so a later default sees all earlier names, including nested ones.

use fa_parser::nodes::{DeclarationKind, PatternField};
use fa_parser::{Name, SourceSpan};

use crate::check::Checker;
use crate::checked::{ExpressionKind, Field, ObjectId, ObjectPart, Statement, Type};
use crate::codes;
use crate::scopes::{Body, LocalKind};
use crate::statements::initialize;
use crate::syntax::{self, BindingPattern, later};
use crate::values::{Effects, Value, Wants};

pub struct Bindings {
	pub statements: Vec<Statement>,
	pub effects: Effects,
	kind: LocalKind,
	names: Vec<Name>,
}

impl Bindings {
	fn new(kind: LocalKind) -> Self {
		Self {
			statements: Vec::new(),
			effects: Effects::NONE,
			names: Vec::new(),
			kind,
		}
	}

	fn push(&mut self, (statement, effects): (Statement, Effects)) {
		if self.effects.completes {
			self.statements.push(statement);
			self.effects = self.effects.then(effects);
		}
	}
}

impl<'tree> Checker<'tree> {
	pub fn destructuring(
		&mut self,
		body: &mut Body<'tree>,
		kind: DeclarationKind,
		pattern: usize,
		source: usize,
	) -> Option<Bindings> {
		let kind = match kind {
			DeclarationKind::Let => LocalKind::Let,
			DeclarationKind::Mutable => LocalKind::Mutable,
			DeclarationKind::Use | DeclarationKind::MutableUse => {
				self.later(later("a reference binding", 3), self.span(pattern));
				self.recover_pattern(body, pattern);
				return None;
			}
		};
		let value = self.tail(body, source, Wants::Value);
		let result = value.and_then(|value| {
			let mut bindings = Bindings::new(kind);
			self.bind_pattern(body, &mut bindings, pattern, value)?;
			Some(bindings)
		});
		if result.is_none() {
			self.recover_pattern(body, pattern);
		}
		result
	}

	/// A bad initializer or pattern still declares its names. Their uses should
	/// not report the same problem as a sequence of unknown names.
	fn recover_pattern(&self, body: &mut Body<'tree>, pattern: usize) {
		for name in syntax::binding_names(self.tree, pattern) {
			let _ = body.declare(self.text(name), name.span(), LocalKind::Let, None);
		}
	}

	fn bind_pattern(
		&mut self,
		body: &mut Body<'tree>,
		bindings: &mut Bindings,
		pattern: usize,
		value: Value,
	) -> Option<()> {
		let span = self.span(pattern);
		if !value.effects.completes {
			bindings.push(value.into_statement());
			for name in syntax::binding_names(self.tree, pattern) {
				let local = self.declare(body, name, bindings.kind, Some(Type::Never))?;
				body.mark_read(local);
			}
			return Some(());
		}
		if let BindingPattern::Name(name) = syntax::binding_pattern(self.tree, pattern) {
			return self.bind_name(body, bindings, name, value);
		}
		self.inferred_type(value.value_type(), span)?;
		let local = body.temporary(span, value.value_type())?;
		bindings.push(initialize(self, body, local, value, None));
		let source = self.local_value(body, local, span)?;
		self.nested(span, 1, |checker| {
			checker.bind_parts(body, bindings, pattern, source)
		})
	}

	fn bind_name(
		&mut self,
		body: &mut Body<'tree>,
		bindings: &mut Bindings,
		name: Name,
		value: Value,
	) -> Option<()> {
		let text = self.text(name);
		if bindings.names.iter().any(|&bound| self.text(bound) == text) {
			self.error(
				codes::DUPLICATE_BINDING,
				format!("This pattern binds `{text}` twice. Rename one binding with `as`"),
				name.span(),
			);
			return None;
		}
		bindings.names.push(name);
		let local = self.declare(body, name, bindings.kind, Some(value.value_type()))?;
		if value.effects.completes {
			bindings.push(initialize(self, body, local, value, None));
		} else {
			body.mark_read(local);
			bindings.push(value.into_statement());
		}
		Some(())
	}

	fn bind_parts(
		&mut self,
		body: &mut Body<'tree>,
		bindings: &mut Bindings,
		pattern: usize,
		value: Value,
	) -> Option<()> {
		let span = self.span(pattern);
		let value = self.object_data(value);
		let actual = value.value_type();
		let expected = match syntax::binding_pattern(self.tree, pattern) {
			BindingPattern::Tuple(items) => {
				if let Type::Object(id) = actual
					&& self.types.is_tuple(id)
				{
					let count = self.types.fields(id).len();
					if items.len() != count {
						self.error(
							codes::PATTERN_ARITY,
							format!("This tuple has {count} items. Bind every item in order"),
							span,
						);
						return None;
					}
					for (position, &item) in items.iter().enumerate() {
						let part = self.field_at(value.clone(), id, position, self.span(item));
						self.bind_pattern(body, bindings, item, part)?;
					}
					return Some(());
				}
				"a tuple"
			}
			BindingPattern::Object(fields, rest) => {
				if let Type::Object(id) = actual
					&& !self.types.is_tuple(id)
				{
					for field in fields {
						self.bind_field(body, bindings, value.clone(), id, field)?;
					}
					if let Some(rest) = rest {
						let remaining = self.object_rest(value, id, fields, self.span(rest));
						self.bind_pattern(body, bindings, rest, remaining)?;
					}
					return Some(());
				}
				"an object"
			}
			BindingPattern::Array(..) => {
				self.later(later("an array pattern", 2), span);
				return None;
			}
			_ => "an object, tuple or array",
		};
		if actual.may_be_none() {
			self.error(
				codes::MAY_BE_NONE,
				"This value may be `none`. Test it before destructuring it",
				span,
			);
		} else {
			self.error(
				codes::PATTERN_MISMATCH,
				format!(
					"This pattern needs {expected} and received {}",
					self.describe(actual)
				),
				span,
			);
		}
		None
	}

	fn bind_field(
		&mut self,
		body: &mut Body<'tree>,
		bindings: &mut Bindings,
		source: Value,
		id: ObjectId,
		field: &PatternField,
	) -> Option<()> {
		let span = field.name.span();
		let text = self.text(field.name);
		let read = Field::find(self.types.fields(id), text)
			.map(|(position, _)| self.field_at(source, id, position, span));
		let part = match (read, field.default) {
			(Some(value), None) => value,
			(Some(value), Some(default)) if value.value_type().is_optional() => {
				let expected = self.without_none(value.value_type())?;
				self.fallback_step(body, Some(value), default, Wants::Type(expected))?
			}
			(Some(value), Some(default)) => {
				// Type-check an unreachable default without running its effects.
				self.value(&mut body.clone(), default, Wants::Type(value.value_type()))?;
				value
			}
			(None, Some(default)) => {
				let value = self.tail(body, default, Wants::Value)?;
				self.named(value, None, "this default", "a typed value")?.0
			}
			(None, None) => {
				self.error(
					codes::MISSING_PATTERN_FIELD,
					format!("This object has no field `{text}`"),
					span,
				);
				return None;
			}
		};
		match field.nested {
			Some(nested) => self.bind_pattern(body, bindings, nested, part),
			None => self.bind_name(body, bindings, field.alias.unwrap_or(field.name), part),
		}
	}

	fn object_rest(
		&mut self,
		source: Value,
		id: ObjectId,
		fields: &[PatternField],
		span: SourceSpan,
	) -> Value {
		let mut remaining = Vec::new();
		let mut parts = Vec::new();
		for (position, field) in self.types.fields(id).iter().enumerate() {
			if fields
				.iter()
				.any(|bound| self.text(bound.name) == field.name)
			{
				continue;
			}
			let value = self.field_at(source.clone(), id, position, span);
			parts.push(ObjectPart::Value(remaining.len(), value.expression));
			remaining.push(field.clone());
		}
		let result = Type::Object(self.types.add_object(remaining));
		Value::new(ExpressionKind::Object(parts), result, span)
	}
}
