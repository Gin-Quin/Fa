//! Types and objects: the types declared with `type`, the object types, the object literals and
//! the fields they are read through (design/checker.md, section 5.18).

use fa_parser::{Name, SourceSpan};

use crate::check::Checker;
use crate::checked::{Expression, ExpressionKind, Field, MAXIMUM_DEPTH, ObjectId, Type};
use crate::codes;
use crate::scopes::{Body, Rehearsal, ReturnRule};
use crate::syntax::{self, Member, Step, View, later};
use crate::values::{Effects, Value, Wants};

/// A type declared at the top level of the file, resolved once, whatever the order of the
/// declarations.
pub struct DeclaredType {
	name: Name,
	value: usize,
	state: Resolution,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Resolution {
	Pending,
	/// Being resolved: a type met again now holds itself.
	Resolving,
	/// `None` after an error, already reported.
	Done(Option<Type>),
}

impl<'tree> Checker<'tree> {
	/// Records `type Name = value` before any type is resolved. A generic type keeps its
	/// refusal, and a refused name declares a type without value, so that its uses report
	/// nothing more.
	pub fn declare_type(&mut self, name: Name, parameters: &[usize], value: usize) {
		let text = self.text(name);
		let mut state = Resolution::Pending;
		if let Some(refused) = self.refused_name(name, false) {
			self.later(refused, name.span());
			state = Resolution::Done(None);
		} else if !parameters.is_empty() {
			self.later(later("a generic type", 2), self.span(parameters[0]));
			state = Resolution::Done(None);
		}
		if self.function_named(text).is_some() || self.declared_type(text).is_some() {
			self.error(
				codes::DECLARED_TWICE,
				format!("`{text}` is already declared: give this type another name"),
				name.span(),
			);
			return;
		}
		self.declared_types
			.push(DeclaredType { name, value, state });
	}

	/// Resolves every declared type, in the order of the file, so that each error is reported
	/// once, outside any rehearsal of a loop.
	pub fn resolve_types(&mut self) {
		for position in 0..self.declared_types.len() {
			let span = self.declared_types[position].name.span();
			self.resolved(position, span);
		}
	}

	/// The position of the type declared with this name.
	pub fn declared_type(&self, text: &str) -> Option<usize> {
		self.declared_types
			.iter()
			.position(|declared| self.text(declared.name) == text)
	}

	/// The type that a declared type names. A type met again while it is resolved holds itself.
	/// A chain of names nests like code.
	pub fn resolved(&mut self, position: usize, span: SourceSpan) -> Option<Type> {
		let declared = &mut self.declared_types[position];
		match declared.state {
			Resolution::Done(value_type) => value_type,
			Resolution::Resolving => {
				self.later(later("a recursive type", 3), span);
				None
			}
			Resolution::Pending => {
				declared.state = Resolution::Resolving;
				let value = declared.value;
				let value_type = self.once(None, |checker| {
					checker.nested(span, 1, |checker| checker.written_type(value, false))
				});
				self.declared_types[position].state = Resolution::Done(value_type);
				value_type
			}
		}
	}

	/// `{ x: Integer, y: Integer }`: each field once, with a type that has values.
	pub fn object_type(&mut self, members: &[usize]) -> Option<Type> {
		let mut fields = Vec::with_capacity(members.len());
		let mut valid = true;
		for &member in members {
			match self.written_field(member, &fields) {
				Some(field) => fields.push(field),
				None => valid = false,
			}
		}
		valid.then(|| Type::Object(self.types.add_object(fields)))
	}

