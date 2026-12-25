//! Direct calls bind the written arguments in source order. The caller then
//! evaluates omitted defaults in parameter order. After a binding pattern,
//! a default that names no place runs at entry because it can read its names.

use std::rc::Rc;

use fa_parser::SourceSpan;

use super::LocalFunction;
use crate::access::{Access, AccessState, NamedPlace};
use crate::check::{Checker, checked_body};
use crate::checked::{
	Block, Body as CheckedBody, Callee, Category, Expression, ExpressionKind, Field, Function,
	FunctionId, LocalId, ObjectPart, Statement, StoredCode, Type,
};
use crate::codes;
use crate::contracts::Contract;
use crate::facts::Side;
use crate::intervals::Interval;
use crate::iteration::place;
use crate::scopes::{Body, LocalKind, OffsetRule, ReturnRule};
use crate::statements;
use crate::syntax;
use crate::values::{CallFact, Effects, Value, Wants};

/// The code that receives the arguments of a call.
#[derive(Clone, Copy)]
pub(super) enum CallTarget<'a> {
	/// Each alternative of a common method, or none for a built-in operation.
	Functions(&'a [FunctionId]),
	Local(&'a Value, &'a LocalFunction),
}

pub(super) struct Supplied {
	pub gathered: Option<Value>,
	pub locals: Vec<Option<LocalId>>,
	pub statements: Vec<Statement>,
	pub effects: Effects,
}

#[derive(Clone)]
pub(crate) enum DefaultArgument {
	/// The caller lends this place, like the same argument written in the call.
	Place(NamedPlace),
	/// The result in terms of earlier parameters, for the preconditions of the call.
	Helper {
		function: FunctionId,
		result: Option<Side>,
		summary: Rc<Contract>,
	},
	/// A default that can refer to fields bound by a previous pattern.
	Entry(EntryDefault),
}

#[derive(Clone, Copy)]
pub(crate) struct EntryDefault {
	implementation: Option<FunctionId>,
	expression: usize,
	/// `{ value: T }?` distinguishes a supplied `none` from an omitted argument.
	provided: Type,
	pub(super) incoming: Type,
}

impl DefaultArgument {
	pub(super) fn implementation(default: &Option<Self>) -> Option<FunctionId> {
		match default {
			Some(Self::Entry(default)) => default.implementation,
			_ => None,
		}
	}

	/// A function that stores a parameter also stores the callback that its default lends.
	pub(super) fn store_callbacks(defaults: &[Option<Self>], body: &mut Body) {
		for (position, default) in defaults.iter().enumerate().rev() {
			if let Some(Self::Place(named)) = default
				&& let Some(source) = named.parameter()
				&& body.locals[source].direct_function
				&& !body.locals[position].direct_function
			{
				body.store_function(LocalId(source as u32));
			}
		}
	}

	pub(super) fn redirect(defaults: &mut [Option<Self>], target: FunctionId) {
		for default in defaults.iter_mut().flatten() {
			if let Self::Entry(default) = default {
				default.implementation = Some(target);
			}
		}
	}
}

impl EntryDefault {
	pub(super) fn supply(self, value: Expression) -> Expression {
		let span = value.span;
		let kind = ExpressionKind::Object(vec![ObjectPart::Value(0, value)]);
		Value::new(kind, self.provided, span).expression
	}
}

