//! A binding pattern reads one saved value. Its declarations share the surrounding
//! scope, so a later default sees all earlier names, including nested ones.

use fa_parser::nodes::{DeclarationKind, PatternField};
use fa_parser::{Name, SourceSpan};

use crate::check::Checker;
use crate::checked::{
	Category, ExpressionKind, Field, LocalId, ObjectId, ObjectPart, PathStep, Statement, Type,
	UnionSource,
};
use crate::codes;
use crate::facts::Proof;
use crate::functions::DefaultArgument;
use crate::indices::Bounds;
use crate::intervals::Interval;
use crate::iteration::place_root;
use crate::scopes::{Body, LocalKind};
use crate::statements;
use crate::syntax::{self, BindingPattern, Member, Parameter, View};
use crate::values::{Effects, Value, Wants};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Context {
	Declaration,
	Reference,
	Parameter,
	Iteration,
	Branch,
}

pub struct Bindings {
	pub statements: Vec<Statement>,
	pub effects: Effects,
	kind: LocalKind,
	names: Vec<Name>,
	has_array: bool,
	stored_structures: usize,
	context: Context,
	/// The function owns the parameter, with the parts that the pattern names.
	is_taken: bool,
}

impl Bindings {
	fn new(kind: LocalKind, context: Context) -> Self {
		Self {
			statements: Vec::new(),
			effects: Effects::NONE,
			names: Vec::new(),
			has_array: false,
			stored_structures: 0,
			context,
			is_taken: false,
			kind,
		}
	}

	fn initialize(&mut self, checker: &Checker, body: &mut Body, local: LocalId, mut value: Value) {
		if value.interval.is_none() {
			value.interval = body.literal_parts.interval(&value.expression);
		}
		self.push(statements::initialize(checker, body, local, value, None));
	}

	fn push(&mut self, (statement, effects): (Statement, Effects)) {
		if self.effects.completes {
			self.statements.push(statement);
			self.effects = self.effects.then(effects);
		}
	}
}

pub(crate) fn declaration_kind(kind: DeclarationKind) -> Option<LocalKind> {
	match kind {
		DeclarationKind::Let => Some(LocalKind::Let),
		DeclarationKind::Mutable => Some(LocalKind::Mutable),
		DeclarationKind::Use | DeclarationKind::MutableUse => None,
	}
}

impl<'tree> Checker<'tree> {
	pub fn destructuring(
		&mut self,
		body: &mut Body<'tree>,
		kind: DeclarationKind,
		pattern: usize,
		source: usize,
		try_span: Option<SourceSpan>,
	) -> Option<Bindings> {
		let (kind, context) = match kind {
			DeclarationKind::Use => (LocalKind::Let, Context::Reference),
			DeclarationKind::MutableUse => {
				self.error(
					codes::EXPECTED_PLACE,
					"Write a separate `mutable use` for each reference",
					self.span(pattern),
				);
				self.recover_pattern(body, pattern);
				return None;
			}
			_ => (declaration_kind(kind)?, Context::Declaration),
		};
		let check = |checker: &mut Self, body: &mut Body<'tree>| {
			let mut value = if context == Context::Reference {
				checker.reference_value(body, source)?
			} else {
				checker.value(body, source, Wants::Value)?
			};
			let mut bindings = Bindings::new(kind, context);
			if context == Context::Reference {
				// Bind the entire source once. All leaves share its fixed indices.
				let held = checker.borrow_place(body, None, None, value, false)?;
				let Statement::Borrow { local, .. } = held.0 else {
					unreachable!()
				};
				value = checker.local_value(body, local, checker.span(source))?;
				bindings.push(held);
			}
			checker.bind_pattern(body, &mut bindings, pattern, value)?;
			if let Some(span) = try_span
				&& !bindings.has_array
			{
				checker.misplaced_declaration_try(span);
				return None;
			}
			Some(bindings)
		};
		let result = match try_span {
			Some(span) => self.propagating(body, span, check),
			None => check(self, body),
		};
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

	/// A loop already holds the collection and its index. Each named part
	/// designates its own place, while rest creates a separate value.
	pub fn iteration_bindings(
		&mut self,
		body: &mut Body<'tree>,
		pattern: usize,
		value: Value,
	) -> Option<Vec<Statement>> {
		let mut bindings = Bindings::new(LocalKind::Let, Context::Iteration);
		self.bind_pattern(body, &mut bindings, pattern, value)?;
		Some(bindings.statements)
	}