	fn written_field(&mut self, member: usize, fields: &[Field]) -> Option<Field> {
		let span = self.span(member);
		let (name, type_expression, default, readonly) = match syntax::member(self.tree, member) {
			Member::Field {
				name,
				type_expression,
				value,
				readonly,
			} => (name, type_expression, value, readonly),
			Member::Later(construct) => {
				self.later(construct, span);
				return None;
			}
			Member::Invalid => return None,
		};
		let text = self.text(name);
		if Field::find(fields, text).is_some() {
			self.error(
				codes::DECLARED_TWICE,
				format!("The field `{text}` is already declared: give this field another name"),
				name.span(),
			);
			return None;
		}
		let written = type_expression.map(|index| self.written_type(index, false));
		let value_type = match default {
			None => written??,
			Some(index) => {
				let mut body = Body::new(ReturnRule::FieldDefault);
				let caller = self.caller.take();
				let checked = self.nested(span, 1, |checker| {
					checker.field_initializer(&mut body, text, index, written)
				});
				self.caller = caller;
				let (_, value_type) = checked?;
				self.report_unused(&body);
				value_type
			}
		};
		Some(Field {
			name: text.to_string(),
			value_type,
			default,
			readonly,
		})
	}

	/// A field that supplies its own type, in a literal or through a default.
	fn field_initializer(
		&mut self,
		body: &mut Body<'tree>,
		name: &str,
		index: usize,
		written: Option<Option<Type>>,
	) -> Option<(Value, Type)> {
		let wants = written.flatten().map_or(Wants::Value, Wants::Type);
		let value = self.operand_or_void(body, index, wants)?;
		self.written_twice(written, index, &value);
		let (subject, example) = (format!("`{name}`"), format!("{name}: Integer? = none"));
		self.named(value, written, &subject, &example)
	}

	/// `{ x: Integer, y: Integer }`: an object type is named by its fields, and a tuple type by
	/// its items, `Tuple<Integer, String>`.
	pub fn object_name(&self, object: ObjectId) -> String {
		let is_tuple = self.types.is_tuple(object);
		let fields: Vec<String> = self
			.types
			.fields(object)
			.iter()
			.map(|field| match is_tuple {
				true => self.type_name(field.value_type),
				false => format!("{}: {}", field.name, self.type_name(field.value_type)),
			})
			.collect();
		match (is_tuple, fields.is_empty()) {
			(true, _) => format!("Tuple<{}>", fields.join(", ")),
			(false, true) => "{}".to_string(),
			(false, false) => format!("{{ {} }}", fields.join(", ")),
		}
	}

	/// `Point(3, 4)`: an object type is not called, nor a tuple type.
	pub fn constructor_call(
		&mut self,
		name: &str,
		object: ObjectId,
		span: SourceSpan,
	) -> Option<Value> {
		let fields: Vec<String> = self
			.types
			.fields(object)
			.iter()
			.map(|field| format!("{} = …", field.name))
			.collect();
		let message = match self.types.is_tuple(object) {
			true => format!(
				"A tuple is written with parentheses, not called: write `({})`",
				vec!["…"; fields.len()].join(", ")
			),
			false => format!(
				"An object is created with braces, not called: write `{name} {{ {} }}`",
				fields.join(", ")
			),
		};
		self.error(codes::CONSTRUCTOR_CALL, message, span);
		None
	}

	/// An object literal, after its written type or where an object type is expected: exactly
	/// the fields of the type, each once, in any order. Without a type, the fields in the
	/// written order, each with the type of its value. Written values run first, followed by
	/// omitted defaults in field order.
	pub fn object_literal(
		&mut self,
		body: &mut Body<'tree>,
		written: Option<usize>,
		members: &'tree [usize],
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		let expected = match written {
			Some(written) => Some(self.literal_type(written)?),
			None => match self.wanted(wants) {
				Wants::Type(Type::Object(object)) if !self.types.is_tuple(object) => Some(object),
				_ => None,
			},
		};
		let mut literal = Literal {
			names: Vec::with_capacity(members.len()),
			positions: Vec::with_capacity(members.len()),
			expected: expected.map(|object| self.types.fields(object).to_vec()),
			given: Some(Vec::with_capacity(members.len())),
			fields: Vec::with_capacity(members.len()),
			effects: Effects::NONE,
		};
		for &member in members {
			if self.given_field(body, member, &mut literal).is_none() {
				literal.given = None;
			}
		}
		let object = match expected {
			Some(object) => self.missing_fields(body, object, &mut literal, span)?,
			None => self.types.add_object(literal.fields),
		};
		let kind = ExpressionKind::Object(literal.given?);
		Some(Value::new(kind, Type::Object(object), span).with(None, literal.effects))
	}

