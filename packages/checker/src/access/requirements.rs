//! A provider is a lexical binding. Only the type and the permission to
//! write it cross function boundaries, as trailing borrowed parameters.

use fa_parser::SourceSpan;

use super::{Access, AccessState, Code, Root};
use crate::check::{Checker, checked_body};
use crate::checked::{ExpressionKind, IndexInput, LocalId, Statement, Type};
use crate::codes;
use crate::facts::Side;
use crate::iteration::place_root;
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::statements;
use crate::syntax::{self, Parameter};
use crate::values::{Effects, Value, Wants};

impl Access {
	/// The function of a call reaches module values by itself. Its other
	/// effects name parameters that only the callee supplies.
	pub(crate) fn only_modules(&mut self, owned: &[usize]) {
		self.changes
			.retain(|e| matches!(e.root, Root::Module(_) | Root::Events));
		self.taken = owned.to_vec();
		self.dependencies.clear();
		self.result = None;
	}

	fn without_parameters(&mut self) {
		self.changes
			.retain(|e| !matches!(e.root, Root::Parameter(_)));
		self.loans.clear();
		self.dependencies.clear();
		self.result = None;
	}

	fn remove_requirements(&mut self) {
		self.changes
			.retain(|e| !matches!(e.root, Root::Requirement(_)));
		self.requirements.clear();
	}
	pub(crate) fn writes_requirement(&self, ty: Type) -> bool {
		self.changes
			.iter()
			.any(|change| change.root == Root::Requirement(ty))
	}

	pub(super) fn with_providers(&self, offset: usize) -> Self {
		let mut access = self.clone();
		for effect in &mut access.changes {
			if let Root::Requirement(ty) = effect.root {
				let position = self
					.requirements
					.iter()
					.position(|&required| required == ty)
					.expect("a declared requirement");
				effect.root = Root::Parameter(offset + position);
			}
		}
		access
	}
}

impl AccessState {
	pub(crate) fn requirement(&self, local: LocalId) -> Option<Type> {
		self.requirements
			.iter()
			.find(|(_, id)| *id == local)
			.map(|(ty, _)| *ty)
	}
}

impl<'tree> Checker<'tree> {
	pub(crate) fn same_requirement(&self, a: Type, b: Type) -> bool {
		if a == b {
			return true;
		}
		// A generic argument need not appear in a stored field. Its
		// specialization still distinguishes two requirements.
		let specialized = |ty| {
			let Type::Object(id) = ty else { return false };
			let owner = self.types.object_owner(id);
			owner.is_some_and(|owner| self.is_specialization(owner))
		};
		if specialized(a) || specialized(b) {
			return false;
		}
		self.types.accepts(a, b) && self.types.accepts(b, a)
	}

	/// Sort trailing arguments independently of their names, declaration
	/// order and arena ids. FNV-1a orders the shape bytes. The shape itself
	/// breaks ties, and matching always compares types.
	pub(crate) fn requirement_order(&self, ty: Type) -> (u64, String) {
		let shape = if let Type::Object(id) = ty {
			let mut fields: Vec<_> = self
				.types
				.fields(id)
				.iter()
				.map(|field| {
					let ty = self.types.storage_identity(field.value_type);
					format!("{}:{ty}", field.name)
				})
				.collect();
			fields.sort();
			let arguments = self
				.types
				.object_owner(id)
				.and_then(|owner| self.specialization_name(owner))
				.unwrap_or_default();
			format!("{arguments}{{{}}}", fields.join(","))
		} else {
			self.types.storage_identity(ty).to_string()
		};
		let order = shape.bytes().fold(0xcbf29ce484222325u64, |state, b| {
			(state ^ u64::from(b)).wrapping_mul(0x100000001b3)
		});
		(order, shape)
	}

	fn install_requirement(&self, body: &mut Body, ty: Type, local: LocalId) {
		if let Some(range) = self.fact_range(ty) {
			body.facts.declare(
				local,
				range,
				Side::within(range),
				matches!(ty, Type::Union(_)),
			);
		}
		body.access.requirements.push((ty, local));
		body.access
			.requirements
			.sort_by_cached_key(|&(ty, _)| self.requirement_order(ty));
		body.access.interface.requirements =
			body.access.requirements.iter().map(|(ty, _)| *ty).collect();
	}