impl<'tree> Checker<'tree> {
	/// Check once in the declaration's scope. A default is an ordinary function
	/// of the preceding parameters, so neither engine has to bind arguments.
	pub(super) fn default_argument(
		&mut self,
		owner: usize,
		start: &mut Body<'tree>,
		(earlier, pending): (&'tree [usize], &'tree [usize]),
		index: usize,
		result: Type,
	) -> Option<DefaultArgument> {
		let parameter_count = start.locals.len();
		let mut body = start.clone();
		body.return_rule = ReturnRule::FieldDefault;
		body.pending_parameters = pending;
		body.errors = Type::Never;
		if self.functions[owner].is_predicate {
			self.validate_condition(&body, index)?;
			body.offsets = OffsetRule::MustFit;
		} else {
			body.access.infer = true;
			body.access.parameters = parameter_count;
			for parameter in &mut body.locals {
				parameter.kind = LocalKind::Mutable;
			}
		}
		// A default has the same owner contract as an explicit argument.
		// Earlier reference parameters are also passed by selection.
		self.dependent_parameters(&mut body, earlier)?;
		let wants = if let syntax::Parameter::Typed {
			type_expression, ..
		} = syntax::parameter(self.tree, pending[0])
			&& self.dependent_type(type_expression).is_some()
		{
			self.return_type(&mut body, type_expression)?;
			Wants::Result(result)
		} else {
			Wants::Type(result)
		};
		let value = self.once(Some(owner), |checker| {
			checker.value(&mut body, index, wants)
		})?;
		let returned = body.access.returned.is_some();
		let place = if value.effects.completes && !returned {
			self.default_place(&mut body, &value)
		} else {
			None
		};
		for (parameter, read) in start.locals.iter_mut().zip(&mut body.locals) {
			parameter.is_read |= read.is_read;
			// The call lends a named callback. The body tells whether it is stored.
			parameter.direct_function &= read.direct_function || place.is_some();
			read.is_read = true;
		}
		self.report_unused(&body);
		start.errors = self.types.union([start.errors, body.errors]);
		start.access.default_changes(&body.access, self.span(index));
		if let Some(place) = place {
			return Some(DefaultArgument::Place(place));
		}
		let result = if value.effects.completes {
			result
		} else {
			Type::Never
		};
		let side = Interval::of_type(result).map(|_| value.saved(self, &mut body.facts, result));
		let (summary, side) = Contract::default_argument(start, &body, side, self.span(index));
		let function = self.generated_function(
			"default",
			self.span(index),
			parameter_count,
			result,
			checked_body(body, value.into_block().block)?,
		);
		Some(DefaultArgument::Helper {
			function,
			result: side,
			summary: Rc::new(summary),
		})
	}

	/// The place that a default names, when the caller can lend it like a written argument: an
	/// earlier parameter, a module value or a field of one. The function runs any other default
	/// of a local function or after a pattern, whose names only its body knows.
	pub(super) fn named_default(
		&mut self,
		start: &mut Body<'tree>,
		defaults: &[Option<DefaultArgument>],
		pending: &'tree [usize],
		index: usize,
		ty: Type,
	) -> Option<DefaultArgument> {
		if !matches!(
			syntax::view(self.tree, index),
			syntax::View::Name(_) | syntax::View::Access(_)
		) {
			return None;
		}
		let position = defaults.len();
		let mut body = start.clone();
		body.return_rule = ReturnRule::FieldDefault;
		body.access.parameters = position;
		body.hidden_parameters = position..position + pending.len();
		body.pending_parameters = pending;
		let value = self.rehearse(|checker| checker.value(&mut body, index, Wants::Type(ty)))?;
		let named = self.default_place(&mut body, &value)?;
		if let Some(source) = named.parameter() {
			if let Some(DefaultArgument::Entry(_)) = defaults[source] {
				return None;
			}
			start.mark_read(LocalId(source as u32));
		}
		Some(DefaultArgument::Place(named))
	}

	/// Lend the place that a default names, in the slot of the omitted argument.
	pub(super) fn lend_default(
		&mut self,
		body: &mut Body<'tree>,
		target: CallTarget,
		(position, expected, named): (usize, Type, &NamedPlace),
		locals: &mut [Option<LocalId>],
		statements: &mut Vec<Statement>,
		span: SourceSpan,
	) -> Option<LocalId> {
		let value = self.supplied_place(body, named, locals, span)?;
		let borrowed = self.types.is_callback(expected) && self.borrows_callback(target, position);
		let value = if borrowed {
			self.lent_callback(body, value, Wants::Type(expected))?
		} else {
			self.typed(body, value, Wants::Type(expected), false)?
		};
		let local = if self.lends_argument(target, position, &value) {
			self.borrow_argument(body, value, statements)?
		} else {
			self.call_input(body, expected, value, statements, borrowed)?
		};
		locals[position] = Some(local);
		Some(local)
	}

	/// The parameter position and value expression of each supplied argument.
	pub(crate) fn positions(
		&mut self,
		name: &str,
		span: SourceSpan,
		arguments: &[usize],
		parameters: &[(&str, Type)],
		has_default: impl Fn(usize) -> bool,
	) -> Option<Vec<(usize, usize)>> {
		self.argument_positions(
			name,
			span,
			arguments,
			parameters.iter().map(|&(name, _)| name),
			has_default,
		)
	}