	/// The object type written before a literal.
	fn literal_type(&mut self, written: usize) -> Option<ObjectId> {
		let span = self.span(written);
		let value_type = self.written_type(written, false)?;
		match value_type {
			Type::Object(object) if !self.types.is_tuple(object) => Some(object),
			_ => {
				let message = format!(
					"{} is not an object type, so it takes no fields: write the value without braces",
					self.describe(value_type)
				);
				self.error(codes::TYPE_MISMATCH, message, span);
				None
			}
		}
	}

	/// `name: Type = Type { … }`: a declaration or a field that writes its type, then a literal
	/// that writes it again.
	pub fn written_twice(&mut self, written: Option<Option<Type>>, value: usize, given: &Value) {
		let View::TypedObject { type_name, .. } = syntax::view(self.tree, value) else {
			return;
		};
		if written == Some(Some(given.value_type())) {
			let span = self.span(type_name);
			self.warning(
				codes::TYPE_WRITTEN_TWICE,
				"The type is already written before `=`: write the literal alone, like `{ x = 0 }`",
				span,
			);
		}
	}

	/// One `name = value` of a literal, checked against its field when the type is known.
	fn given_field(
		&mut self,
		body: &mut Body<'tree>,
		member: usize,
		literal: &mut Literal<'tree>,
	) -> Option<()> {
		let span = self.span(member);
		let (name, type_expression, value) = match syntax::member(self.tree, member) {
			Member::Field { readonly: true, .. } => {
				self.later(later("`readonly` in an object literal", 1), span);
				return None;
			}
			Member::Field {
				name,
				type_expression,
				value: Some(value),
				..
			} => (name, type_expression, value),
			Member::Field { name, .. } => {
				let text = self.text(name);
				self.error(
					codes::NO_INITIALIZER,
					format!("The field `{text}` needs a value: write `{text} = …`"),
					span,
				);
				return None;
			}
			Member::Later(construct) => {
				self.later(construct, span);
				return None;
			}
			Member::Invalid => return None,
		};
		let text = self.text(name);
		let is_repeated = literal.names.contains(&text);
		literal.names.push(text);
		// with a type, the position and the type of the field, if the type has it
		let field = match &literal.expected {
			Some(fields) => Field::find(fields, text)
				.map(|(position, field)| Some((position, field.value_type))),
			None => Some(None),
		};
		let Some(field) = field.filter(|_| !is_repeated) else {
			// the value is still checked, for its own errors
			let _ = self.operand(body, value, Wants::Value);
			let (code, message) = match is_repeated {
				true => (
					codes::FIELD_GIVEN_TWICE,
					format!("`{text}` is given twice: remove one of them"),
				),
				false => (
					codes::UNKNOWN_FIELD_GIVEN,
					format!("`{text}` is not a field of this type: remove it"),
				),
			};
			self.error(code, message, name.span());
			return None;
		};
		let written = type_expression.map(|written| self.written_type(written, false));
		let (position, checked) = match field {
			Some((position, field_type)) => {
				literal.positions.push(position);
				let wants = Wants::Type(written.flatten().unwrap_or(field_type));
				let checked = self.operand(body, value, wants)?;
				let checked = self.typed(body, checked, Wants::Type(field_type), false)?;
				self.written_twice(written, value, &checked);
				(position, checked)
			}
			None => {
				let (value, value_type) = self.field_initializer(body, text, value, written)?;
				literal
					.fields
					.push(Field::new(text.to_string(), value_type));
				(literal.fields.len() - 1, value)
			}
		};
		literal.give(position, checked);
		Some(())
	}