	pub(crate) fn declare_requirements(
		&mut self,
		body: &mut Body<'tree>,
		items: &[usize],
	) -> Option<()> {
		for &index in items {
			let Parameter::Typed {
				name,
				type_expression,
				..
			} = syntax::parameter(self.tree, index)
			else {
				self.error(
					codes::MISSING_REQUIREMENT,
					"A requirement needs a name and a type",
					self.span(index),
				);
				return None;
			};
			let ty = self.written_in(body, type_expression, false)?;
			if body
				.access
				.requirements
				.iter()
				.any(|&(other, _)| self.same_requirement(ty, other))
			{
				self.error(
					codes::DECLARED_TWICE,
					"This type is already required. Give it a single name",
					self.span(index),
				);
				return None;
			}
			let local = self.declare(body, name, LocalKind::Mutable, Some(ty))?;
			self.install_requirement(body, ty, local);
		}
		Some(())
	}

	pub(crate) fn wrapper_requirements(
		&self,
		body: &mut Body,
		access: &Access,
		span: SourceSpan,
	) -> Option<()> {
		for &ty in &access.requirements {
			let local = body.temporary(span, ty)?;
			body.locals[local.0 as usize].kind = LocalKind::Mutable;
			self.install_requirement(body, ty, local);
		}
		Some(())
	}

	pub(crate) fn provide(
		&mut self,
		body: &mut Body<'tree>,
		written: usize,
		index: usize,
	) -> Option<(Statement, Effects)> {
		let ty = self.written_in(body, written, false)?;
		let value = self.value(body, index, Wants::Type(ty))?;
		if !value.effects.completes {
			return Some(value.into_statement());
		}
		// The provider extends the lifetime of a temporary array through
		// the entire block. Its selected item is never removed.
		let mut source = &value.expression;
		let mut temporary_item = false;
		loop {
			match &source.kind {
				ExpressionKind::Field { object, .. }
				| ExpressionKind::SharedField { object, .. } => source = object,
				ExpressionKind::Index { array, input, .. } => {
					if matches!(
						input,
						Some(IndexInput::Returned {
							temporary: true,
							..
						})
					) || place_root(array).is_none()
					{
						temporary_item = true;
						break;
					}
					source = array;
				}
				_ => break,
			}
		}
		if temporary_item {
			let local = body.temporary(value.span(), value.value_type())?;
			body.provide(ty, local);
			return Some((
				Statement::Borrow {
					local,
					value: value.expression,
				},
				value.effects,
			));
		}
		if place_root(&value.expression).is_some() {
			let (binding, effects) = self.borrow_place(body, None, None, value, false)?;
			let Statement::Borrow { local, .. } = binding else {
				unreachable!()
			};
			body.provide(ty, local);
			Some((binding, effects))
		} else {
			self.check_borrowed_input(body, &value);
			// A structural view borrows the complete object for the block,
			// including fields that the requirement cannot see.
			let storage = value.value_type();
			let local = body.temporary(value.span(), storage)?;
			body.provide(ty, local);
			Some(statements::initialize(
				self,
				body,
				local,
				value,
				Some(storage),
			))
		}
	}