	/// Built-ins with one or two arguments use the ordinary rules for named
	/// calls. The returned expressions stay in source order. The position
	/// describes which parameter receives each value.
	pub(crate) fn builtin_arguments<'name>(
		&mut self,
		name: &str,
		span: SourceSpan,
		arguments: &[usize],
		parameters: impl ExactSizeIterator<Item = &'name str> + Clone,
	) -> Option<Vec<(usize, usize)>> {
		self.argument_positions(name, span, arguments, parameters, |_| false)
	}

	pub(crate) fn single_argument(
		&mut self,
		name: &str,
		span: SourceSpan,
		arguments: &[usize],
		parameter: &str,
	) -> Option<usize> {
		let positions = self.builtin_arguments(name, span, arguments, [parameter].into_iter())?;
		Some(positions[0].1)
	}

	fn argument_positions<'name>(
		&mut self,
		name: &str,
		span: SourceSpan,
		arguments: &[usize],
		parameters: impl ExactSizeIterator<Item = &'name str> + Clone,
		has_default: impl Fn(usize) -> bool,
	) -> Option<Vec<(usize, usize)>> {
		let mut provided = vec![false; parameters.len()];
		let mut named = false;
		let mut positions = Vec::with_capacity(arguments.len());
		for (index, &argument) in arguments.iter().enumerate() {
			let (position, value) =
				if let Some((key, value)) = syntax::supplied_argument(self.tree, argument) {
					named = true;
					let text = self.text(key);
					let Some(position) = parameters.clone().position(|parameter| parameter == text)
					else {
						self.error(
							codes::UNKNOWN_ARGUMENT,
							format!("`{name}` has no parameter named `{text}`"),
							key.span(),
						);
						return None;
					};
					if provided[position] {
						self.error(
							codes::ARGUMENT_GIVEN_TWICE,
							format!("The argument for `{text}` is already given"),
							key.span(),
						);
						return None;
					}
					(position, value)
				} else {
					if named {
						self.error(
							codes::POSITIONAL_AFTER_NAMED,
							"Give positional arguments before named arguments",
							self.span(argument),
						);
						return None;
					}
					if index >= parameters.len() {
						self.argument_count(name, span, arguments, parameters.clone())?;
					}
					(index, argument)
				};
			provided[position] = true;
			positions.push((position, value));
		}
		for (position, parameter) in parameters.enumerate() {
			if !provided[position] && !has_default(position) {
				self.error(
					codes::MISSING_ARGUMENT,
					format!("`{name}` needs an argument for `{parameter}`: add it to the call"),
					span,
				);
				return None;
			}
		}
		Some(positions)
	}

	/// Apply a typed built-in operation with the receiver evaluated first.
	/// Out-of-order named arguments run once, in source order, before the
	/// operation reads the values in parameter order.
	pub(crate) fn builtin_operation(
		&mut self,
		body: &mut Body<'tree>,
		receiver: Value,
		arguments: &[usize],
		(name, parameters): (&str, &[(&str, Type)]),
		span: SourceSpan,
		apply: impl FnOnce(&mut Self, &mut Body<'tree>, Value, Vec<Value>) -> Option<Value>,
	) -> Option<Value> {
		let positions = self.positions(name, span, arguments, parameters, |_| false)?;
		if positions
			.iter()
			.enumerate()
			.all(|(i, &(position, _))| position == i)
		{
			let indices = positions
				.into_iter()
				.map(|(_, index)| index)
				.collect::<Vec<_>>();
			let (values, effects) = self.arguments(body, &indices, parameters, None);
			let effects = receiver.effects.then(effects);
			if !effects.completes {
				let operands = std::iter::once(receiver)
					.chain(values?)
					.map(|v| v.expression);
				return Some(Value::stopped_operands(operands, effects, span));
			}
			return apply(self, body, receiver, values?);
		}
		let mut slots = vec![("self", receiver.value_type())];
		slots.extend_from_slice(parameters);
		let Supplied {
			gathered: _,
			locals,
			statements,
			effects,
		} = self.bind_supplied(
			body,
			CallTarget::Functions(&[]),
			&slots,
			positions,
			Some(receiver),
			None,
		)?;
		if !effects.completes {
			return Some(Value::stopped(statements, effects, span));
		}
		let receiver = self.local_value(body, locals[0]?, span)?;
		let values = locals[1..]
			.iter()
			.map(|&local| self.local_value(body, local?, span))
			.collect::<Option<_>>()?;
		let mut result = apply(self, body, receiver, values)?.into_block();
		result.effects = effects.then(result.effects);
		result.block.statements.splice(..0, statements);
		Some(result.into_value(span))
	}

	pub(super) fn bound_call(
		&mut self,
		body: &mut Body<'tree>,
		function: FunctionId,
		span: SourceSpan,
		arguments: &[usize],
		parameters: &[(&str, Type)],
		receiver: Option<Value>,
	) -> Option<Value> {
		let entry = &self.functions[function.0 as usize];
		let name = entry.name;
		if let Some(forward) = entry
			.signature
			.as_ref()
			.and_then(|signature| signature.forward.as_ref())
		{
			for &argument in arguments {
				if let Some((key, _)) = syntax::supplied_argument(self.tree, argument)
					&& forward
						.bound
						.iter()
						.any(|&bound| self.text(bound) == self.text(key))
				{
					self.error(
						codes::BOUND_ARGUMENT,
						"This parameter is already bound",
						key.span(),
					);
					return None;
				}
			}
		}
		let target = CallTarget::Functions(&[function]);
		let supplied =
			self.bind_written(body, target, (name, span), arguments, parameters, receiver)?;
		self.complete_call(body, function, span, parameters, supplied)
	}

	/// Give each written argument its parameter, then evaluate them all.
	pub(super) fn bind_written(
		&mut self,
		body: &mut Body<'tree>,
		target: CallTarget,
		(name, span): (&str, SourceSpan),
		arguments: &[usize],
		parameters: &[(&str, Type)],
		receiver: Option<Value>,
	) -> Option<Supplied> {
		let first = usize::from(receiver.is_some());
		let variadic = self.is_variadic(target);
		let fixed = parameters.len() - usize::from(variadic);
		let (prefix, tail) = if variadic {
			self.variadic_arguments(arguments, fixed - first, parameters[fixed].0)?
		} else {
			(arguments, &[][..])
		};
		let optional: Vec<_> = (first..fixed)
			.map(|position| self.has_default(target, position))
			.collect();
		let positions = self.positions(name, span, prefix, &parameters[first..fixed], |i| {
			optional[i]
		})?;
		self.bind_supplied(
			body,
			target,
			parameters,
			positions,
			receiver,
			variadic.then_some((tail, span)),
		)
	}

	fn is_variadic(&self, target: CallTarget) -> bool {
		match target {
			CallTarget::Functions(functions) => (functions.iter())
				.filter_map(|id| self.functions[id.0 as usize].signature.as_ref())
				.any(|signature| signature.variadic),
			CallTarget::Local(_, function) => self.types.function(function.interface()).variadic,
		}
	}

	fn has_default(&self, target: CallTarget, position: usize) -> bool {
		let written = |defaults: &[Option<DefaultArgument>]| {
			defaults.get(position).is_some_and(Option::is_some)
		};
		match target {
			CallTarget::Functions(functions) => (functions.iter())
				.filter_map(|id| self.functions[id.0 as usize].signature.as_ref())
				.all(|signature| written(&signature.defaults)),
			CallTarget::Local(_, function) => written(&function.defaults),
		}
	}

	/// Whether the declared access of any receiver passes the test.
	pub(super) fn declares(&self, target: CallTarget, test: impl Fn(&Access) -> bool) -> bool {
		match target {
			CallTarget::Functions(functions) => (functions.iter())
				.filter_map(|id| self.functions[id.0 as usize].signature.as_ref())
				.any(|signature| test(&signature.contract.access)),
			CallTarget::Local(_, function) => {
				test(&self.types.function(function.interface()).contract.access)
			}
		}
	}

	/// Whether every receiver only calls or lends this callback.
	pub(super) fn borrows_callback(&mut self, target: CallTarget, position: usize) -> bool {
		match target {
			CallTarget::Functions(functions) => {
				(functions.iter()).all(|&id| self.borrows_argument(id, position))
			}
			CallTarget::Local(_, function) => function.borrows(position),
		}
	}

	/// The position and the type of each argument that a local holds.
	pub(super) fn bound_types(
		&self,
		body: &Body,
		locals: &[Option<LocalId>],
	) -> Vec<(usize, Type)> {
		(locals.iter().enumerate())
			.filter_map(|(i, local)| Some((i, body.local((*local)?)?.value_type?)))
			.collect()
	}

	/// A borrowed callback can change individual variadic arguments. Know this before
	/// deciding whether to build a value array.
	fn changes_items(
		&mut self,
		body: &mut Body<'tree>,
		target: CallTarget,
		locals: &[Option<LocalId>],
		span: SourceSpan,
	) -> Option<bool> {
		let last = locals.len() - 1;
		let types = self.bound_types(body, locals);
		match target {
			CallTarget::Functions(functions) => {
				let mut changes = false;
				for &function in functions {
					let instance =
						self.with_callback_types(function, types.iter().copied(), span)?;
					changes |=
						self.declares(CallTarget::Functions(&[instance]), |a| a.mutates(last));
				}
				Some(changes)
			}
			CallTarget::Local(value, function) => {
				let (_, _, interface) = self.with_callbacks(body, (value, function), &types)?;
				Some(interface.contract.access.mutates(last))
			}
		}
	}

	/// Whether a call holds the place of this argument until it runs.
	pub(crate) fn lends_place(&self, value: &Value) -> bool {
		if self.types.has_places(value.value_type())
			&& crate::iteration::place_root(&value.expression).is_some()
		{
			return true;
		}
		// A lookup selects an item where it is, without a copy.
		value.expression.guarded_receiver().is_some() && !self.loaded(value.value_type())
	}

	fn lends_argument(&self, target: CallTarget, position: usize, value: &Value) -> bool {
		self.lends_place(value) || self.declares(target, |access| access.borrows(position, value))
	}

	/// Evaluate the receiver first, then the supplied arguments in source order.
	pub(super) fn bind_supplied(
		&mut self,
		body: &mut Body<'tree>,
		target: CallTarget,
		parameters: &[(&str, Type)],
		positions: Vec<(usize, usize)>,
		receiver: Option<Value>,
		tail: Option<(&[usize], SourceSpan)>,
	) -> Option<Supplied> {
		let first = usize::from(receiver.is_some());
		let mut locals = vec![None; parameters.len()];
		let mut statements = Vec::with_capacity(parameters.len());
		let mut effects = Effects::NONE;
		let mut valid = true;
		let mut held = Vec::new();
		if let Some(value) = receiver {
			if !self.loaded(value.value_type()) {
				held.push(value.expression.clone());
			}
			effects = value.effects;
			locals[0] = Some(if self.lends_argument(target, 0, &value) {
				self.borrow_argument(body, value, &mut statements)?
			} else {
				self.bind_argument(body, parameters[0].1, value, &mut statements)?
			});
		}
		for (position, index) in positions {
			let position = first + position;
			let expected = parameters[position].1;
			let Some(value) = self.after_arguments(body, &held, |checker, body| {
				checker.supplied_value(body, index, Wants::Type(expected), target, position)
			}) else {
				valid = false;
				continue;
			};
			effects = effects.then(value.effects);
			if !effects.completes {
				statements.push(Statement::Expression(value.expression));
				break;
			}
			if !self.loaded(value.value_type()) {
				held.push(value.expression.clone());
			}
			self.check_borrowed_input(body, &value);
			if self.lends_argument(target, position, &value) {
				locals[position] = Some(self.borrow_argument(body, value, &mut statements)?);
				continue;
			}
			let borrowed = self.borrows_callback(target, position);
			locals[position] =
				Some(self.call_input(body, expected, value, &mut statements, borrowed)?);
		}
		let mut gathered = None;
		if let Some((tail, span)) = tail
			&& effects.completes
		{
			let fixed = parameters.len() - 1;
			let expected = parameters[fixed].1;
			let mutable = self.changes_items(body, target, &locals, span)?;
			let array = self.after_arguments(body, &held, |checker, body| {
				checker.variadic_value(body, tail, span, expected, mutable, Some(&mut statements))
			})?;
			effects = effects.then(array.effects);
			if !effects.completes {
				statements.push(Statement::Expression(array.expression));
			} else if matches!(array.expression.kind, ExpressionKind::Gather(_)) {
				gathered = Some(array);
			} else {
				locals[fixed] = Some(self.bind_argument(body, expected, array, &mut statements)?);
			}
		}
		valid.then_some(Supplied {
			gathered,
			locals,
			statements,
			effects,
		})
	}

	/// Each alternative of a common method shares the supplied arguments but
	/// evaluates its own defaults and applies its own contract.
	pub(super) fn complete_call(
		&mut self,
		body: &mut Body<'tree>,
		function: FunctionId,
		span: SourceSpan,
		parameters: &[(&str, Type)],
		supplied: Supplied,
	) -> Option<Value> {
		let Supplied {
			mut gathered,
			mut locals,
			mut statements,
			mut effects,
		} = supplied;
		if !effects.completes {
			return Some(Value::stopped(statements, effects, span));
		}
		let signature = self.functions[function.0 as usize].signature.as_ref()?;
		for (position, local) in locals.iter().enumerate() {
			if local.is_none()
				&& signature.contract.access.returns_from(position)
				&& self.types.ownership(parameters[position].1) == Category::Unique
			{
				self.error(
					codes::EXPECTED_PLACE,
					format!(
						"Pass `{}` explicitly. It owns a resource borrowed by the result",
						parameters[position].0
					),
					span,
				);
				return None;
			}
		}
		let defaults = signature.defaults.clone();
		// Every default sees just the preceding parameters, all already bound.
		let mut values: Vec<Value> = Vec::with_capacity(parameters.len());
		let mut sides = Vec::new();
		let mut target = function;
		for (position, &(_, expected)) in parameters.iter().enumerate() {
			if position + 1 == parameters.len()
				&& let Some(value) = gathered.take()
			{
				sides.push(value.saved(self, &mut body.facts, expected));
				values.push(value);
				continue;
			}
			let omitted = locals[position].is_none();
			let default = defaults.get(position).filter(|_| omitted);
			let local = match default.cloned().flatten() {
				None => locals[position]?,
				Some(DefaultArgument::Place(named)) => self.lend_default(
					body,
					CallTarget::Functions(&[function]),
					(position, expected, &named),
					&mut locals,
					&mut statements,
					span,
				)?,
				Some(DefaultArgument::Entry(default)) => {
					target = default.implementation?;
					// This slot gives clause checking only the declared
					// type. Emit the omission as a real none below.
					values.push(Value::new(ExpressionKind::None, expected, span));
					continue;
				}
				Some(DefaultArgument::Helper {
					function: helper,
					result,
					summary,
				}) => {
					let supplied = values.len();
					self.supply_requirements(body, &summary.access, &mut values, span)?;
					let kind = ExpressionKind::Call {
						callee: Callee::Function(helper),
						arguments: values
							.iter()
							.map(|value| value.expression.clone())
							.collect(),
					};
					let helper = self.functions.get(helper.0 as usize)?.checked.as_ref()?;
					let (stop, errors) = (helper.result == Type::Never, helper.body.errors);
					let mut inputs = sides.clone();
					summary.append_fields(self, body, &values, &mut inputs)?;
					self.apply_access(body, &summary.access, &values, span)?;
					if errors != Type::Never {
						self.fails(body, errors, Some("default argument"), span)?;
					}
					if stop {
						body.facts.never_reached();
						let stop = Value::new(kind, Type::Never, span);
						statements.push(Statement::Expression(stop.expression));
						return Some(Value::stopped(
							statements,
							effects.then(Effects::effect(false, false)),
							span,
						));
					}
					let fact = CallFact::Result(result.map(|side| side.substitute(&inputs)));
					summary.success(self, body, &values, inputs, Type::Void);
					values.truncate(supplied);
					for (earlier, &(_, ty)) in values.iter_mut().zip(parameters) {
						if let ExpressionKind::Local(local) = earlier.expression.kind {
							*earlier = self.whole_argument(body, local, ty, earlier.span())?;
						}
					}
					sides.clear();
					for (earlier, &(_, ty)) in values.iter().zip(parameters) {
						if Interval::tracked(ty).is_some() {
							sides.push(earlier.saved(self, &mut body.facts, ty));
						}
					}
					let value = Value::new(kind, expected, span).called(fact, Effects::NONE);
					effects = effects.then(value.effects);
					if summary.access.returned().is_some() {
						let value = self.returned_call(body, &summary.access, value)?;
						self.borrow_argument(body, value, &mut statements)?
					} else {
						self.bind_argument(body, expected, value, &mut statements)?
					}
				}
			};
			locals[position] = Some(local);
			// Preserve the caller's spelling when a clause refers to this
			// argument after the temporaries have been reordered.
			let value = self.whole_argument(body, local, expected, body.local(local)?.name_span)?;
			if Interval::tracked(expected).is_some() {
				sides.push(value.saved(self, &mut body.facts, expected));
			}
			values.push(value);
		}
		let pattern = target != function;
		let function = self.with_callback_effects(function, &values, span)?;
		target = if pattern {
			self.functions[function.0 as usize]
				.signature
				.as_ref()?
				.defaults
				.iter()
				.find_map(DefaultArgument::implementation)?
		} else {
			function
		};
		let (result, fact) = self.function_call(function, span, body, Some(&mut values))?;
		if result == Type::Never {
			body.facts.never_reached();
		}
		let arguments = values
			.into_iter()
			.enumerate()
			.map(|(position, value)| {
				if target != function
					&& let Some(Some(DefaultArgument::Entry(default))) = defaults.get(position)
				{
					if locals[position].is_none() {
						return Value::new(ExpressionKind::None, Type::None, span).expression;
					}
					return default.supply(value.expression);
				}
				value.expression
			})
			.collect();
		let kind = ExpressionKind::Call {
			callee: Callee::Function(target),
			arguments,
		};
		let mut call = Value::new(kind, result, span).called(fact, effects);
		let mut block = Block {
			statements,
			result: None,
		};
		if result.has_values() {
			block.result = Some(Box::new(call.expression));
		} else {
			block
				.statements
				.push(Statement::Expression(call.expression));
		}
		call.expression = Expression {
			kind: ExpressionKind::Sequence(block),
			value_type: result,
			span,
		};
		let access = self.functions[function.0 as usize]
			.signature
			.as_ref()?
			.contract
			.access
			.clone();
		self.returned_call(body, &access, call)
	}

	/// A fact can name the alternative of a bound argument, but its parameter receives the
	/// layout of the whole union.
	pub(crate) fn whole_argument(
		&mut self,
		body: &mut Body<'tree>,
		local: LocalId,
		expected: Type,
		span: SourceSpan,
	) -> Option<Value> {
		let value = self.local_value(body, local, span)?;
		if let Type::Union(union) = expected
			&& value.value_type() != expected
			&& self.types.has_object_choice(expected)
			&& body.local(local)?.value_type == Some(expected)
		{
			return Some(value.widened(self, union));
		}
		Some(value)
	}

	/// Hold a value until the call: a compound value is lent where it is.
	pub(crate) fn lend_argument(
		&mut self,
		body: &mut Body<'tree>,
		expected: Type,
		value: Value,
		statements: &mut Vec<Statement>,
	) -> Option<LocalId> {
		if self.lends_place(&value) {
			self.borrow_argument(body, value, statements)
		} else {
			self.bind_argument(body, expected, value, statements)
		}
	}

	pub(crate) fn borrow_argument(
		&mut self,
		body: &mut Body<'tree>,
		value: Value,
		statements: &mut Vec<Statement>,
	) -> Option<LocalId> {
		if crate::iteration::place_root(&value.expression).is_none() {
			if self.fresh_input(body, &value.expression) {
				let local = self.bind_argument(body, value.value_type(), value, statements)?;
				body.locals[local.0 as usize].kind = LocalKind::Mutable;
				return Some(local);
			}
			self.refuse_change(&value);
			return None;
		}
		let (binding, _) = self.borrow_place(body, None, None, value, false)?;
		let Statement::Borrow { local, .. } = binding else {
			unreachable!()
		};
		statements.push(binding);
		Some(local)
	}

	pub(crate) fn bind_argument(
		&self,
		body: &mut Body<'tree>,
		expected: Type,
		value: Value,
		statements: &mut Vec<Statement>,
	) -> Option<LocalId> {
		let local = body.temporary(value.span(), expected)?;
		AccessState::remember(body, local, &value.expression);
		body.access.captures.bind(local, &value.expression);
		let mut path = Vec::new();
		if !self.loaded(value.value_type())
			&& let Some(source) = place(self.types.given(&value.expression), Some(&mut path))
		{
			let source = body.expand_paths(&self.types, source, &path);
			body.access.supplied.insert(local, source);
		}
		for (path, ty, side) in &value.converted {
			let slot = body.observe(local, path.clone(), *ty, value.span())?;
			body.facts.assign(slot, *side);
		}
		let (declaration, _) = statements::initialize(self, body, local, value, None);
		statements.push(declaration);
		Some(local)
	}
}