	/// After the written values, take defaults in field order, then `none` for an
	/// optional field without one.
	fn missing_fields(
		&mut self,
		body: &mut Body<'tree>,
		object: ObjectId,
		literal: &mut Literal<'tree>,
		span: SourceSpan,
	) -> Option<ObjectId> {
		let mut missing = Vec::new();
		for (position, field) in literal.expected.take()?.into_iter().enumerate() {
			if literal.positions.contains(&position) {
				continue;
			}
			let value = if let Some(index) = field.default {
				self.default_value(body, index, field.value_type)?
			} else if field.value_type.may_be_none() {
				Value::new(ExpressionKind::None, Type::None, span)
			} else {
				missing.push(format!("`{}`", field.name));
				continue;
			};
			literal.give(position, value);
		}
		if missing.is_empty() {
			return Some(object);
		}
		let message = format!(
			"This object has no {}, which {} needs: give each a value",
			missing.join(", "),
			self.describe(Type::Object(object))
		);
		self.error(codes::MISSING_FIELD, message, span);
		None
	}

	/// Recheck in the literal's body. A loop inside a default has its own passes:
	/// two literals can use the same syntax node with different locals.
	fn default_value(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		value_type: Type,
	) -> Option<Value> {
		let span = self.span(index);
		if body.expanded_defaults >= MAXIMUM_DEPTH {
			self.error(
				codes::DEPTH_LIMIT,
				format!(
					"This field expands more than {MAXIMUM_DEPTH} defaults: give some fields explicit values"
				),
				span,
			);
			return None;
		}
		let loops = std::mem::take(&mut self.loops);
		self.loops.rehearsing = loops.rehearsing.or(Some(Rehearsal::Default));
		let value = self.nested(span, 1, |checker| {
			body.expanding_default(|body| checker.operand(body, index, Wants::Type(value_type)))
		});
		self.loops = loops;
		value
	}

	/// Each step from the root of an assigned place must be writable.
	pub fn writable_path(&mut self, expression: &Expression) -> Option<Vec<usize>> {
		match &expression.kind {
			ExpressionKind::Local(_) => Some(Vec::new()),
			ExpressionKind::Field { object, field } => {
				let mut path = self.writable_path(object)?;
				let Type::Object(id) = object.value_type else {
					return None;
				};
				let member = &self.types.fields(id)[*field];
				if member.readonly {
					self.error(
						codes::READONLY_FIELD,
						format!(
							"The field `{}` is readonly: give it a value in the literal",
							member.name
						),
						expression.span,
					);
					return None;
				}
				path.push(*field);
				Some(path)
			}
			_ => None,
		}
	}

	/// `a.b.c`: each name reads a field of the object before it. Each step after the first
	/// nests one level deeper.
	pub fn access(
		&mut self,
		body: &mut Body<'tree>,
		operands: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let (&first, names) = operands.split_first()?;
		self.nested(span, names.len().saturating_sub(1), |checker| {
			let value = checker.operand(body, first, Wants::Operand)?;
			names
				.iter()
				.try_fold(value, |value, &name| checker.step(value, Step::Field(name)))
		})
	}

	/// `left?.a.b?.c`: a safe access on the value of `left`.
	pub fn safe_access(
		&mut self,
		body: &mut Body<'tree>,
		left: usize,
		steps: &[(bool, Step)],
		span: SourceSpan,
	) -> Option<Value> {
		let left = self.operand(body, left, Wants::Operand)?;
		Some(self.safe_read(body, left, steps)?.at(span))
	}

