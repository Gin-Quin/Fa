//! Types and objects: the types declared with `type`, the object types, the object literals and
//! the fields they are read through (design/checker.md, section 5.18).

mod recursion;

use fa_parser::{Name, SourceSpan};

use crate::access::{AccessState, IndexFacts};
use crate::check::Checker;
use crate::checked::{
	Expression, ExpressionKind, Field, FieldDefault, FieldMode, FieldPath, IndexInput, Kind,
	LengthUse, LocalId, MAXIMUM_DEPTH, ObjectId, ObjectOrigin, ObjectPart, PathStep, Statement,
	Type,
};
use crate::codes;
use crate::generics::{Definition, MemberInput};
use crate::members::{MethodTarget, Receiver};
use crate::modules::Reference;
use crate::names::Home;
use crate::relations;
use crate::scopes::{Body, LocalKind, Rehearsal, ReturnRule};
use crate::syntax::{self, Member, Step, View};
use crate::values::{Effects, Value, Wants};

/// A type declaration, including those nested inside a type. Each has one
/// identity regardless of the path used to name it.
pub struct DeclaredType {
	pub(crate) name: Name,
	pub(crate) parent: Option<usize>,
	pub(crate) scope: usize,
	value: usize,
	state: Resolution,
	recursive: Option<(Type, SourceSpan)>,
}

impl DeclaredType {
	/// The expression that declares it.
	pub(crate) fn value(&self) -> usize {
		self.value
	}

	/// The type, once its declaration is read without error.
	pub(crate) fn known(&self) -> Option<Type> {
		match self.state {
			Resolution::Done(ty) => ty,
			_ => None,
		}
	}

	/// The same, or what its declaration calls by its name while it is read.
	pub(crate) fn named(&self) -> Option<Type> {
		self.known().or(self.recursive.map(|(ty, _)| ty))
	}
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Resolution {
	Pending,
	/// Being resolved: a type met again now holds itself.
	Resolving,
	/// Read again inside itself, to reach the object or the union that it holds. See
	/// `reread_alias`.
	Rereading,
	/// `None` after an error, already reported.
	Done(Option<Type>),
}

enum ObjectSite {
	Declaration(usize),
	Payload,
	Anonymous,
}

impl<'tree> Checker<'tree> {
	/// Record declarations before resolving references to them.
	pub fn declare_type(&mut self, name: Name, parameters: &'tree [usize], value: usize) {
		let owner = self.declared_types.len();
		self.register_type(name, parameters, value, None);
		self.reserve_members(owner);
	}

	pub fn reserve_members(&mut self, mut owner: usize) {
		// Reserve all nested functions before checking any declaration. Walk
		// the growing table instead of recursing on deeply nested syntax.
		while owner < self.declared_types.len() {
			let declaration = &self.declared_types[owner];
			if declaration.state == Resolution::Pending {
				let value = declaration.value;
				self.declare_methods(owner, value);
				if let View::Object(members) = syntax::view(self.tree, value) {
					for &member in members {
						if let View::TypeDeclaration {
							name,
							parameters,
							value,
						} = syntax::view(self.tree, member)
						{
							self.register_type(name, parameters, value, Some(owner));
						}
					}
				}
			}
			owner += 1;
		}
	}

	fn register_type(
		&mut self,
		name: Name,
		parameters: &'tree [usize],
		value: usize,
		parent: Option<usize>,
	) {
		let text = self.text(name);
		let mut state = Resolution::Pending;
		if !self.valid_name(name) {
			state = Resolution::Done(None);
		}
		if self.is_declared(parent, text) {
			self.error(
				codes::DECLARED_TWICE,
				format!("`{text}` is already declared: give this type another name"),
				name.span(),
			);
			return;
		}
		if !parameters.is_empty() && state == Resolution::Pending {
			self.register_generic(name, parent, parameters, Definition::Type { value });
			return;
		}
		self.push_type(name, value, parent, 0);
		self.declared_types.last_mut().expect("just added").state = state;
	}

	/// Adds a declaration, or an instance of a generic one for these arguments.
	pub fn push_type(&mut self, name: Name, value: usize, parent: Option<usize>, arguments: u64) {
		let declaration = self.member_identity(name, parent, arguments);
		self.types.declarations.push(declaration);
		if parent.is_none() || arguments == 0 {
			let home = Home::new(parent, self.modules.current);
			let position = self.declared_types.len();
			self.names.add_type(home, self.text(name), position);
		}
		self.declared_types.push(DeclaredType {
			scope: self.modules.current,
			name,
			value,
			parent,
			state: Resolution::Pending,
			recursive: None,
		});
	}

	pub fn nested_type(&self, owner: usize, text: &str) -> Option<usize> {
		self.names.declared_type(Home::Type(owner), text)
	}

	/// The position of the type declared with this name.
	pub fn declared_type(&self, text: &str) -> Option<usize> {
		let mut scope = self.method_owner.or(self.type_scope);
		if text == "Self" {
			return scope;
		}
		while let Some(owner) = scope {
			if let Some(position) = self.nested_type(owner, text) {
				return Some(position);
			}
			scope = self.declared_types[owner].parent;
		}
		self.type_named(self.modules.lookup(text)?)
	}

	/// The position of the type that this name declares.
	pub(crate) fn type_named(&self, declaration: Name) -> Option<usize> {
		let scope = self.modules.scope_of(declaration);
		let position = self
			.names
			.declared_type(Home::Scope(scope), self.text(declaration))?;
		(self.declared_types[position].name == declaration).then_some(position)
	}

	/// A type alias introduces a name for the original methods. Look up their
	/// templates on the declaration that defines them, even before the first call.
	pub(crate) fn method_declaration(
		&mut self,
		position: usize,
		span: SourceSpan,
	) -> Option<usize> {
		let declared = &self.declared_types[position];
		if matches!(
			syntax::view(self.tree, declared.value),
			View::Object(_) | View::Enumeration(_) | View::NamedUnion { .. }
		) {
			return Some(position);
		}
		let ty = self.resolved(position, span)?;
		self.method_owner_for(ty)
	}

	/// All declarations have been registered before signatures and bodies are checked.
	pub fn declared_errors_at(&self, position: usize) -> bool {
		matches!(
			syntax::view(self.tree, self.declared_types[position].value),
			View::NamedUnion {
				are_errors: true,
				..
			}
		)
	}

	/// The type that a declared type names. A type met again while it is resolved holds itself.
	/// A chain of names nests like code.
	pub fn resolved(&mut self, position: usize, span: SourceSpan) -> Option<Type> {
		let declared = &mut self.declared_types[position];
		match declared.state {
			Resolution::Done(value_type) => value_type,
			Resolution::Resolving => self.recursive_slot(position, span),
			Resolution::Rereading => {
				self.nameless_cycle(span);
				None
			}
			Resolution::Pending => {
				declared.state = Resolution::Resolving;
				let value = declared.value;
				self.open_types.push(position);
				let asked_at = self.asked_at(span);
				let asked_at = self.generics.asked_at.replace(asked_at);
				let value_type = self.read_declaration(position, span);
				self.open_types.pop();
				let value_type = value_type.and_then(|ty| self.finish_recursion(position, ty));
				self.generics.asked_at = asked_at;
				self.declared_types[position].state = Resolution::Done(value_type);
				if let Some(ty) = value_type
					&& let View::Enumeration(_) | View::NamedUnion { .. } =
						syntax::view(self.tree, value)
				{
					self.names.add_owner(ty, position);
				}
				if self.open_types.is_empty() {
					self.check_open_unions();
					self.check_field_defaults();
					self.check_sides();
				}
				value_type
			}
		}
	}

