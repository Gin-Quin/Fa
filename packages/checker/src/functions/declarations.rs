//! An annotated declaration gets its public names and contract from the written
//! type. An alias without an annotation preserves the original defaults too.

use fa_parser::{Name, SourceSpan};

use super::composition::KnownStep;
use super::{DefaultArgument, ResultState, Signature};
use crate::check::{Checker, checked_body};
use crate::checked::{ExpressionKind, Function, FunctionId, FunctionTypeId, LocalId, Type};
use crate::codes;
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::syntax::{self, View};
use crate::values::{Value, Wants};

pub(super) struct Forward {
	pub ty: Type,
	pub value: Option<Value>,
	pub steps: Vec<KnownStep>,
	pub bound: Vec<Name>,
}

impl<'tree> Checker<'tree> {
	pub(super) fn expression_signature(
		&mut self,
		annotation: Option<usize>,
		expression: usize,
		first: Option<FunctionId>,
	) -> Option<(Signature<'tree>, ResultState)> {
		if let Some(symbol) = syntax::outside_name(self.tree, expression, syntax::EXTERN) {
			return self.foreign_signature(annotation, symbol, expression);
		}
		if let Some(name) = syntax::outside_name(self.tree, expression, syntax::PLATFORM) {
			return self.platform_signature(annotation, name, expression);
		}
		let span = self.span(expression);
		let mut scope = Body::new(ReturnRule::FieldDefault);
		let mut inherited = None;
		let mut steps = Vec::new();
		let mut ready = None;
		let mut bound = Vec::new();
		let written = match annotation {
			Some(index) => Some(self.written_type(index, false)?),
			None => None,
		};
		let ty = if let Some(ty) = written
			&& syntax::lambda(self.tree, expression)
		{
			ty
		} else {
			let (value, chain) = match syntax::view(self.tree, expression) {
				View::Call { .. } => {
					let value = self.factory_value(&mut scope, expression)?;
					let Type::Function(id) = value.value_type() else {
						return None;
					};
					inherited = Some(vec![None; self.types.function(id).parameters.len()]);
					(value, Vec::new())
				}
				View::Partial { .. } => {
					let partial = self.partial(
						&mut scope,
						expression,
						true,
						first,
						written.map_or(Wants::Value, Wants::Type),
					)?;
					inherited = Some(partial.defaults);
					bound = partial.bound;
					(partial.value, Vec::new())
				}
				View::Compose(operands) => self.composition(
					&mut scope,
					operands,
					span,
					first,
					written.map_or(Wants::Value, Wants::Type),
				)?,
				View::Index { target, index } => {
					let owner = self.value(&mut scope, target, Wants::Value)?;
					self.composition_slice(owner, index, span)?
				}
				View::Name(_) | View::Access(_) => {
					let value = self.value(&mut scope, expression, Wants::Value)?;
					let chain = self.known_steps(&value);
					(value, chain)
				}
				_ => {
					self.error(
						codes::DYNAMIC_FUNCTION,
						"Use `let` to store the function chosen by this expression",
						span,
					);
					return None;
				}
			};
			if chain.is_empty()
				&& inherited.is_none()
				&& matches!(value.value_type(), Type::Function(_))
			{
				self.error(
					codes::DYNAMIC_FUNCTION,
					"This function is known only at runtime. Store it with `let`",
					span,
				);
				return None;
			}
			if let Some(first) = chain.first()
				&& let Some(entry) = self.functions.get(first.function.0 as usize)
				&& let Some(signature) = &entry.signature
			{
				let mut defaults = signature.defaults.clone();
				if let Some(forward) = &signature.forward {
					bound = forward.bound.clone();
				}
				if chain.len() > 1 && written.is_none() {
					self.composition_entry(&chain, &mut defaults, span)?;
				}
				inherited = Some(defaults);
			}
			let value = if let Some(ty) = written {
				inherited = None;
				self.typed(&mut scope, value, Wants::Type(ty), false)?
			} else {
				steps = chain;
				value
			};
			let ty = value.value_type();
			ready = Some(value);
			ty
		};
		let Type::Function(id) = ty else {
			self.error(
				codes::TYPE_MISMATCH,
				"A function declaration requires a function type",
				span,
			);
			return None;
		};
		let (mut signature, result) = self.interface_signature(id, inherited, expression)?;
		signature.forward = Some(Box::new(Forward {
			ty,
			value: ready,
			bound,
			steps,
		}));
		Some((signature, result))
	}

	/// The signature that a function type writes.
	pub(super) fn interface_signature(
		&self,
		id: FunctionTypeId,
		defaults: Option<Vec<Option<DefaultArgument>>>,
		body: usize,
	) -> Option<(Signature<'tree>, ResultState)> {
		let interface = self.types.function(id);
		let mut start = Body::new(ReturnRule::Written(interface.result));
		start.is_async = interface.is_async;
		start.declared_errors = Some(interface.errors);
		start.access.interface = (*interface.contract.access).clone();
		start.access.parameters = interface.parameters.len();
		for (position, &parameter) in interface.parameters.iter().enumerate() {
			let name = interface.names.get(position).copied().unwrap_or_default();
			let text = if name.is_empty() { "" } else { self.text(name) };
			start
				.declare(text, name.span(), LocalKind::Parameter, Some(parameter))
				.ok()?;
		}
		let signature = Signature {
			start,
			defaults: defaults.unwrap_or_else(|| vec![None; interface.parameters.len()]),
			contract: interface.contract.clone(),
			condition: None,
			errors: None,
			variadic: interface.variadic,
			parameter_nodes: &[],
			body,
			forward: None,
			outside: None,
		};
		Some((signature, ResultState::Known(interface.result)))
	}

	pub(super) fn forwarder(
		&mut self,
		function: usize,
		ty: Type,
		ready: Option<Value>,
		expression: usize,
		span: SourceSpan,
	) -> Option<Function> {
		let target = if let Some(value) = ready {
			value
		} else {
			// A typed lambda is checked after publishing its interface,
			// so its body may call the declaration recursively.
			let mut scope = Body::new(ReturnRule::FieldDefault);
			self.value(&mut scope, expression, Wants::Type(ty))?
		};
		let Type::Function(id) = ty else { return None };
		let interface = self.types.function(id).clone();
		let parameter_count = interface.parameters.len();
		let mut body = self.functions[function].signature.as_ref()?.start.clone();
		let mut arguments = interface
			.parameters
			.iter()
			.enumerate()
			.map(|(i, &ty)| Value::new(ExpressionKind::Local(LocalId(i as u32)), ty, span))
			.collect();
		self.wrapper_requirements(&mut body, &interface.contract.access, span)?;
		self.supply_requirements(&mut body, &interface.contract.access, &mut arguments, span)?;
		let call = target.invoke_callback(
			arguments,
			parameter_count + interface.requirements().len(),
			interface.result,
			span,
		);
		let call = self.awaited(call);
		body.errors = interface.errors;
		self.wrapper_result(&mut body, span)?;
		let call = self.returned_call(&mut body, &interface.contract.access, call)?;
		Some(Function {
			name: self.function_label(function),
			identity: self.functions[function].identity,
			is_reused: false,
			span,
			parameter_count,
			result: interface.result,
			body: checked_body(body, call.into_block().block)?,
			outside: None,
			asked_at: None,
		})
	}
}
