//! Components. A component declares the type of its elements: an object with one function for each
//! property, which computes its value in the code that wrote the element. See `design/checker.md`.

use std::collections::HashMap;

use fa_parser::{Name, SourceSpan};

use crate::check::Checker;
use crate::checked::{
	ExpressionKind, Field, FieldMode, FunctionId, FunctionType, ObjectOrigin, PlatformFile, Type,
};
use crate::codes;
use crate::functions::{DefaultArgument, LocalDeclaration, PropertyCode};
use crate::scopes::{Body, ReturnRule};
use crate::syntax::{self, View};
use crate::values::Value;

mod display;
mod exports;
mod mutable;
mod places;
mod platform;
mod primitives;
mod renderers;

pub(crate) use display::Written;
pub(crate) use mutable::{is_setter, setter_name};
pub(crate) use renderers::Renderer;

/// The components of the program.
#[derive(Default)]
pub(crate) struct Components<'tree> {
	/// The defaults of the properties of each one, by the position of its declaration.
	defaults: HashMap<usize, Vec<Option<usize>>>,
	/// Those that give a value.
	pub renderers: Vec<Renderer<'tree>>,
	/// The one that displays.
	pub display: Option<Renderer<'tree>>,
	/// The module value that keeps the elements of the instances of each component on the display.
	displayed: HashMap<usize, Name>,
	/// The files of its platform, by their positions, or `None` for one that can't be used.
	platform: HashMap<usize, Option<PlatformFile>>,
	/// The functions that create the instances.
	pub functions: HashMap<Instance, usize>,
	pub instances: HashMap<usize, Instance>,
}

/// What creates an instance: a component, and what becomes of its tree.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Instance {
	pub component: usize,
	pub rendering: Rendering,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Rendering {
	/// The body is only checked, since the program can leave it out.
	Checked,
	/// This renderer gives a value.
	Value(usize),
	/// It stays on the display.
	Display,
}

/// Code that can only compute a value, through all its calls.
pub(crate) struct Computation {
	pub function: FunctionId,
	pub code: &'static str,
	pub message: String,
	pub span: SourceSpan,
}

const IMPURE_PROPERTY: &str = "This code gives a value to a component, so it can only compute it. It, or a function that it calls, prints, changes something outside, starts a task or reads a `mutable` module value: do this in a function that gives no value, or in a `watch` block";

impl<'tree> Checker<'tree> {
	/// The type of the elements of the component declared at this position.
	pub(crate) fn element_type(
		&mut self,
		position: usize,
		statements: &'tree [usize],
	) -> Option<Type> {
		self.types.has_components = true;
		let mut fields: Vec<Field> = match self.is_any_element(position) {
			true => self.any_element()?,
			false => Vec::new(),
		};
		let mut defaults = Vec::new();
		let mut setters = Vec::new();
		let mut is_valid = true;
		for &statement in statements {
			let View::Property {
				name,
				is_mutable,
				type_expression,
				default,
			} = syntax::view(self.tree, statement)
			else {
				continue;
			};
			let text = self.text(name);
			if Field::find(&fields, text).is_some() {
				let message = format!("The property `{text}` is already declared");
				self.error(codes::DECLARED_TWICE, message, name.span());
				is_valid = false;
				continue;
			}
			let written = self.written_type(type_expression, false);
			let Some(written) = written.filter(|_| self.valid_name(name)) else {
				is_valid = false;
				continue;
			};
			let value_type = self.received_type(written);
			if is_mutable {
				setters.push(self.setter_field(text, value_type, default.is_some()));
			}
			fields.push(Field {
				mode: FieldMode::Readonly,
				..Field::new(text.to_owned(), self.property_type(value_type))
			});
			defaults.push(default);
		}
		defaults.resize(defaults.len() + setters.len(), None);
		fields.append(&mut setters);
		self.components.defaults.insert(position, defaults);
		if self.components.display.is_some() && !self.is_any_element(position) {
			fields.push(self.element_key());
		}
		let origin = ObjectOrigin::Component(position);
		is_valid.then(|| Type::Object(self.types.object_with_origin(origin, fields)))
	}

	/// The type of the field that computes a property.
	fn property_type(&mut self, value_type: Type) -> Type {
		self.add_signature(FunctionType {
			is_lent: true,
			..FunctionType::of_block(value_type)
		})
	}

	/// What a component receives for a type: a function that it is given stays in its code.
	pub(crate) fn received_type(&mut self, ty: Type) -> Type {
		match ty {
			Type::Function(id) if !self.types.function(id).is_lent => {
				let mut signature = self.types.function(id).clone();
				signature.is_lent = true;
				if !signature.result.has_values() {
					let access = std::mem::take(&mut *signature.contract.access);
					*signature.contract.access = access.handling_events();
				}
				self.add_signature(signature)
			}
			Type::Union(id) => {
				let alternatives = self.types.alternatives(id).to_vec();
				let alternatives = alternatives.into_iter().map(|ty| self.received_type(ty));
				let alternatives: Vec<_> = alternatives.collect();
				self.types.union(alternatives)
			}
			_ => ty,
		}
	}