	fn read_declaration(&mut self, position: usize, span: SourceSpan) -> Option<Type> {
		let DeclaredType {
			value, name, scope, ..
		} = self.declared_types[position];
		self.in_scope(scope, |checker| {
			checker.type_scope = Some(position);
			checker.activate_type(position);
			let read = |checker: &mut Self| match syntax::view(checker.tree, value) {
				_ if let Some(statements) = syntax::component(checker.tree, value) => {
					checker.element_type(position, statements)
				}
				View::Object(members) => {
					let object =
						checker.declared_object(ObjectSite::Declaration(position), members)?;
					if syntax::is_c_structure(checker.tree, value) {
						checker.check_structure(object, span)?;
					}
					if syntax::is_cell(checker.tree, value) {
						if syntax::is_worker(checker.tree, value) {
							let name = checker.text(name).to_owned();
							checker.types.add_worker(position, name);
						}
						return checker.cell_type(object, span);
					}
					Some(Type::Object(object))
				}
				View::Enumeration(members) => checker.enumeration(name, members),
				View::NamedUnion {
					members,
					are_errors,
				} => checker.named_union(name, members, are_errors),
				_ => checker.type_or_constraint(value, false),
			};
			checker.producing(checker.types.declarations[position], |checker| {
				checker.once(None, |checker| checker.nested(span, 1, read))
			})
		})
	}

	/// `{ x: Integer, y: Integer }`: each field once, with a type that has values.
	pub fn object_type(&mut self, members: &[usize]) -> Option<Type> {
		self.declared_object(ObjectSite::Anonymous, members)
			.map(Type::Object)
	}

	/// An inline record belongs to its union for private field access.
	/// Its fields cannot declare methods or nested types of their own.
	pub fn payload_type(&mut self, members: &[usize]) -> Option<ObjectId> {
		self.declared_object(ObjectSite::Payload, members)
	}

	fn declared_object(&mut self, site: ObjectSite, members: &[usize]) -> Option<ObjectId> {
		let named = matches!(site, ObjectSite::Declaration(_));
		let mut fields = Vec::with_capacity(members.len());
		let mut valid = true;
		let mut explicit = Vec::new();
		let mut methods = Vec::new();
		let mut has_sides = false;
		for &member in members {
			if named
				&& matches!(
					syntax::view(self.tree, member),
					View::TypeDeclaration { .. }
				) {
				continue;
			}
			if let View::Function { name, .. } = syntax::view(self.tree, member) {
				if !named {
					self.error(
						codes::ANONYMOUS_METHOD,
						"Declare this method inside a named type",
						name.span(),
					);
					valid = false;
				}
				methods.push(name);
				continue;
			}
			if self.is_side(member) {
				let Member::Field { name, value, .. } = syntax::member(self.tree, member) else {
					unreachable!("a side")
				};
				if self.declared_once(name, &mut explicit).is_none() {
					valid = false;
				}
				if value.is_some() {
					let message = format!("Remove this value: `{}` starts empty", self.text(name));
					self.error(codes::SIDE_INITIALIZER, message, name.span());
				}
				has_sides = true;
				continue;
			}
			let Some(additions) = self.written_fields(member, &mut explicit) else {
				valid = false;
				continue;
			};
			for field in additions {
				if let Some((_, existing)) = Field::find(&fields, &field.name) {
					if existing.value_type != field.value_type {
						self.error(
							codes::TYPE_SPREAD_CONFLICT,
							format!(
								"The field `{}` has different types. Omit it from one spread",
								field.name
							),
							self.span(member),
						);
						valid = false;
					}
				} else {
					fields.push(field);
				}
			}
		}
		if let ObjectSite::Declaration(position) = site {
			fields.extend(self.links_fields(position)?);
			if has_sides {
				self.declares_sides(position);
			}
		} else if has_sides {
			let message = "Declare a relation inside a named type";
			self.error(codes::RELATION_SHAPE, message, self.span(members[0]));
			valid = false;
		}
		let private = fields.iter().any(|field| field.name.starts_with('#'));
		let origin = match site {
			ObjectSite::Declaration(index)
				if private
					|| has_sides
					|| !methods.is_empty()
					|| self.is_specialization(index)
					|| syntax::is_c_structure(self.tree, self.declared_types[index].value())
					|| syntax::is_cell(self.tree, self.declared_types[index].value()) =>
			{
				ObjectOrigin::Declaration(index)
			}
			ObjectSite::Payload if private => {
				(self.type_scope).map_or(ObjectOrigin::Structure, ObjectOrigin::Payload)
			}
			_ => ObjectOrigin::Structure,
		};
		if private && origin == ObjectOrigin::Structure {
			self.error(
				codes::PRIVATE_MEMBER,
				"Declare private fields inside a named type",
				self.span(members[0]),
			);
			valid = false;
		}
		for method in methods {
			let name = self.text(method);
			if Field::find(&fields, name).is_some() || explicit.contains(&name) {
				self.error(
					codes::DECLARED_TWICE,
					format!("A field already has the name `{name}`"),
					method.span(),
				);
				valid = false;
			}
		}
		valid.then(|| self.types.object_with_origin(origin, fields))
	}

	/// A spread contributes public data fields in their original order.
	/// A directly written field can agree with a spread, but two explicit
	/// declarations still name the same field twice.
	fn written_fields(
		&mut self,
		member: usize,
		explicit: &mut Vec<&'tree str>,
	) -> Option<Vec<Field>> {
		let span = self.span(member);
		let (name, type_expression, default, mode) = match syntax::member(self.tree, member) {
			Member::Field {
				name,
				type_expression,
				value,
				mode,
			} => (name, type_expression, value, mode),
			Member::Spread(source) => {
				let ty = self.type_or_constraint(source, false)?;
				if let Type::Object(id) = ty
					&& !self.types.is_tuple(id)
					&& !self.is_range(ty)
				{
					return Some(
						self.types
							.fields(id)
							.iter()
							.filter(|field| !field.name.starts_with('#'))
							.cloned()
							.collect(),
					);
				}
				self.error(
					codes::TYPE_SPREAD,
					"Only an object type can supply fields in a type spread",
					span,
				);
				return None;
			}
			Member::NotField => {
				self.error(
					codes::BLOCK_OF_FIELDS,
					"Declare an object field as `name: Type` or `name = value`",
					span,
				);
				return None;
			}
			Member::Invalid => return None,
		};
		let text = self.text(name);
		self.declared_once(name, explicit)?;
		let required_method = type_expression.is_some_and(|index| self.method_requirement(index));
		let written = type_expression.map(|index| {
			if required_method {
				self.required_signature(index)
			} else {
				self.written_type(index, false)
			}
		});
		let value_type = match default {
			None => written??,
			Some(index)
				if let Some(Some(ty)) = written
					&& !self.open_types.is_empty() =>
			{
				self.field_defaults.push((name, index, ty, self.type_scope));
				ty
			}
			Some(index) => {
				let mut body = Body::new(ReturnRule::FieldDefault);
				let caller = self.caller.take();
				let checked = self.nested(span, 1, |checker| {
					checker.field_initializer(&mut body, text, index, written)
				});
				self.caller = caller;
				let (_, value_type) = checked?;
				if value_type == Type::Never {
					self.error(
						codes::NO_TYPE,
						format!("This default never produces a value from which to infer the type of `{text}`. Write the field's type explicitly"),
						self.span(index),
					);
					return None;
				}
				self.report_unused(&body);
				value_type
			}
		};
		Some(vec![Field {
			required_method,
			name: text.to_string(),
			value_type,
			default: default.map(|node| FieldDefault::Expression {
				node,
				owner: self.type_scope,
			}),
			mode,
		}])
	}