	/// A nonescaping callback runs within the caller's provider scope. Bind
	/// the extra requirements here. Stored values always use the declared
	/// function type and receive their arguments at invocation.
	pub(crate) fn bind_callback_requirements(
		&mut self,
		body: &mut Body<'tree>,
		function: Value,
	) -> Option<Value> {
		let Type::Function(id) = function.value_type() else {
			return Some(function);
		};
		let mut signature = self.types.function(id).clone();
		if signature.requirements().is_empty() {
			return Some(function);
		}
		let span = function.span();
		let mut providers = Vec::new();
		let mut hidden = signature.contract.access.clone();
		hidden.without_parameters();
		self.supply_requirements(body, &hidden, &mut providers, span)?;
		// The callback can reach a provider by another name, like the callee of a call here.
		let mut call = body.clone();
		self.capture_effects(&mut call, &function, (&providers, true), span)?;
		self.apply_access(&mut call, &hidden, &providers, span)?;
		let code = Code::of(body, &self.types, &function.expression);
		self.exclusive_call(body, &hidden, &providers, code, span);
		let writes = self.provided_writes(body, &function, &hidden, &providers, span)?;

		signature.contract.access.remove_requirements();
		let mut wrapper = Body::new(ReturnRule::Written(signature.result));
		wrapper.errors = signature.errors;
		wrapper.access.interface = (*signature.contract.access).clone();
		let count = signature.parameters.len();
		let mut args = Vec::new();
		for &ty in &signature.parameters {
			let id = wrapper
				.declare("", span, LocalKind::Parameter, Some(ty))
				.ok()?;
			args.push(Value::new(ExpressionKind::Local(id), ty, span));
		}
		let callee = wrapper.temporary(span, function.value_type())?;
		let target = Value::new(ExpressionKind::Local(callee), function.value_type(), span);
		let mut captures = vec![function.expression];
		for (value, &ty) in providers.into_iter().zip(&hidden.requirements) {
			let local = wrapper.temporary(span, ty)?;
			args.push(Value::new(ExpressionKind::Local(local), ty, span));
			captures.push(value.expression);
		}
		self.wrapper_result(&mut wrapper, span)?;
		let call = target.invoke_callback(
			args,
			count + hidden.requirements.len(),
			signature.result,
			span,
		);
		let call = self.returned_call(&mut wrapper, &signature.contract.access, call)?;
		let mut checked = checked_body(wrapper, call.into_block().block)?;
		checked.locals[count].is_capture = true;
		for (local, &ty) in checked.locals[count + 1..]
			.iter_mut()
			.zip(&hidden.requirements)
		{
			local.is_capture = true;
			local.writes_through = hidden.writes_requirement(ty);
		}
		let function_id =
			self.generated_function("provided", span, count, signature.result, checked);
		body.access.captures.register(function_id, writes);
		let ty = self.add_signature(signature);
		Some(
			Value::new(ExpressionKind::Closure(function_id, captures), ty, span)
				.with(None, function.effects),
		)
	}

	pub(super) fn requirement_local(
		&mut self,
		body: &mut Body<'tree>,
		ty: Type,
		span: SourceSpan,
	) -> Option<LocalId> {
		let existing = body
			.providers()
			.chain(body.access.requirements.iter().copied())
			.find(|&(provided, _)| self.same_requirement(provided, ty));
		let is_component = body.return_rule == ReturnRule::Component;
		let local = if let Some((_, local)) = existing {
			local
		} else if (body.access.infer || body.access.infer_requirements) && !is_component {
			let local = body.temporary(span, ty)?;
			body.locals[local.0 as usize].kind = LocalKind::Mutable;
			self.install_requirement(body, ty, local);
			local
		} else {
			let name = self.type_name(ty);
			let advice = match is_component {
				true => "Nothing provides it to a component: receive it as a property",
				false => "Supply it with `provide` in this block or declare it with `requires`",
			};
			let message = format!("This call requires `{name}`. {advice}");
			self.error(codes::MISSING_REQUIREMENT, message, span);
			return None;
		};
		Some(local)
	}

	pub(crate) fn supply_requirements(
		&mut self,
		body: &mut Body<'tree>,
		access: &Access,
		values: &mut Vec<Value>,
		span: SourceSpan,
	) -> Option<()> {
		for &ty in &access.requirements {
			let local = self.requirement_local(body, ty, span)?;
			if access.writes_requirement(ty) && !body.local(local)?.kind.is_mutable() {
				self.error(
					codes::IMMUTABLE_PROVIDER,
					format!(
						"This call modifies the provided `{}`. Provide a mutable place",
						self.type_name(ty)
					),
					span,
				);
				return None;
			}
			values.push(self.local_value(body, local, span)?);
		}
		Some(())
	}
}