	/// A function that gives elements receives functions as a component does, since it can give them
	/// to these elements.
	pub(crate) fn receive_handlers(
		&mut self,
		start: &mut Body,
		defaults: &[Option<DefaultArgument>],
		result: Option<Type>,
	) {
		if !result.is_some_and(|result| self.types.holds_lent(result)) {
			return;
		}
		for (parameter, default) in start.locals.iter_mut().zip(defaults) {
			let ty = parameter.value_type.filter(|_| default.is_none());
			parameter.value_type = ty.map(|ty| self.received_type(ty)).or(parameter.value_type);
		}
	}

	/// The function that computes the property of an element, from the expression written there.
	pub(crate) fn property_value(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		property: Type,
	) -> Option<Value> {
		let Type::Function(id) = property else {
			return None;
		};
		let expected = self.types.function(id).clone();
		let mut declaration = LocalDeclaration {
			property: Some(PropertyCode::Computes),
			..LocalDeclaration::default()
		};
		let known = self.diagnostics.len();
		let value = self.nested(self.span(index), 1, |checker| {
			checker.with_declaration(body, index, Some(&expected), false, &mut declaration)
		});
		if value.is_none() {
			self.explain_narrowed(body, index, known);
		}
		let value = value?;
		self.gives_value(body, &value)?;
		Some(value)
	}

	/// A function that gives a value to a component runs at any time, so it changes nothing.
	pub(crate) fn gives_value(&mut self, body: &Body, function: &Value) -> Option<()> {
		let Type::Function(id) = function.value_type() else {
			return None;
		};
		let access = &self.types.function(id).contract.access;
		if !access.requirements.is_empty() {
			let message = "A component calls this code later, where nothing provides what it requires. Read the value before the element: `let value = …`";
			self.error(codes::STORED_REQUIREMENT, message, function.span());
			return None;
		}
		if !access.changes_nothing() || body.access.captures.is_changing(&function.expression) {
			self.impure_property(function.span());
			return None;
		}
		if let ExpressionKind::Closure(code, _) = function.expression.kind {
			self.only_computes(code, function.span());
		}
		Some(())
	}

	pub(crate) fn impure_property(&mut self, span: SourceSpan) {
		self.error(codes::IMPURE_PROPERTY, IMPURE_PROPERTY, span);
	}

	/// Checks the defaults where the component declares them, whether an element uses them or not.
	pub(crate) fn check_property_defaults(&mut self, component: usize) -> Option<()> {
		let Type::Object(element) = self.declared_types[component].known()? else {
			return None;
		};
		let defaults = self.components.defaults.get(&component)?.clone();
		for (position, default) in defaults.into_iter().enumerate() {
			if let Some(index) = default {
				let property = self.types.fields(element)[position].value_type;
				let mut body = Body::new(ReturnRule::FieldDefault);
				self.property_value(&mut body, index, property);
			}
		}
		Some(())
	}

	/// The default of a property reads nothing of the element, and its value is alive too.
	pub(crate) fn property_default(
		&mut self,
		component: usize,
		position: usize,
		property: Type,
	) -> Option<Option<Value>> {
		let known = self.components.defaults.get(&component)?;
		let Some(index) = known[position] else {
			return Some(None);
		};
		let value = self.elsewhere(index, Some(component), |checker| {
			let mut body = Body::new(ReturnRule::FieldDefault);
			checker.property_value(&mut body, index, property)
		})?;
		Some(Some(value))
	}

	/// The value of `none`, for an optional property that an element leaves out.
	pub(crate) fn absent_property(&mut self, property: Type, span: SourceSpan) -> Option<Value> {
		let Type::Function(id) = property else {
			return None;
		};
		let expected = self.types.function(id).result;
		if !expected.may_be_none() {
			return None;
		}
		let mut body = Body::new(ReturnRule::Property);
		let none = Value::new(ExpressionKind::None, Type::None, span);
		let none = self.record_store(&mut body, none, expected)?;
		let checked = crate::check::checked_body(body, none.into_block().block)?;
		let function = self.generated_function("property", span, 0, expected, checked);
		let kind = ExpressionKind::Closure(function, Vec::new());
		Some(Value::new(kind, property, span))
	}

	/// The program can run this function at any time, or skip it.
	pub(crate) fn only_computes(&mut self, function: FunctionId, span: SourceSpan) {
		if self.loops.rehearsing.is_none() {
			self.computations.push(Computation {
				function,
				code: codes::IMPURE_PROPERTY,
				message: IMPURE_PROPERTY.to_owned(),
				span,
			});
		}
	}

	/// An element gives its properties one by one.
	pub(crate) fn gives_all_fields(&mut self, ty: Type, span: SourceSpan) -> Option<()> {
		let is_element = |&member: &Type| self.types.is_element(member);
		if self.types.members(&ty).iter().any(is_element) {
			let message = "An element computes each of its properties when it is read: name those that you need";
			self.error(codes::INVALID_SPREAD, message, span);
			return None;
		}
		Some(())
	}

	/// The value of a field. An element computes it.
	pub(crate) fn read_property(
		&mut self,
		body: &mut Body<'tree>,
		property: Value,
	) -> Option<Value> {
		let is_element = matches!(&property.expression.kind, ExpressionKind::Field { object, .. }
			if self.types.is_element(object.value_type));
		let Type::Function(id) = property.value_type() else {
			return Some(property);
		};
		if !is_element {
			return Some(property);
		}
		let signature = self.types.function(id).clone();
		let (span, effects) = (property.span(), property.effects);
		self.invoke(
			body,
			&signature,
			(property, None),
			Vec::new(),
			effects,
			span,
		)
	}
}