	pub fn branch_bindings(
		&mut self,
		body: &mut Body<'tree>,
		pattern: usize,
		value: Value,
	) -> Option<Bindings> {
		let kind = match syntax::binding_pattern(self.tree, pattern) {
			BindingPattern::Name(_) => LocalKind::Binding,
			_ => LocalKind::Let,
		};
		let mut bindings = Bindings::new(kind, Context::Branch);
		self.bind_pattern(body, &mut bindings, pattern, value)?;
		Some(bindings)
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
		let start = bindings.statements.len();
		let before = bindings.stored_structures;
		// Only a declaration stores its parts. The others name them in place.
		let is_read_in_place = match bindings.context {
			Context::Declaration => self.is_copied_by_parts(pattern, &value),
			_ => place_root(&value.expression).is_some(),
		};
		let source = if is_read_in_place {
			value
		} else {
			let local = body.temporary(span, value.value_type())?;
			bindings.initialize(self, body, local, value);
			self.local_value(body, local, span)?
		};
		self.nested(span, 1, |checker| {
			checker.bind_parts(body, bindings, pattern, source)
		})?;
		// Looking through an array to bind plain fields borrows the items.
		// Only a pattern retaining structural data needs the whole source.
		if bindings.stored_structures > before
			&& let Some(Statement::Declare { value, .. }) = bindings.statements.get_mut(start)
			&& self
				.types
				.array_item(value.value_type)
				.is_some_and(|item| self.types.ownership(item) == Category::Structure)
		{
			value.kind = ExpressionKind::StoreItems(Box::new(value.clone()));
		}
		Some(())
	}

