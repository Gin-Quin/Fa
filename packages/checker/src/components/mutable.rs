//! The mutable properties of a component. An element has two functions for each of them: one
//! computes its value, as for the other properties, and one writes the place that it stands for.
//! In the component, it is a derived value that the code can change: each change then gives the
//! whole value to the second function.

use fa_parser::{Diagnostic, Name, SourceSpan};

use super::Instance;
use crate::check::Checker;
use crate::checked::{
	ExpressionKind, Field, FieldMode, FunctionType, Kind, LocalId, Statement, Type,
};
use crate::codes;
use crate::functions::{LocalDeclaration, PropertyCode};
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::values::{BlockValue, Value};

/// No code can write this name of a field.
pub(crate) fn setter_name(property: &str) -> String {
	format!("#{property}")
}

pub(crate) fn is_setter(field: &str) -> bool {
	field.starts_with('#')
}

impl<'tree> Checker<'tree> {
	/// The field with the function that writes the place. An element without a place has none.
	pub(super) fn setter_field(
		&mut self,
		property: &str,
		value_type: Type,
		is_optional: bool,
	) -> Field {
		let mut signature = FunctionType {
			is_lent: true,
			parameters: vec![value_type],
			names: vec![Name::default()],
			..FunctionType::of_block(Type::Void)
		};
		let access = std::mem::take(&mut *signature.contract.access);
		*signature.contract.access = access.handling_events();
		let mut setter = self.add_signature(signature);
		if is_optional {
			setter = self.optional(setter);
		}
		Field {
			mode: FieldMode::Readonly,
			..Field::new(setter_name(property), setter)
		}
	}

	/// The function that writes the place given here to a mutable property.
	pub(crate) fn property_setter(
		&mut self,
		body: &mut Body<'tree>,
		place: usize,
		(property, setter): (&str, Type),
	) -> Option<Value> {
		let Type::Function(id) = self.types.alternative(setter, Kind::Function)? else {
			return None;
		};
		let expected = self.types.function(id).clone();
		let mut declaration = LocalDeclaration {
			property: Some(PropertyCode::Writes),
			..LocalDeclaration::default()
		};
		let known = self.diagnostics.len();
		let value = self.nested(self.span(place), 1, |checker| {
			checker.with_declaration(body, place, Some(&expected), false, &mut declaration)
		});
		if value.is_none() {
			let mut errors = self.diagnostics.iter_mut().skip(known);
			if let Some(error) = errors.next() {
				explain_place(error, property);
			}
		}
		self.record_store(body, value?, setter)
	}

	/// The function that writes a mutable property of the instance. When the element gives no
	/// place, it writes `own`, the value that the instance keeps.
	pub(crate) fn instance_setter(
		&mut self,
		body: &mut Body<'tree>,
		instance: Instance,
		(name, property): (Name, LocalId),
		own: Option<LocalId>,
	) -> Option<Statement> {
		let span = name.span();
		let value_type = body.local(property)?.value_type?;
		let (field, setter) = self.setter_of(instance.component, name)?;
		let function = self.types.alternative(setter, Kind::Function)?;
		let mut closure = self.written_closure(
			body,
			(ReturnRule::NotWritten, "property", &[value_type]),
			span,
			&mut |checker, body, outer| {
				let element = checker.given_element(body, outer, instance, span)?;
				let Type::Object(id) = element.value_type() else {
					return None;
				};
				let present = checker.field_at(element, id, field, span);
				let given = checker.local_value(body, LocalId(0), span)?;
				let Some(own) = own else {
					let call = checker.call_function(body, present, vec![given], span)?;
					return Some(call.into_block());
				};
				let own = checker.captured(body, outer, own, span)?;
				let ExpressionKind::Local(own) = own.expression.kind else {
					return None;
				};
				let written = checker.held(body, present, span, |checker, body, local| {
					let present = Value::new(ExpressionKind::Local(local), function, span);
					let call = checker.call_function(body, present, vec![given.clone()], span)?;
					checker.check_write(body, own, &[], span)?;
					let mut given = given;
					given.expression.wrap(ExpressionKind::Copy);
					let mut keep = BlockValue::empty();
					keep.push(Statement::Assign {
						local: own,
						path: Vec::new(),
						value: given.expression,
					});
					let choices = vec![(function, call), (Type::None, keep.into_value(span))];
					checker.select_alternative(body, local, choices, Type::Void, span)
				})?;
				Some(written.into_block())
			},
		)?;
		closure.expression.value_type = function;
		let local = body.temporary(span, function)?;
		body.setters.insert(property, local);
		Some(Statement::Declare {
			local,
			value: closure.expression,
		})
	}