	fn declared_once(&mut self, name: Name, explicit: &mut Vec<&'tree str>) -> Option<()> {
		let text = self.text(name);
		if explicit.contains(&text) {
			self.error(
				codes::DECLARED_TWICE,
				format!("The field `{text}` is already declared: give this field another name"),
				name.span(),
			);
			return None;
		}
		explicit.push(text);
		Some(())
	}

	fn check_field_defaults(&mut self) {
		for (name, index, ty, owner) in std::mem::take(&mut self.field_defaults) {
			let check = |checker: &mut Self| {
				let mut body = Body::new(ReturnRule::FieldDefault);
				let text = checker.text(name);
				if checker
					.nested(checker.span(index), 1, |checker| {
						checker.field_initializer(&mut body, text, index, Some(Some(ty)))
					})
					.is_some()
				{
					checker.report_unused(&body);
				}
			};
			let producer = owner.map_or(0, |owner| self.types.declarations[owner]);
			self.producing(producer, |checker| checker.in_source(index, owner, check));
		}
	}

	/// A field that supplies its own type, in a literal or through a default.
	fn field_initializer(
		&mut self,
		body: &mut Body<'tree>,
		name: &str,
		index: usize,
		written: Option<Option<Type>>,
	) -> Option<(Value, Type)> {
		// In an unannotated configuration each written field participates in
		// the merge. Preserve explicit none and empty string arrays as values.
		let written = written.or_else(|| {
			if !self.modules.in_configuration() {
				return None;
			}
			match syntax::view(self.tree, index) {
				View::None => Some(Some(Type::None)),
				View::List([]) => Some(Some(self.types.array(Type::String))),
				_ => None,
			}
		});
		let wants = written.flatten().map_or(Wants::Value, Wants::Type);
		let value = self.tail(body, index, wants)?;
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
				false => {
					let state = match field.mode {
						FieldMode::State => "state ",
						FieldMode::Readonly => "readonly ",
						FieldMode::Plain => "",
					};
					format!(
						"{state}{}: {}",
						field.name,
						self.type_name(field.value_type)
					)
				}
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
		let written = match written {
			Some(index)
				if let Some(id) =
					self.inferred_member(body, index, MemberInput::Fields(members), wants)? =>
			{
				Some(Type::Tagged(id))
			}
			Some(index)
				if let Some((template, arguments)) = self.generic_at(Some(body), index)
					&& !template.is_function() =>
			{
				Some(self.applied_object(
					template,
					arguments.unwrap_or_default(),
					body,
					members,
					wants,
					self.span(index),
				)?)
			}
			Some(index) => Some(self.constructor_type(index)?),
			None => None,
		};
		if let Some(Type::Fields(id)) = written.or_else(|| self.expected_flags(wants))
			&& (written.is_some()
				|| !matches!(
					self.wanted(wants, Kind::Object),
					Wants::Type(Type::Object(_))
				)
				|| members
					.iter()
					.all(|&item| syntax::flag(self.tree, item).is_some()))
		{
			return self.key_set(id, members, span);
		}
		let shared = match (written, self.wanted(wants, Kind::Cell)) {
			(Some(Type::Cell(id)), _) | (None, Wants::Type(Type::Cell(id))) => Some(id),
			_ => None,
		};
		let expected = match written {
			_ if shared.is_some() => shared,
			Some(Type::Tagged(id)) => Some(self.member_object(id, span)?),
			Some(value_type) => Some(self.literal_type(value_type, span)?),
			None => (self.expected_object(wants, members))
				.filter(|&id| !self.types.is_worker(Type::Cell(id))),
		};
		let fields = expected.map(|object| self.types.fields(object).to_vec());
		let mut literal = Literal::new(expected, fields, members.len());
		literal.component = expected.and_then(|id| self.types.component(Type::Object(id)));
		for &member in members {
			if self.relations.given.contains(&member) {
				continue;
			}
			let given = match syntax::member(self.tree, member) {
				_ if matches!(syntax::view(self.tree, member), View::Function { .. }) => {
					self.error(
						codes::ANONYMOUS_METHOD,
						"Declare this method inside a named type",
						self.span(member),
					);
					None
				}
				Member::Spread(_) if literal.component.is_some() => {
					self.error(
						codes::INVALID_SPREAD,
						"An element takes no spread: give each property its value",
						self.span(member),
					);
					None
				}
				Member::Spread(source) => {
					self.spread(body, source, self.span(member), &mut literal)
				}
				_ => self
					.given_field(body, member, &mut literal)
					.map(|(position, value)| literal.give_value(position, value)),
			};
			if !literal.effects.completes {
				return Some(Value::stopped_object(literal.given?, literal.effects, span));
			}
			if given.is_none() {
				literal.given = None;
			}
		}
		let object = match expected {
			Some(object) => {
				let missing = self.missing_fields(body, object, &mut literal, span)?;
				if !missing.is_empty() {
					let message = format!(
						"This object has no {}, which {} needs: give each a value",
						missing.join(", "),
						self.describe(Type::Object(object))
					);
					self.error(codes::MISSING_FIELD, message, span);
					return None;
				}
				object
			}
			None => self.types.add_object(literal.fields),
		};
		if !literal.effects.completes {
			return Some(Value::stopped_object(literal.given?, literal.effects, span));
		}
		let kind = ExpressionKind::Object(literal.given?);
		let value = Value::new(kind, Type::Object(object), span).with(None, literal.effects);
		Some(match written {
			Some(Type::Tagged(id)) => Value::tag(id, Some(value), span),
			_ if let Some(object) = shared => value.shared(object, span),
			_ => value,
		})
	}