	/// Whether nothing can change the plain value before the last name has its part.
	fn is_copied_by_parts(&self, pattern: usize, value: &Value) -> bool {
		let mut owner = &value.expression;
		while let ExpressionKind::Field { object, .. } = &owner.kind {
			owner = object;
		}
		matches!(owner.kind, ExpressionKind::Local(_))
			&& self.types.ownership(value.value_type()) == Category::Ordinary
			&& !syntax::has_defaults(self.tree, pattern)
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
		if bindings.context == Context::Reference {
			bindings.push(self.borrow_place(body, Some(name), None, value, false)?);
			return Some(());
		}
		let category = self.types.ownership(value.value_type());
		if bindings.context == Context::Declaration && category == Category::Structure {
			bindings.stored_structures += 1;
		}
		// The parts of a parameter or a match stay in their owner.
		let kind = match bindings.context {
			Context::Parameter
				if category != Category::Ordinary
					&& !(bindings.is_taken && place_root(&value.expression).is_none()) =>
			{
				LocalKind::Binding
			}
			Context::Branch if self.matched_in_place(&value) => LocalKind::Binding,
			_ => bindings.kind,
		};
		let local = self.declare(body, name, kind, Some(value.value_type()))?;
		if bindings.context == Context::Branch {
			self.name_payload(body, local, &value);
		}
		if value.effects.completes {
			bindings.initialize(self, body, local, value);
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
				if self
					.types
					.members(&actual)
					.iter()
					.all(|member| match *member {
						Type::Object(id) => !self.types.is_tuple(id),
						Type::Tagged(id) => self.types.object_payload(id).is_some(),
						_ => false,
					}) {
					for field in fields {
						self.bind_field(body, bindings, value.clone(), field)?;
					}
					if let Some(rest) = rest {
						let remaining =
							self.remaining_fields(body, value, fields, self.span(rest))?;
						self.bind_pattern(body, bindings, rest, remaining)?;
					}
					return Some(());
				}
				"an object"
			}
			BindingPattern::Array(..) if bindings.context == Context::Iteration => {
				self.error(
					codes::ARRAY_LOOP_PATTERN,
					"An array pattern can fail. Destructure the item inside the loop",
					span,
				);
				return None;
			}
			BindingPattern::Array(items, rest) => {
				if let Type::Array(id) = actual
					&& !id.is_bytes()
					&& !id.is_pool()
				{
					bindings.has_array = true;
					self.check_pattern_length(body, bindings, &value, items.len())?;
					let item_type = self.types.item_type(id);
					for (position, &item) in items.iter().enumerate() {
						let span = self.span(item);
						let index = Value::integer(
							(position as i128).into(),
							Type::Integer(self.integer()),
							span,
						);
						let part = Value::array_read(value.clone(), None, index, item_type, span);
						let start = bindings.statements.len();
						let before = bindings.stored_structures;
						self.bind_pattern(body, bindings, item, part)?;
						if bindings.stored_structures > before
							&& self.types.ownership(item_type) == Category::Structure
							&& let Some(Statement::Declare { value, .. }) =
								bindings.statements.get_mut(start)
						{
							// The outer input already contributes all its items.
							value.kind = ExpressionKind::Copy(Box::new(value.clone()));
						}
					}
					if let Some(rest) = rest {
						let tail = self.array_rest(value, items.len(), item_type, self.span(rest));
						let before = bindings.stored_structures;
						self.bind_pattern(body, bindings, rest, tail)?;
						if self.types.ownership(item_type) == Category::Ordinary {
							// A fresh tail of ordinary items retains no input storage.
							bindings.stored_structures = before;
						}
					}
					return Some(());
				}
				"an array"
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

	pub fn misplaced_declaration_try(&mut self, span: SourceSpan) {
		self.error(
			codes::TRY_ON_STORE,
			"Only an array pattern can fail. Put `try` before the initializer if it can fail",
			span,
		);
	}

	/// If the last required position exists, all earlier ones and the slice
	/// starting just after it exist. Check before running any nested defaults.
	fn check_pattern_length(
		&mut self,
		body: &mut Body<'tree>,
		bindings: &mut Bindings,
		array: &Value,
		count: usize,
	) -> Option<()> {
		let Some(last) = count.checked_sub(1) else {
			return Some(());
		};
		let span = array.span();
		let integer = Type::Integer(self.integer());
		let index = Value::integer((last as i128).into(), integer, span);
		let bounds = Bounds::new(body, array.side(), index.side(), false);
		match bounds.proof() {
			Proof::Always => return Some(()),
			Proof::Unknown if body.cover.is_none() && bindings.context != Context::Parameter => {
				let unit = if count == 1 { "item" } else { "items" };
				self.error(
					codes::UNHANDLED_ERROR,
					format!("This pattern needs at least {count} {unit}. Test the length first or prefix the declaration with `try` to propagate `IndexError`"),
					span,
				);
				return None;
			}
			_ => {}
		}
		let length = self.length(array.clone(), span);
		let check = |checker: &mut Self, body: &mut Body<'tree>| {
			checker.checked_position(body, length, index, bounds, "array pattern")
		};
		let check = if bindings.context == Context::Parameter {
			self.propagating(body, span, check)?
		} else {
			check(self, body)?
		};
		bindings.push(check.into_statement());
		Some(())
	}

	fn array_rest(&mut self, source: Value, count: usize, item: Type, span: SourceSpan) -> Value {
		let length = self.length(source.clone(), span);
		let count = count as i128;
		let known = length.side().interval.plus(-count);
		let interval = Interval {
			minimum: known.minimum.max(0.into()),
			..known
		};
		let start = Value::integer(count.into(), Type::Integer(self.integer()), span);
		let kind = ExpressionKind::Slice(Box::new([
			source.expression,
			start.expression,
			length.expression,
		]));
		Value::new(kind, self.types.array(item), span).with(Some(interval), Effects::NONE)
	}

	fn bind_field(
		&mut self,
		body: &mut Body<'tree>,
		bindings: &mut Bindings,
		source: Value,
		field: &PatternField,
	) -> Option<()> {
		if let Some(default) = field.default
			&& matches!(
				bindings.context,
				Context::Iteration | Context::Branch | Context::Reference
			) {
			self.error(
				codes::PATTERN_DEFAULT,
				"Only declarations and parameter patterns can supply field defaults",
				self.span(default),
			);
			return None;
		}
		let source_type = source.value_type();
		self.field_access(source_type, field.name)?;
		let span = field.name.span();
		let text = self.text(field.name);
		let read = if let Type::Object(id) = source.value_type() {
			match Field::find(self.types.fields(id), text) {
				Some((position, _)) => {
					let field = self.field_at(source, id, position, span);
					Some(self.read_property(body, field)?)
				}
				None => None,
			}
		} else if let Some(shared) = self.shared_field(source.value_type(), text) {
			Some(self.read_shared_field(body, source, shared, span)?)
		} else {
			None
		};
		let part = match (read, field.default) {
			(Some(value), None) => value,
			(Some(value), Some(default)) if value.value_type() == Type::None => {
				self.required_default(body, default)?
			}
			(Some(mut value), Some(default)) if value.value_type().is_optional() => {
				// The caller keeps the parts of its argument. One that a default
				// can replace is a copy, like the rest of the pattern.
				if bindings.context == Context::Parameter && !bindings.is_taken {
					match self.types.ownership(value.value_type()) {
						Category::Ordinary => {}
						Category::Structure => value = value.copied(),
						Category::Unique => {
							self.error(
								codes::PATTERN_DEFAULT,
								format!("The caller keeps the resource `{text}`, so a default can't replace it. Name the whole parameter and test the field in the body"),
								self.span(default),
							);
							return None;
						}
					}
				}
				let expected = self.without_none(value.value_type())?;
				self.fallback_step(body, Some(value), default, Wants::Type(expected))?
			}
			(Some(value), Some(default)) => {
				// Type-check an unreachable default without running its effects.
				self.value(&mut body.clone(), default, Wants::Type(value.value_type()))?;
				value
			}
			(None, Some(default)) if bindings.context == Context::Declaration => {
				self.required_default(body, default)?
			}
			(None, _) => {
				let message = match self.side_named(source_type, text) {
					Some(_) => {
						format!("`{text}` is a side of a relation: read it from its element")
					}
					None => format!("This object has no field `{text}`"),
				};
				self.error(codes::MISSING_PATTERN_FIELD, message, span);
				return None;
			}
		};
		match field.nested {
			Some(nested) => self.bind_pattern(body, bindings, nested, part),
			None => self.bind_name(body, bindings, field.alias.unwrap_or(field.name), part),
		}
	}

	/// When a field is missing or always holds none, the default supplies
	/// the binding's type. A default must resolve the absence.
	fn required_default(&mut self, body: &mut Body<'tree>, default: usize) -> Option<Value> {
		let value = self.tail(body, default, Wants::Value)?;
		if value.value_type().is_optional() {
			self.error(
				codes::MAY_BE_NONE,
				"This default may be none. Give a value for that case too",
				value.span(),
			);
			return None;
		}
		Some(self.named(value, None, "this default", "a typed value")?.0)
	}

	fn remaining_fields(
		&mut self,
		body: &mut Body<'tree>,
		source: Value,
		fields: &[PatternField],
		span: SourceSpan,
	) -> Option<Value> {
		let actual = source.value_type();
		self.gives_all_fields(actual, span)?;
		if let Type::Object(id) = actual {
			return Some(self.object_rest(source, id, fields, span));
		}
		self.held(body, source, span, |checker, body, local| {
			let mut choices = Vec::new();
			for member in checker.types.members(&actual).to_vec() {
				let subject = Value::new(ExpressionKind::Local(local), member, span);
				let data = checker.object_data(subject);
				let Type::Object(id) = data.value_type() else {
					return None;
				};
				let remaining = checker.object_rest(data, id, fields, span);
				choices.push((member, remaining));
			}
			let types = choices.iter().map(|(_, value)| value.value_type());
			let result = checker.union(types, UnionSource::Join, span)?;
			checker.select_alternative(body, local, choices, result, span)
		})
	}

	fn object_rest(
		&mut self,
		source: Value,
		id: ObjectId,
		fields: &[PatternField],
		span: SourceSpan,
	) -> Value {
		let mut remaining = Vec::new();
		let mut copied = Vec::new();
		for (position, field) in self.types.fields(id).iter().enumerate() {
			if field.name.starts_with('#')
				|| fields
					.iter()
					.any(|bound| self.text(bound.name) == field.name)
			{
				continue;
			}
			let path = vec![PathStep::Field(source.value_type(), position)];
			copied.push((path, remaining.len()));
			remaining.push(field.clone());
		}
		let result = Type::Object(self.types.add_object(remaining));
		let rest = ObjectPart::Spread {
			source: source.expression,
			fields: copied,
			preserve_defaults: self.modules.in_configuration(),
		};
		Value::new(ExpressionKind::Object(vec![rest]), result, span)
	}
}

impl<'tree> Checker<'tree> {
	/// Reserve the actual argument alongside the other formal parameters.
	/// Bind its names only once all parameter slots have their positions.
	pub fn pattern_parameter(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		written: usize,
	) -> Option<Type> {
		if index != written && matches!(syntax::view(self.tree, written), View::Object(_)) {
			self.warning(
				codes::INLINE_PATTERN_TYPE,
				"Write each field's type in the parameter itself",
				self.span(index),
			);
		}
		let ty = self.written_in(body, written, false)?;
		body.declare("", self.span(index), LocalKind::Parameter, Some(ty))
			.ok()?;
		Some(ty)
	}