impl<'tree> Checker<'tree> {
	/// Reserve the implementation's number before checking recursive calls.
	/// All defaults after a pattern use that same entry point.
	pub(super) fn entry_default(
		&mut self,
		entry: &mut Option<FunctionId>,
		parameter: usize,
		ty: Type,
	) -> Option<DefaultArgument> {
		let implementation = *entry.get_or_insert_with(|| {
			self.generated_function(
				"pattern",
				self.span(parameter),
				0,
				Type::Void,
				CheckedBody {
					requirements: Vec::new(),
					returned: None,
					modules: Vec::new(),
					stored_code: StoredCode::default(),
					locals: Vec::new(),
					block: Block::default(),
					errors: Type::Never,
				},
			)
		});
		self.optional_input(Some(implementation), parameter, ty)
	}

	pub(super) fn optional_input(
		&mut self,
		implementation: Option<FunctionId>,
		parameter: usize,
		ty: Type,
	) -> Option<DefaultArgument> {
		let syntax::Parameter::Typed {
			type_expression,
			default: Some(expression),
			..
		} = syntax::parameter(self.tree, parameter)
		else {
			return None;
		};
		if self.dependent_type(type_expression).is_some() {
			self.error(
				codes::DEPENDENT_ARGUMENT,
				"This default can't designate a place. Give this reference in each call",
				self.span(expression),
			);
			return None;
		}
		let provided = Type::Object(
			self.types
				.add_object(vec![Field::new("value".to_owned(), ty)]),
		);
		Some(DefaultArgument::Entry(EntryDefault {
			implementation,
			expression,
			provided,
			incoming: self.optional(provided),
		}))
	}