	/// The element that an application displays: nothing gives its properties but their defaults, and
	/// the command line.
	pub(crate) fn root_element(
		&mut self,
		body: &mut Body<'tree>,
		component: usize,
		span: SourceSpan,
	) -> Option<Value> {
		let Type::Object(object) = self.resolved(component, span)? else {
			return None;
		};
		let fields = self.types.fields(object).to_vec();
		let arguments = Field::find(&fields, "arguments").map(|(at, field)| (at, field.value_type));
		// A mutable one needs a place, which the command line is not.
		let arguments = arguments.filter(|_| Field::find(&fields, "#arguments").is_none());
		let mut literal = Literal::new(Some(object), Some(fields), 0);
		literal.component = Some(component);
		if let Some((position, ty)) = arguments
			&& let Some(value) = self.root_arguments(ty, span)
		{
			literal.positions.push(position);
			literal.give_value(position, value);
		}
		let missing = self.missing_fields(body, object, &mut literal, span)?;
		if !missing.is_empty() {
			let message = format!(
				"An application starts with this component, so nothing gives it {}: write a default for each",
				missing.join(", ")
			);
			self.error(codes::MISSING_FIELD, message, span);
			return None;
		}
		let kind = ExpressionKind::Object(literal.given?);
		Some(Value::new(kind, Type::Object(object), span).with(None, literal.effects))
	}

	/// The object type written before a literal.
	fn literal_type(&mut self, value_type: Type, span: SourceSpan) -> Option<ObjectId> {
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
		if written == Some(Some(given.value_type()))
			&& matches!(given.expression.kind, ExpressionKind::Object(_))
		{
			let span = self.span(type_name);
			self.warning(
				codes::TYPE_WRITTEN_TWICE,
				"The type is already written before `=`: write the literal alone, like `{ x = 0 }`",
				span,
			);
		}
	}

	/// `...source`: each field of an object gives the field of its name, as a value written there
	/// would, and replaces what an earlier spread gives. A field written before it is an error.
	fn spread(
		&mut self,
		body: &mut Body<'tree>,
		source: usize,
		span: SourceSpan,
		literal: &mut Literal<'tree>,
	) -> Option<()> {
		let source = self.value(body, source, Wants::Value);
		if source
			.as_ref()
			.is_some_and(|value| !value.effects.completes)
		{
			let source = source?;
			literal.give(
				ObjectPart::Spread {
					source: source.expression,
					fields: Vec::new(),
					preserve_defaults: false,
				},
				source.effects,
			);
			return Some(());
		}
		let Some((source, object)) = source.and_then(|source| self.object_of(source, "...")) else {
			// a source with an error may give any field
			literal.positions = (0..literal.known().len()).collect();
			return None;
		};
		self.gives_all_fields(source.value_type(), span)?;
		let mut fields = Vec::new();
		let mut valid = true;
		for (from, field) in self.types.fields(object).to_vec().into_iter().enumerate() {
			let name = field.name;
			if relations::is_links_name(&name) {
				let message = "The elements of this value have links, which a spread doesn't take: copy the whole value, then change the copy";
				self.error(codes::INVALID_SPREAD, message, span);
				valid = false;
			}
			if name.starts_with('#') {
				continue;
			}
			if literal.names.iter().any(|written| *written == name) {
				self.error(
					codes::WRITTEN_BEFORE_SPREAD,
					format!(
						"`{name}` is written before this spread, which replaces it: write it after the spread"
					),
					span,
				);
				valid = false;
				continue;
			}
			let mut path = vec![PathStep::Field(source.value_type(), from)];
			let known = Field::find(literal.known(), &name);
			let to = match known.map(|(to, known)| (to, known.value_type)) {
				Some((to, expected)) => {
					let read = self.field_at(source.clone(), object, from, span);
					match self.typed(body, read, Wants::Type(expected), false) {
						Some(read) if read.value_type() != field.value_type => {
							path.push(PathStep::Field(field.value_type, 0));
						}
						Some(_) => {}
						None => valid = false,
					}
					to
				}
				None if literal.expected.is_none() => {
					literal.fields.push(Field::new(name, field.value_type));
					literal.fields.len() - 1
				}
				None => {
					self.error(
						codes::UNKNOWN_FIELD_GIVEN,
						format!(
							"The spread gives `{name}`, which this type does not have: copy the source into a value of a type without it first"
						),
						span,
					);
					valid = false;
					continue;
				}
			};
			if !literal.positions.contains(&to) {
				literal.positions.push(to);
			}
			fields.push((path, to));
		}
		literal.give(
			ObjectPart::Spread {
				source: source.expression,
				fields,
				preserve_defaults: self.modules.in_configuration(),
			},
			source.effects,
		);
		valid.then_some(())
	}

	/// The object type of the source of a spread or of the target of `.=`: a value present by the
	/// facts, of an object type that is not a tuple.
	pub fn object_of(&mut self, value: Value, operator: &str) -> Option<(Value, ObjectId)> {
		let value = self.present(value, operator)?;
		let value = self.object_data(value);
		match value.value_type() {
			Type::Object(object) if !self.types.is_tuple(object) => Some((value, object)),
			other => {
				let message = format!(
					"{} is {}, which has no fields: `{operator}` takes an object",
					self.subject(value.span()),
					self.describe(other)
				);
				self.error(codes::TYPE_MISMATCH, message, value.span());
				None
			}
		}
	}

	/// The values that `.=` assigns to the fields of an object of type `object`, in the written
	/// order: each checked as a value of a literal of that type. A spread is refused.
	pub fn updated_fields(
		&mut self,
		body: &mut Body<'tree>,
		object: ObjectId,
		members: &'tree [usize],
	) -> Option<Vec<(usize, Value)>> {
		let fields = self.types.fields(object).to_vec();
		let mut literal = Literal::new(Some(object), Some(fields), members.len());
		let mut updated = Some(Vec::with_capacity(members.len()));
		for &member in members {
			let given = match syntax::member(self.tree, member) {
				_ if matches!(syntax::view(self.tree, member), View::Function { .. }) => {
					self.error(
						codes::ANONYMOUS_METHOD,
						"Declare this method inside a named type",
						self.span(member),
					);
					None
				}
				Member::Spread(_) => {
					self.error(
						codes::UPDATE_NOT_IN_PLACE,
						"`.=` takes fields written in place, not a spread: assign a new object, like `settings = { ...other, port = 8080 }`",
						self.span(member),
					);
					None
				}
				_ => self.given_field(body, member, &mut literal),
			};
			match (given, &mut updated) {
				(Some(field), Some(updated)) => {
					let stops = !field.1.effects.completes;
					updated.push(field);
					if stops {
						break;
					}
				}
				_ => updated = None,
			}
		}
		updated
	}