	/// The field of the elements that writes this mutable property.
	pub(crate) fn setter_of(&self, component: usize, name: Name) -> Option<(usize, Type)> {
		let Type::Object(element) = self.declared_types[component].known()? else {
			return None;
		};
		let fields = self.types.fields(element);
		let (position, field) = Field::find(fields, &setter_name(self.text(name)))?;
		Some((position, field.value_type))
	}

	/// Whether the element gives a place to the property whose setter is this field.
	pub(crate) fn has_place(
		&mut self,
		body: &mut Body<'tree>,
		element: Value,
		setter: usize,
	) -> Option<Value> {
		let Type::Object(id) = element.value_type() else {
			return None;
		};
		let span = element.span();
		let setter = self.field_at(element, id, setter, span);
		self.held(body, setter, span, |_, _, local| {
			let alternative = Type::None;
			let is_none = ExpressionKind::Is { local, alternative };
			Some(Checker::negation(Value::new(is_none, Type::Boolean, span)))
		})
	}

	/// The function that writes this mutable property, in the instance or in a function inside it.
	fn setter(
		&mut self,
		body: &mut Body<'tree>,
		property: LocalId,
		span: SourceSpan,
	) -> Option<Value> {
		if let Some(&setter) = body.setters.get(&property) {
			return self.local_value(body, setter, span);
		}
		let source = body.local(property)?.capture_from?;
		let mut outer = body.outer.take()?;
		let setter = self.setter(&mut outer, source, span);
		let captured = setter.and_then(|setter| match setter.expression.kind {
			ExpressionKind::Local(setter) => self.captured(body, &outer, setter, span),
			_ => None,
		});
		body.outer = Some(outer);
		let captured = captured?;
		if let ExpressionKind::Local(local) = captured.expression.kind {
			body.setters.insert(property, local);
		}
		Some(captured)
	}

	/// Writes a new value in the place of a mutable property.
	pub(crate) fn set_property(
		&mut self,
		body: &mut Body<'tree>,
		property: LocalId,
		value: Value,
		span: SourceSpan,
	) -> Option<Value> {
		let setter = self.setter(body, property, span)?;
		body.set_property = Some(property);
		let set = self.call_function(body, setter, vec![value], span);
		body.set_property = None;
		set
	}

	/// After a change of a part of mutable properties, gives their values to their places.
	pub(crate) fn set_changed(
		&mut self,
		body: &mut Body<'tree>,
		known: usize,
		span: SourceSpan,
	) -> Option<Vec<Statement>> {
		let mut changed = body.changed_properties.split_off(known);
		changed.sort_unstable();
		changed.dedup();
		let mut statements = Vec::new();
		for property in changed {
			let mut value = self.local_value(body, property, span)?;
			value.expression.wrap(ExpressionKind::Copy);
			let set = self.set_property(body, property, value, span)?;
			statements.push(Statement::Expression(set.expression));
		}
		Some(statements)
	}

	/// The value that an instance keeps when its element gives no place.
	pub(crate) fn own_value(
		&mut self,
		body: &mut Body<'tree>,
		value: Value,
	) -> Option<(LocalId, Statement)> {
		let own = body
			.declare("", value.span(), LocalKind::State, Some(value.value_type()))
			.ok()?;
		body.mark_read(own);
		let value = value.expression;
		Some((own, Statement::Declare { local: own, value }))
	}
}

/// Says why a mutable property refuses what an element gives.
fn explain_place(error: &mut Diagnostic, property: &str) {
	let is_fixed = [
		codes::CAPTURE_WRITE,
		codes::NOT_MUTABLE,
		codes::IMMUTABLE_FIELD,
		codes::COMPUTED_PROPERTY,
	];
	if error.code.is_some_and(|code| is_fixed.contains(&code)) {
		error.message = format!(
			"The component changes its property `{property}`, so it needs a place that can change: a `state` value, a `mutable` value of the component, or a field of one of them"
		);
	} else {
		let advice = format!(
			". The component writes its property `{property}` in this place, which needs the same type"
		);
		error.message.push_str(&advice);
	}
}