	/// A written argument skips its default. Bind the resulting value to the
	/// source name, leaving the optional input itself inaccessible.
	pub(crate) fn bind_entry_default(
		&mut self,
		body: &mut Body<'tree>,
		position: usize,
		pending: &'tree [usize],
		default: EntryDefault,
	) -> Option<Statement> {
		let slot = LocalId(position as u32);
		let parameter = body.local(slot)?.clone();
		let ty = parameter.value_type?;
		let span = parameter.name_span;
		let before = body.facts.clone();
		body.hidden_parameters = position..position + pending.len();
		body.pending_parameters = pending;
		let rule = std::mem::replace(&mut body.return_rule, ReturnRule::FieldDefault);
		let fallback = self.value(body, default.expression, Wants::Type(ty));
		body.return_rule = rule;
		body.pending_parameters = &[];
		body.hidden_parameters = 0..0;
		body.facts.join(before);
		let missing = Value::new(
			ExpressionKind::Is {
				local: slot,
				alternative: Type::None,
			},
			Type::Boolean,
			span,
		);
		let provided = Value::new(ExpressionKind::Local(slot), default.provided, span).field(0, ty);
		let value = Value::choice(missing, fallback?, provided, ty, span);
		body.locals[position].name = "".into();
		body.mark_read(slot);
		let local = body
			.declare(parameter.name, span, LocalKind::Let, Some(ty))
			.ok()?;
		body.locals[local.0 as usize].is_read = parameter.is_read;
		let (declaration, _) = statements::initialize(self, body, local, value, None);
		if let Some(side) = body.facts.read(slot) {
			body.facts.assign(local, side);
		}
		Some(declaration)
	}