	/// Parameter defaults can read previous names and can fail in the function.
	/// The entry statements precede even a body made of a single expression.
	pub fn parameter_bindings(
		&mut self,
		body: &mut Body<'tree>,
		parameters: &'tree [usize],
		defaults: &[Option<DefaultArgument>],
	) -> Option<Vec<Statement>> {
		let mut statements = Vec::new();
		for (position, &index) in parameters.iter().enumerate() {
			if let Some(Some(DefaultArgument::Entry(default))) = defaults.get(position) {
				statements.push(self.bind_entry_default(
					body,
					position,
					&parameters[position..],
					*default,
				)?);
				continue;
			}
			let parameter = syntax::parameter(self.tree, index);
			if let Parameter::Typed {
				default: Some(default),
				..
			} = parameter
			{
				self.read_by_default(body, default);
			}
			if !matches!(
				parameter,
				Parameter::Destructured { .. } | Parameter::Anonymous(_)
			) {
				continue;
			}
			let value = self.local_value(body, LocalId(position as u32), self.span(index))?;
			let mut bindings = Bindings::new(LocalKind::Let, Context::Parameter);
			bindings.is_taken = body.access.interface.takes(position);
			body.hidden_parameters = position + 1..parameters.len();
			let bound = match parameter {
				Parameter::Destructured { pattern, .. } => {
					self.bind_pattern(body, &mut bindings, pattern, value)
				}
				Parameter::Anonymous(index) => {
					self.anonymous_bindings(body, &mut bindings, index, value)
				}
				_ => unreachable!(),
			};
			body.hidden_parameters = 0..0;
			bound?;
			statements.extend(bindings.statements);
		}
		Some(statements)
	}