	/// `left?.steps`: `none` when `left` is `none`, else the steps read on the value it holds, up
	/// to the next `?.`, which reads the rest of them in the same way on the value read. It is an
	/// `if` on `left == none`, the test of `??`, with `left` evaluated once, and each `?.` nests
	/// one level deeper.
	fn safe_read(
		&mut self,
		body: &mut Body<'tree>,
		left: Value,
		steps: &[(bool, Step)],
	) -> Option<Value> {
		let left = self.optional_operand(
			left,
			codes::SAFE_ACCESS_NOT_OPTIONAL,
			"is never `none` here: write `.` instead of `?.`",
			"is always `none` here, so `?.` always gives `none`: write `none`",
		)?;
		let left_span = left.span();
		let (_, last) = steps.last()?;
		let span = SourceSpan::new(left_span.start, self.span(last.end()).end);
		let length = 1 + steps[1..].iter().take_while(|(safe, _)| !safe).count();
		let (path, rest) = steps.split_at(length);
		let read = |checker: &mut Self, body: &mut Body<'tree>, local| {
			let value = checker.local_value(body, local, left_span)?;
			let value = path
				.iter()
				.try_fold(value, |value, &(_, step)| checker.step(value, step))?;
			match rest {
				[] => Some(value),
				_ => checker.safe_read(body, value, rest),
			}
		};
		self.nested(span, 1, |checker| {
			checker.held(body, left, span, |checker, body, local| {
				let test = checker.pattern_presence(body, local, false, left_span)?;
				let mut leaving = None;
				body.split(&test.condition(), false, &mut leaving);
				let read = read(checker, body, local);
				body.rejoin(leaving);
				let read = read?;
				let value_type = checker.optional(read.value_type());
				let effects = test.effects.then(read.effects);
				let none = Value::new(ExpressionKind::None, Type::None, span);
				let kind = ExpressionKind::If {
					condition: Box::new(test.expression),
					then_block: none.into_block().block,
					else_block: Some(read.into_block().block),
				};
				Some(Value::new(kind, value_type, span).with(None, effects))
			})
		})
	}

	/// One step of a path on a value: the field that a name reads, or an item of a tuple.
	fn step(&mut self, value: Value, step: Step) -> Option<Value> {
		match step {
			Step::Field(name) => match syntax::view(self.tree, name) {
				View::Name(name) => self.field(value, name),
				View::Later(construct, _) => {
					let span = self.span(name);
					self.later(construct, span);
					None
				}
				_ => None,
			},
			Step::Item { index, node } => {
				let span = SourceSpan::new(value.span().start, self.span(node).end);
				self.item_of(value, index, span)
			}
		}
	}

	/// The field `name` of an object, known by its type only.
	fn field(&mut self, object: Value, name: Name) -> Option<Value> {
		self.present(&object, ".")?;
		let span = SourceSpan::new(object.span().start, name.span().end);
		let Type::Object(id) = object.value_type() else {
			self.later(later("a member of a value that is not an object", 1), span);
			return None;
		};
		let text = self.text(name);
		let Some((position, _)) = Field::find(self.types.fields(id), text) else {
			let message = format!(
				"{} has no field `{text}`",
				self.describe(object.value_type())
			);
			self.error(codes::UNKNOWN_MEMBER, message, name.span());
			return None;
		};
		Some(self.field_at(object, id, position, span))
	}

	/// The field at this position of an object of type `id`, or the item of a tuple, known by
	/// its type only.
	pub fn field_at(
		&self,
		object: Value,
		id: ObjectId,
		position: usize,
		span: SourceSpan,
	) -> Value {
		let value_type = self.types.fields(id)[position].value_type;
		let effects = object.effects;
		let kind = ExpressionKind::Field {
			object: Box::new(object.expression),
			field: position,
		};
		Value::new(kind, value_type, span).with(None, effects)
	}
}

/// What an object literal has gathered so far.
struct Literal<'tree> {
	/// The names given, in the written order.
	names: Vec<&'tree str>,
	/// The fields of the type, when it is known.
	expected: Option<Vec<Field>>,
	/// The positions of the fields of the type that the literal names.
	positions: Vec<usize>,
	/// The values given, each with the position of its field, or `None` after an error.
	given: Option<Vec<(usize, Expression)>>,
	/// Without a type, the fields that the values give.
	fields: Vec<Field>,
	effects: Effects,
}

impl Literal<'_> {
	fn give(&mut self, position: usize, value: Value) {
		self.effects = self.effects.then(value.effects);
		if let Some(given) = &mut self.given {
			given.push((position, value.expression));
		}
	}
}