	/// Stored functions and full calls retain their declared parameter types.
	/// The public function marks every argument present and calls the same body
	/// as a direct call with omitted arguments.
	pub(super) fn with_entry_defaults(
		&mut self,
		mut function: Function,
		defaults: &[Option<DefaultArgument>],
	) -> Function {
		let Some(target) = defaults.iter().find_map(DefaultArgument::implementation) else {
			return function;
		};
		let span = function.span;
		let mut arguments = Vec::new();
		let locals = function.body.locals[..function.parameter_count].to_vec();
		for (position, local) in locals.iter().enumerate() {
			let kind = ExpressionKind::Local(LocalId(position as u32));
			let argument = Value::new(kind, local.value_type, span).expression;
			arguments.push(
				if let Some(DefaultArgument::Entry(default)) = defaults[position] {
					function.body.locals[position].value_type = default.incoming;
					default.supply(argument)
				} else {
					argument
				},
			);
		}
		let call = ExpressionKind::Call {
			callee: Callee::Function(target),
			arguments,
		};
		let result = function.result;
		let mut value = Value::new(call, result, span);
		value.effects = Effects::effect(false, result != Type::Never);
		let wrapper = CheckedBody {
			requirements: Vec::new(),
			returned: None,
			modules: Vec::new(),
			stored_code: StoredCode::default(),
			locals,
			block: value.into_block().block,
			errors: function.body.errors,
		};
		let implementation = self.functions[target.0 as usize]
			.checked
			.as_mut()
			.expect("reserved pattern implementation");
		implementation.span = span;
		implementation.parameter_count = function.parameter_count;
		implementation.result = result;
		implementation.body = std::mem::replace(&mut function.body, wrapper);
		function
	}
}