	/// One `name = value` of a literal, checked against its field when the type is known or an
	/// earlier spread gives it: the position of its field and its value.
	fn given_field(
		&mut self,
		body: &mut Body<'tree>,
		member: usize,
		literal: &mut Literal<'tree>,
	) -> Option<(usize, Value)> {
		let span = self.span(member);
		let (name, type_expression, value) = match syntax::member(self.tree, member) {
			Member::Field {
				mode: mode @ (FieldMode::Readonly | FieldMode::State),
				..
			} => {
				let word = match mode {
					FieldMode::State => "state",
					_ => "readonly",
				};
				let message = format!(
					"Write `{word}` on the field in the object type. Give the field an ordinary value here"
				);
				self.error(codes::READONLY_FIELD, message, span);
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
			Member::NotField => {
				self.error(
					codes::BLOCK_OF_FIELDS,
					"An object literal expects fields. Use `do { … }` for a block of statements",
					span,
				);
				return None;
			}
			Member::Spread(_) | Member::Invalid => return None,
		};
		let text = self.text(name);
		let owner = literal.object.and_then(|id| self.types.object_owner(id));
		if self.require_access(owner, text, span).is_none() {
			if let Some((position, _)) = Field::find(literal.known(), text) {
				literal.positions.push(position);
			}
			return None;
		}
		let is_repeated = literal.names.contains(&text);
		literal.names.push(text);
		// the position and the type of the field, if the type or an earlier spread has it
		let field = match Field::find(literal.known(), text) {
			Some((position, field)) => Some(Some((position, field.value_type))),
			None if literal.expected.is_none() => Some(None),
			None => None,
		};
		if field.is_none()
			&& let Some(object) = literal.object
			&& let Some(side) = self.side_named(Type::Object(object), text)
		{
			let message = format!(
				"Only a literal given alone to `add` can link its element: change `{}` once the element is stored",
				self.text(side.name)
			);
			self.error(codes::SIDE_INITIALIZER, message, name.span());
			return None;
		}
		let Some(field) = field.filter(|_| !is_repeated) else {
			// the value is still checked, for its own errors
			let _ = self.value(body, value, Wants::Value);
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
				if literal.component.is_some() {
					let computed = self.property_value(body, value, field_type)?;
					let setter =
						Field::find(literal.known(), &crate::components::setter_name(text));
					if let Some((setter, ty)) = setter.map(|(at, field)| (at, field.value_type)) {
						let set = self.property_setter(body, value, (text, ty))?;
						literal.positions.push(setter);
						literal.give_value(setter, set);
					}
					return Some((position, computed));
				}
				let wants = Wants::Type(written.flatten().unwrap_or(field_type));
				let checked = self.value(body, value, wants)?;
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
		Some((position, checked))
	}

	/// After the written values, take defaults in field order, then `none` for an
	/// optional field without one. Gives the names of the fields that still have no value.
	fn missing_fields(
		&mut self,
		body: &mut Body<'tree>,
		object: ObjectId,
		literal: &mut Literal<'tree>,
		span: SourceSpan,
	) -> Option<Vec<String>> {
		let mut missing = Vec::new();
		for (position, field) in literal.expected.take()?.into_iter().enumerate() {
			if literal.positions.contains(&position) {
				continue;
			}
			let value = if let Some(component) = literal.component {
				if let Some(key) = self.written_key(&field, span) {
					literal.give_value(position, key);
					continue;
				}
				if crate::components::is_setter(&field.name) {
					let none = Value::new(ExpressionKind::None, Type::None, span);
					if field.value_type.may_be_none() {
						literal
							.give_value(position, self.record_store(body, none, field.value_type)?);
					}
					continue;
				}
				match self.property_default(component, position, field.value_type)? {
					Some(value) => value,
					None => match self.absent_property(field.value_type, span) {
						Some(value) => value,
						None => {
							missing.push(format!("`{}`", field.name));
							continue;
						}
					},
				}
			} else if let Some(FieldDefault::Configuration(default)) = field.default {
				let value = self.configuration_default(default, field.value_type, span);
				literal.give(
					ObjectPart::ConfigurationDefault(position, value.expression),
					value.effects,
				);
				continue;
			} else if let Some(default) = field.default {
				self.initial_value(body, default, field.value_type, span)?
			} else if field.value_type.may_be_none() {
				Value::new(ExpressionKind::None, Type::None, span)
			} else {
				self.require_access(self.types.object_owner(object), &field.name, span)?;
				missing.push(format!("`{}`", field.name));
				continue;
			};
			literal.give_value(position, value);
			if !literal.effects.completes {
				break;
			}
		}
		Some(missing)
	}

	/// What an object receives for a field that its literal leaves out.
	pub(crate) fn initial_value(
		&mut self,
		body: &mut Body<'tree>,
		default: FieldDefault,
		value_type: Type,
		span: SourceSpan,
	) -> Option<Value> {
		match default {
			FieldDefault::Expression { node, owner } => {
				self.default_value(body, node, value_type, owner)
			}
			FieldDefault::Literal(ty) => self.only_value(ty, span),
			FieldDefault::Empty => self.empty_object(body, value_type, span),
			FieldDefault::Configuration(default) => {
				Some(self.configuration_default(default, value_type, span))
			}
		}
	}

	/// An object whose fields all have a default.
	pub(crate) fn empty_object(
		&mut self,
		body: &mut Body<'tree>,
		ty: Type,
		span: SourceSpan,
	) -> Option<Value> {
		let Type::Object(object) = ty else {
			return None;
		};
		let fields = self.types.fields(object).to_vec();
		let mut literal = Literal::new(Some(object), Some(fields), 0);
		self.missing_fields(body, object, &mut literal, span)?;
		let kind = ExpressionKind::Object(literal.given?);
		Some(Value::new(kind, ty, span).with(None, literal.effects))
	}

	/// Recheck in the literal's body. A loop inside a default has its own passes:
	/// two literals can use the same syntax node with different locals.
	fn default_value(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		value_type: Type,
		owner: Option<usize>,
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
		self.elsewhere(index, owner, |checker| {
			body.expanding_default(|body| checker.value(body, index, Wants::Type(value_type)))
		})
	}

	/// Checks an expression of a declaration for the code that uses it.
	pub(crate) fn elsewhere<T>(
		&mut self,
		index: usize,
		owner: Option<usize>,
		check: impl FnOnce(&mut Self) -> Option<T>,
	) -> Option<T> {
		let loops = std::mem::take(&mut self.loops);
		self.loops.rehearsing = loops.rehearsing.or(Some(Rehearsal::Default));
		let value = self.nested(self.span(index), 1, |checker| {
			checker.in_source(index, owner, check)
		});
		self.loops = loops;
		value
	}

	/// Each step from the root of an assigned place must be writable.
	pub fn writable_path(
		&mut self,
		body: &mut Body<'tree>,
		expression: &mut Expression,
		declarations: &mut Vec<Statement>,
	) -> Option<FieldPath> {
		self.place_path(body, expression, declarations, true)
	}

	/// Read and write paths must both keep each index fixed for the duration of a use.
	pub fn place_path(
		&mut self,
		body: &mut Body<'tree>,
		expression: &mut Expression,
		declarations: &mut Vec<Statement>,
		writing: bool,
	) -> Option<FieldPath> {
		match &mut expression.kind {
			ExpressionKind::Local(_) => Some(Vec::new()),
			ExpressionKind::Slice(_) | ExpressionKind::Do(_) | ExpressionKind::Sequence(_)
				if writing =>
			{
				self.error(
					codes::NOT_MUTABLE,
					"This expression gives a copy, which cannot be assigned",
					expression.span,
				);
				None
			}
			ExpressionKind::Length(..) | ExpressionKind::Capacity(..) => {
				self.error(
					codes::COMPUTED_PROPERTY,
					"A computed property cannot be assigned",
					expression.span,
				);
				None
			}
			ExpressionKind::Index {
				array,
				input,
				index,
			} => {
				let mut path = self.place_path(body, array, declarations, writing)?;
				// Every earlier index is stable now. Check this step before the next
				// index or the value of the assignment has a chance to run.
				if let Some(input) = input.take() {
					let selects = matches!(input, IndexInput::MapSlot { .. });
					let (local, value) = match input {
						IndexInput::View(_) | IndexInput::Returned { .. } => {
							self.error(
								codes::EXPECTED_PLACE,
								"Name the reference with `use` before writing through it",
								expression.span,
							);
							return None;
						}
						IndexInput::Length(local) => (
							local,
							Expression {
								kind: ExpressionKind::Length(array.clone(), LengthUse::Bound),
								value_type: Type::Integer(self.integer()),
								span: array.span,
							},
						),
						IndexInput::MapSlot { table, key, .. } => {
							index.facts = IndexFacts::map_key(body, *key);
							(table, (**array).clone())
						}
						IndexInput::Within(local) | IndexInput::Find(local) => {
							(local, (**array).clone())
						}
					};
					declarations.push(if selects {
						Statement::Borrow { local, value }
					} else {
						Statement::Declare { local, value }
					});
				}
				// The read of a compound assignment and every write of an update share this index.
				let operand = &mut index.operand;
				let stable = match operand.kind {
					ExpressionKind::Integer(_) => true,
					ExpressionKind::Local(local) => !body.local(local)?.kind.is_mutable(),
					_ => false,
				};
				if !stable {
					let local = body.temporary(operand.span, operand.value_type)?;
					let held = Expression {
						kind: ExpressionKind::Local(local),
						..*operand
					};
					let value = std::mem::replace(operand, held);
					AccessState::remember(body, local, &value);
					declarations.push(Statement::Declare { local, value });
				}
				path.push(PathStep::Index(array.value_type, index.clone()));
				Some(path)
			}
			ExpressionKind::SharedField { object, field } => {
				let mut path = self.place_path(body, object, declarations, writing)?;
				if writing {
					if !field.has_one_type(&self.types) {
						self.narrow_before_write(expression.span);
						return None;
					}
					for choice in &field.choices {
						self.writable_field(
							Type::Object(choice.object),
							choice.field,
							expression.span,
						)?;
					}
				}
				path.push(PathStep::Shared(field.clone()));
				Some(path)
			}
			ExpressionKind::If { .. } if writing => {
				self.narrow_before_write(expression.span);
				None
			}
			ExpressionKind::Field { object, field } => {
				let mut path = self.place_path(body, object, declarations, writing)?;
				path.push(if writing {
					self.writable_field(object.value_type, *field, expression.span)?
				} else {
					PathStep::Field(object.value_type, *field)
				});
				Some(path)
			}
			_ => None,
		}
	}

	/// Methods, including specializations of the declaring type, may
	/// update their own readonly fields through a mutable receiver.
	pub(super) fn may_write_field(&self, object: ObjectId, field: usize) -> bool {
		self.types.fields(object)[field].mode != FieldMode::Readonly
			|| self.same_declaration(self.types.object_owner(object), self.method_owner)
	}

	pub(super) fn same_declaration(&self, owner: Option<usize>, other: Option<usize>) -> bool {
		owner.zip(other).is_some_and(|(target, caller)| {
			self.declared_types[target].name == self.declared_types[caller].name
		})
	}

	pub fn writable_field(
		&mut self,
		object: Type,
		field: usize,
		span: SourceSpan,
	) -> Option<PathStep> {
		if let Type::Object(id) = object
			&& !self.may_write_field(id, field)
		{
			let member = &self.types.fields(id)[field];
			self.error(
				codes::READONLY_FIELD,
				format!(
					"The field `{}` is readonly: give it a value in the literal",
					member.name
				),
				span,
			);
			return None;
		}
		Some(PathStep::Field(object, field))
	}

	/// A local can shadow the name of a type in a qualified member.
	pub fn type_qualifier(&mut self, body: &Body, index: usize) -> Option<Type> {
		if let Some((generic, arguments)) = self.generic_at(Some(body), index)
			&& !generic.is_function()
		{
			return self.applied_type(generic, arguments.unwrap_or_default(), self.span(index));
		}
		let View::Name(name) = syntax::view(self.tree, index) else {
			return None;
		};
		let text = self.text(name);
		if body.lookup(text).is_some() {
			return None;
		}
		if text == "CapacityError" {
			return self.builtin_error(text).map(Type::Tagged);
		}
		if let Some(argument) = self.bound_type(text) {
			return Some(argument);
		}
		let position = self.declared_type(text)?;
		self.resolved(position, name.span())
	}

	/// `a.b.c` starts with a value or a qualified member. Each step after the first
	/// nests one level deeper.
	pub fn access(
		&mut self,
		body: &mut Body<'tree>,
		operands: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		// A test narrows the place of a union in the storage of the constant that holds it.
		if let Some(constant) = self.constant_field(Some(body), operands)
			&& !(constant.as_ref()).is_some_and(|constant| matches!(constant.ty, Type::Union(_)))
		{
			return self.constant_value(body, &constant?, span);
		}
		let (&first, names) = operands.split_first()?;
		self.nested(span, names.len().saturating_sub(1), |checker| {
			let qualified = checker.qualified(Some(body), operands)?;
			let (qualifier, names) = match qualified {
				Some((Reference::Type(position), len)) => {
					(Some(checker.resolved(position, span)?), &operands[len..])
				}
				Some((Reference::Value(declaration), len)) => {
					let value = checker.read_global(body, declaration, span)?;
					return operands[len..].iter().try_fold(value, |value, &name| {
						checker.step(body, value, Step::Field(name))
					});
				}
				Some((Reference::Sleep, _)) => return checker.sleep(span),
				Some((Reference::Function(function), len)) => {
					let value = checker.function_value(function, span)?;
					return operands[len..].iter().try_fold(value, |value, &name| {
						checker.step(body, value, Step::Field(name))
					});
				}
				None => (checker.type_qualifier(body, first), names),
			};
			let (value, names) = if let Some((&member, rest)) = names.split_first()
				&& let Some(qualifier) = qualifier
				&& let View::Name(name) = syntax::view(checker.tree, member)
			{
				let member_span = SourceSpan::new(span.start, name.span().end);
				let value = match qualifier {
					ty if let Some(function) = checker.method_id(ty, checker.text(name)) => {
						let owner = checker.functions[function.0 as usize].owner;
						checker.require_access(owner, checker.text(name), member_span)?;
						checker.function_value(function, member_span)?
					}
					Type::Fields(id) => return checker.qualified_flags(id, names, span),
					Type::Enumeration(id) => checker.enumeration_property(id, name, member_span)?,
					_ => {
						let id = checker.union_member(qualifier, member, member_span)?;
						checker.bare_member(id, member_span)?
					}
				};
				(value, rest)
			} else if let Some((&member, rest)) = names.split_first()
				&& let Some(value_type) = checker.builtin_type(body, first)
				&& let View::Name(name) = syntax::view(checker.tree, member)
			{
				let member_span = SourceSpan::new(span.start, name.span().end);
				let receiver = Receiver::Type(value_type);
				(
					checker.builtin_member(receiver, name, None, member_span)?,
					rest,
				)
			} else {
				if qualifier.is_some() && qualified.is_some() {
					checker.type_as_value(span);
					return None;
				}
				(checker.value(body, first, Wants::Operand)?, names)
			};
			names.iter().try_fold(value, |value, &name| {
				checker.step(body, value, Step::Field(name))
			})
		})
	}

	/// `left?.a.b?.c`: a safe access on the value of `left`.
	pub fn safe_access(
		&mut self,
		body: &mut Body<'tree>,
		left: usize,
		steps: &[(bool, Step)],
		wants: Wants,
		span: SourceSpan,
	) -> Option<Value> {
		// A method can change the element that a lookup finds.
		let calls = steps.iter().any(|(_, step)| matches!(step, Step::Call(_)));
		let wants = if calls || wants == Wants::Reference {
			Wants::Reference
		} else {
			Wants::Operand
		};
		let left = self.value(body, left, wants)?;
		self.check_borrowed_input(body, &left);
		Some(self.safe_read(body, left, steps)?.at(span))
	}

	/// The test and the rest of the optional chain use the same place.
	/// In particular a method may modify an indexed payload, and the index
	/// is not evaluated again after checking for `none`.
	fn held_receiver(
		&mut self,
		body: &mut Body<'tree>,
		subject: Value,
		span: SourceSpan,
		calls: bool,
		test: impl FnOnce(&mut Self, &mut Body<'tree>, LocalId) -> Option<Value>,
	) -> Option<Value> {
		if let ExpressionKind::Local(local) = subject.expression.kind {
			return test(self, body, local);
		}
		let placed = crate::iteration::place_root(&subject.expression).is_some();
		if !calls || !placed {
			let fresh = calls && self.fresh_input(body, &subject.expression);
			return self.held(body, subject, span, |checker, body, local| {
				if fresh {
					body.locals[local.0 as usize].kind = LocalKind::Mutable;
				}
				test(checker, body, local)
			});
		}
		body.open_scope();
		let result = self.nested(span, 1, |checker| {
			let (binding, effects) = checker.borrow_place(body, None, None, subject, false)?;
			let Statement::Borrow { local, .. } = binding else {
				unreachable!()
			};
			let mut value = test(checker, body, local)?.into_block();
			value.prepend(binding, effects);
			Some(value.into_value(span))
		});
		body.close_scope();
		result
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
		if !left.effects.completes {
			return Some(left);
		}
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
			let mut value = checker.local_value(body, local, left_span)?;
			let mut steps = path.iter().peekable();
			let mut chain = None;
			while let Some(&(_, step)) = steps.next() {
				if !value.effects.completes {
					return Some(value);
				}
				if let Step::Field(name) = step
					&& let Some(&&(_, Step::Call(node))) = steps.peek()
				{
					steps.next();
					let (explicit, arguments) = syntax::step_arguments(checker.tree, node)?;
					let at = SourceSpan::new(value.span().start, checker.span(node).end);
					let is_followed = matches!(steps.peek(), Some((_, Step::Field(_))));
					checker.reads_chain = is_followed.then_some(at);
					let wants = if steps.peek().is_none() && rest.is_empty() {
						Wants::Any
					} else {
						Wants::Reference
					};
					let result = match chain.take() {
						Some(chain) => {
							let given = (explicit, arguments);
							checker.chain_method(body, chain, name, given, is_followed, at)
						}
						None => {
							let target = MethodTarget::Value(Box::new(value.clone()), name);
							checker.method_call(body, target, explicit, arguments, wants, at)
						}
					};
					checker.reads_chain = None;
					chain = checker.chain.take().map(|chain| *chain);
					if chain.is_none() {
						value = result?;
					}
				} else {
					value = checker.step(body, value, step)?;
				}
			}
			match rest {
				[] => checker.no_side(&value).map(|()| value),
				_ => checker.safe_read(body, value, rest),
			}
		};
		self.nested(span, path.len(), |checker| {
			let test_receiver = |checker: &mut Self,
			                     body: &mut Body<'tree>,
			                     local,
			                     receiver: Option<Expression>| {
				let test = checker.alternative_test(body, local, Type::None, left_span)?;
				let mut leaving = None;
				body.split(&test.condition(), false, &mut leaving);
				let read = read(checker, body, local);
				body.rejoin(leaving);
				let read = read?;
				let (value_type, then_block) = if read.value_type() == Type::Void {
					(Type::Void, Default::default())
				} else {
					let none = Value::new(ExpressionKind::None, Type::None, span);
					(checker.optional(read.value_type()), none.into_block().block)
				};
				let effects = test.effects.then(read.effects.optional());
				let kind = match receiver {
					Some(receiver) => ExpressionKind::OptionalField {
						receiver: Box::new(receiver),
						local,
						absent: Box::new(test.expression),
						field: Box::new(read.expression),
					},
					None => ExpressionKind::If {
						condition: Box::new(test.expression),
						then_block,
						else_block: Some(read.into_block().block),
					},
				};
				Some(Value::new(kind, value_type, span).with(None, effects))
			};
			let names_side = checker.names_side(left.value_type(), steps);
			if !names_side && steps.iter().all(|(_, step)| matches!(step, Step::Field(_))) {
				if let ExpressionKind::Local(local) = left.expression.kind {
					return test_receiver(checker, body, local, Some(left.expression));
				}
				body.open_scope();
				let result = checker.nested(span, 1, |checker| {
					let local = body.temporary(left_span, left.value_type())?;
					let (statement, effects) =
						crate::statements::initialize(checker, body, local, left, None);
					let Statement::Declare { value, .. } = statement else {
						unreachable!()
					};
					let mut result = test_receiver(checker, body, local, Some(value))?;
					result.effects = effects.then(result.effects);
					Some(result)
				});
				body.close_scope();
				result
			} else {
				let calls =
					names_side || steps.iter().any(|(_, step)| matches!(step, Step::Call(_)));
				checker.held_receiver(body, left, span, calls, |checker, body, local| {
					test_receiver(checker, body, local, None)
				})
			}
		})
	}

	/// Whether a path reads a side, which needs the place of its element.
	fn names_side(&mut self, ty: Type, steps: &[(bool, Step)]) -> bool {
		let mut ty = self.without_none(ty).unwrap_or(ty);
		for (_, step) in steps {
			let (Type::Object(id), Step::Field(node)) = (ty, step) else {
				return false;
			};
			let Some(name) = syntax::identifier(self.tree, *node) else {
				return false;
			};
			let text = self.text(name);
			let Some((_, field)) = Field::find(self.types.fields(id), text) else {
				return self.side_named(ty, text).is_some();
			};
			ty = field.value_type;
		}
		false
	}

	/// One step of a path on a value: the field that a name reads, or an item.
	fn step(&mut self, body: &mut Body<'tree>, value: Value, step: Step) -> Option<Value> {
		self.check_borrowed_input(body, &value);
		if !value.effects.completes {
			return Some(value);
		}
		match step {
			Step::Field(name) => match syntax::view(self.tree, name) {
				View::Name(name) => self.field(body, value, name),
				_ => None,
			},
			Step::Call(node) => {
				let span = SourceSpan::new(value.span().start, self.span(node).end);
				let (explicit, arguments) = syntax::step_arguments(self.tree, node)?;
				if !explicit.is_empty() {
					self.error(
						codes::GENERIC_ARITY,
						"This function value takes no generic arguments",
						span,
					);
					return None;
				}
				self.indirect_call(body, value, arguments, span)
			}
			Step::Item { index, node } => {
				let span = SourceSpan::new(value.span().start, self.span(node).end);
				self.item_of(body, value, index, span, false)
			}
		}
	}

	pub fn require_access(
		&mut self,
		owner: Option<usize>,
		text: &str,
		span: SourceSpan,
	) -> Option<()> {
		// Different specializations of one declaration share its private scope.
		if text.starts_with('#') && !self.same_declaration(owner, self.method_owner) {
			self.error(
				codes::PRIVATE_MEMBER,
				format!("Only functions of the declaring type can use `{text}`"),
				span,
			);
			return None;
		}
		Some(())
	}

	/// The declarations of the objects that a value of this type can be.
	fn owners(&self, ty: Type) -> Vec<Option<usize>> {
		let owner = |member: &Type| {
			let object = match *member {
				Type::Object(id) => Some(id),
				Type::Tagged(id) => self.types.object_payload(id),
				_ => None,
			};
			object.and_then(|id| self.types.object_owner(id))
		};
		self.types.members(&ty).iter().map(owner).collect()
	}

	/// Whether the code being checked can name a field of this type.
	pub(crate) fn sees_field(&self, ty: Type, text: &str) -> bool {
		let is_own = |&owner: &Option<usize>| self.same_declaration(owner, self.method_owner);
		!text.starts_with('#') || self.owners(ty).iter().all(is_own)
	}

	pub fn field_access(&mut self, ty: Type, name: Name) -> Option<()> {
		let text = self.text(name);
		if text.starts_with('#') {
			for owner in self.owners(ty) {
				self.require_access(owner, text, name.span())?;
			}
		}
		Some(())
	}

	/// The field `name` of an object, with the facts of its place when it has one.
	fn field(&mut self, body: &mut Body<'tree>, mut object: Value, name: Name) -> Option<Value> {
		if let Some(many) = object.side.take() {
			let span = SourceSpan::new(object.span().start, name.span().end);
			let size = if many.is_list() { "length" } else { "size" };
			if self.text(name) == size {
				return Some(self.length(object, span));
			}
			return self.builtin_member(Receiver::Type(many.ty), name, None, span);
		}
		self.field_access(object.value_type(), name)?;
		if self
			.value_method(object.value_type(), self.text(name))
			.is_some()
		{
			if body.assigned_field == Some(name.span()) {
				self.error(
					codes::COMPUTED_PROPERTY,
					"A method belongs to its type. Declare a function field to replace it on an instance",
					name.span(),
				);
			} else {
				self.error(
					codes::UNKNOWN_MEMBER,
					"Call this method here, or read it through its type to pass it as a function",
					name.span(),
				);
			}
			return None;
		}
		if let Some(field) = self.shared_field(object.value_type(), self.text(name)) {
			let span = SourceSpan::new(object.span().start, name.span().end);
			let value = self.read_shared_field(body, object, field, span)?;
			return self.observed_field(body, value);
		}
		let object = self.present(object, ".")?;
		let object = self.object_data(object);
		let span = SourceSpan::new(object.span().start, name.span().end);
		let text = self.text(name);
		match object.value_type() {
			Type::Object(id) => {
				if let Some((position, _)) = Field::find(self.types.fields(id), text) {
					let field = self.field_at(object, id, position, span);
					let field = self.observed_field(body, field)?;
					return self.read_property(body, field);
				}
				if let Some(side) = self.side_named(object.value_type(), text) {
					if body.assigned_field == Some(name.span()) {
						self.relations.assigned = Some(Box::new((object, side)));
						return None;
					}
					return self.read_side(body, object, side, span);
				}
			}
			Type::Enumeration(_) | Type::Tagged(_) => {}
			_ => return self.builtin_member(Receiver::Value(Box::new(object)), name, None, span),
		}
		if self.unconstrained_operation(object.value_type(), text, name.span())
			|| self.is_wrong_side(object.value_type(), text)
		{
			return None;
		}
		let message = format!(
			"{} has no field `{text}`",
			self.describe(object.value_type())
		);
		self.error(codes::UNKNOWN_MEMBER, message, name.span());
		None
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
		object.field(position, value_type).at(span)
	}
}

impl Value {
	pub fn field(self, field: usize, value_type: Type) -> Self {
		let span = self.span();
		let kind = ExpressionKind::Field {
			object: Box::new(self.expression),
			field,
		};
		Self::new(kind, value_type, span).with(None, self.effects)
	}
}

/// What an object literal has gathered so far.
struct Literal<'tree> {
	object: Option<ObjectId>,
	/// The literal is an element of this component.
	component: Option<usize>,
	/// The names given, in the written order.
	names: Vec<&'tree str>,
	/// The fields of the type, when it is known.
	expected: Option<Vec<Field>>,
	/// The positions of the fields that a value or a spread gives.
	positions: Vec<usize>,
	/// The parts given, or `None` after an error.
	given: Option<Vec<ObjectPart>>,
	/// Without a type, the fields that the values and the spreads give.
	fields: Vec<Field>,
	effects: Effects,
}

impl Literal<'_> {
	fn new(object: Option<ObjectId>, expected: Option<Vec<Field>>, capacity: usize) -> Self {
		Literal {
			object,
			component: None,
			names: Vec::with_capacity(capacity),
			expected,
			positions: Vec::with_capacity(capacity),
			given: Some(Vec::with_capacity(capacity)),
			fields: Vec::with_capacity(capacity),
			effects: Effects::NONE,
		}
	}

	/// The fields known so far: those of the type, or else those given.
	fn known(&self) -> &[Field] {
		self.expected.as_deref().unwrap_or(&self.fields)
	}

	fn give_value(&mut self, position: usize, value: Value) {
		self.give(ObjectPart::Value(position, value.expression), value.effects);
	}

	/// A part replaces the fields that an earlier spread gives.
	fn give(&mut self, part: ObjectPart, effects: Effects) {
		self.effects = self.effects.then(effects);
		let Some(given) = &mut self.given else {
			return;
		};
		let gives = |position: usize| match &part {
			ObjectPart::Value(given, _) | ObjectPart::ConfigurationDefault(given, _) => {
				*given == position
			}
			ObjectPart::Spread { fields, .. } => fields.iter().any(|&(_, to)| to == position),
		};
		for earlier in given.iter_mut() {
			if let ObjectPart::Spread { fields, .. } = earlier {
				fields.retain(|&(_, to)| !gives(to));
			}
		}
		given.push(part);
	}
}