	/// The caller runs this default, but it uses the names of the function.
	fn read_by_default(&self, body: &mut Body<'tree>, default: usize) {
		for name in self.names(default) {
			if let Some(local) = body.lookup(self.text(name))
				&& body
					.local(local)
					.is_some_and(|state| state.capture_from.is_none())
			{
				body.mark_read(local);
			}
		}
	}

	fn anonymous_bindings(
		&mut self,
		body: &mut Body<'tree>,
		bindings: &mut Bindings,
		index: usize,
		value: Value,
	) -> Option<()> {
		let View::Object(members) = syntax::view(self.tree, index) else {
			return None;
		};
		let Type::Object(id) = value.value_type() else {
			return None;
		};
		// Type spreads can contribute several fields or repeat an earlier
		// field. Declare the final shape once, in field order.
		for position in 0..self.types.fields(id).len() {
			let label = &self.types.fields(id)[position].name;
			let name = members
				.iter()
				.find_map(|&member| match syntax::member(self.tree, member) {
					Member::Field { name, .. } if self.text(name) == label => Some(name),
					_ => None,
				});
			if let Some(name) = name {
				let field = self.field_at(value.clone(), id, position, name.span());
				self.bind_name(body, bindings, name, field)?;
				continue;
			}
			let span = self.span(index);
			let field = self.field_at(value.clone(), id, position, span);
			let local = self.declare_local(
				body,
				label.clone().into(),
				span,
				bindings.kind,
				Some(field.value_type()),
			)?;
			bindings.initialize(self, body, local, field);
		}
		Some(())
	}
}
