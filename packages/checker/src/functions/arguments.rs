//! Direct calls bind the written arguments in source order. The caller then
//! evaluates omitted defaults in parameter order. After a binding pattern,
//! defaults run at entry because they can read its names.

use fa_parser::SourceSpan;

use crate::check::{Checker, checked_body};
use crate::checked::{
	Block, Body as CheckedBody, Callee, Expression, ExpressionKind, Field, Function, FunctionId,
	LocalId, ObjectPart, Statement, Type,
};
use crate::codes;
use crate::facts::Side;
use crate::intervals::Interval;
use crate::scopes::{Body, LocalKind, OffsetRule, ReturnRule};
use crate::statements;
use crate::syntax;
use crate::values::{CallFact, Effects, Value, Wants};

pub(super) struct Supplied {
	pub locals: Vec<Option<LocalId>>,
	pub statements: Vec<Statement>,
	pub effects: Effects,
}

#[derive(Clone, Copy)]
pub(crate) enum DefaultArgument {
	/// The result in terms of earlier parameters, for the preconditions of the call.
	Helper {
		function: FunctionId,
		result: Option<Side>,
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
		pending: &'tree [usize],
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
		}
		let value = self.once(Some(owner), |checker| {
			checker.value(&mut body, index, Wants::Type(result))
		})?;
		for (parameter, read) in start.locals.iter_mut().zip(&mut body.locals) {
			parameter.is_read |= read.is_read;
			read.is_read = true;
		}
		self.report_unused(&body);
		start.errors = self.types.union([start.errors, body.errors]);
		let result = if value.effects.completes {
			result
		} else {
			Type::Never
		};
		let side = Interval::of_type(result).map(|_| value.saved(self, &mut body.facts, result));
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
		})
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
			locals,
			statements,
			effects,
		} = self.bind_supplied(body, &[], &slots, positions, Some(receiver), None)?;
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
		let defaults = entry.signature.as_ref()?.defaults.clone();
		let first = usize::from(receiver.is_some());
		let variadic = entry.signature.as_ref()?.variadic;
		let fixed = parameters.len() - usize::from(variadic);
		let (prefix, tail) = if variadic {
			self.variadic_arguments(arguments, fixed - first, parameters[fixed].0)?
		} else {
			(arguments, &[][..])
		};
		let positions = self.positions(name, span, prefix, &parameters[first..fixed], |i| {
			defaults[first + i].is_some()
		})?;
		let supplied = self.bind_supplied(
			body,
			&[function],
			parameters,
			positions,
			receiver,
			variadic.then_some((tail, span)),
		)?;
		self.complete_call(body, function, span, parameters, supplied)
	}

	/// Evaluate the receiver first, then the supplied arguments in source order.
	pub(super) fn bind_supplied(
		&mut self,
		body: &mut Body<'tree>,
		functions: &[FunctionId],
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
		if let Some(mut value) = receiver {
			self.snapshot_argument(body, functions, 0, &mut value);
			effects = value.effects;
			locals[0] = Some(self.bind_argument(body, parameters[0].1, value, &mut statements)?);
		}
		for (position, index) in positions {
			let position = first + position;
			let expected = parameters[position].1;
			let Some(value) =
				self.supplied_value(body, index, Wants::Type(expected), functions, position)
			else {
				valid = false;
				continue;
			};
			effects = effects.then(value.effects);
			if !effects.completes {
				statements.push(Statement::Expression(value.expression));
				break;
			}
			locals[position] = Some(
				self.call_input(
					body,
					expected,
					value,
					&mut statements,
					functions
						.iter()
						.all(|&id| self.borrows_argument(id, position)),
				)?,
			);
		}
		if let Some((tail, span)) = tail
			&& effects.completes
		{
			let fixed = parameters.len() - 1;
			let expected = parameters[fixed].1;
			let array = self.array_literal(body, tail, span, Wants::Type(expected))?;
			effects = effects.then(array.effects);
			if !effects.completes {
				statements.push(Statement::Expression(array.expression));
			} else {
				locals[fixed] = Some(self.bind_argument(body, expected, array, &mut statements)?);
			}
		}
		valid.then_some(Supplied {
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
			locals,
			mut statements,
			mut effects,
		} = supplied;
		if !effects.completes {
			return Some(Value::stopped(statements, effects, span));
		}
		let defaults = self.functions[function.0 as usize]
			.signature
			.as_ref()?
			.defaults
			.clone();
		// Every default sees just the preceding parameters, all already bound.
		let mut values: Vec<Value> = Vec::with_capacity(parameters.len());
		let mut sides = Vec::new();
		let mut target = function;
		for (position, &(_, expected)) in parameters.iter().enumerate() {
			let local = match locals[position] {
				Some(local) => local,
				None => {
					let (helper, result) = match defaults[position]? {
						DefaultArgument::Entry(default) => {
							target = default.implementation?;
							// This slot gives clause checking only the declared
							// type. Emit the omission as a real none below.
							values.push(Value::new(ExpressionKind::None, expected, span));
							continue;
						}
						DefaultArgument::Helper { function, result } => (function, result),
					};
					let kind = ExpressionKind::Call {
						callee: Callee::Function(helper),
						arguments: values
							.iter()
							.map(|value| value.expression.clone())
							.collect(),
					};
					let helper = self.functions.get(helper.0 as usize)?.checked.as_ref()?;
					if helper.result == Type::Never {
						self.call_errors(function, span, body)?;
						body.facts.never_reached();
						let stop = Value::new(kind, Type::Never, span);
						statements.push(Statement::Expression(stop.expression));
						return Some(Value::stopped(
							statements,
							effects.then(Effects::effect(false, false)),
							span,
						));
					}
					let fact = CallFact::Result(result.map(|side| side.substitute(&sides)));
					let value = Value::new(kind, expected, span).called(fact, Effects::NONE);
					effects = effects.then(value.effects);
					self.bind_argument(body, expected, value, &mut statements)?
				}
			};
			// Preserve the caller's spelling when a clause refers to this
			// argument after the temporaries have been reordered.
			let value = self.local_value(body, local, body.local(local)?.name_span)?;
			if Interval::tracked(expected).is_some() {
				sides.push(value.saved(self, &mut body.facts, expected));
			}
			values.push(value);
		}
		let (result, fact) = self.function_call(function, span, body, Some(&values))?;
		if result == Type::Never {
			body.facts.never_reached();
		}
		let arguments = values
			.into_iter()
			.enumerate()
			.map(|(position, value)| {
				if target != function
					&& let Some(DefaultArgument::Entry(default)) = defaults[position]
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
		let mut block = crate::checked::Block {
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
		call.expression = crate::checked::Expression {
			kind: ExpressionKind::Do(block),
			value_type: result,
			span,
		};
		Some(call)
	}

	pub(crate) fn bind_argument(
		&self,
		body: &mut Body<'tree>,
		expected: Type,
		value: Value,
		statements: &mut Vec<Statement>,
	) -> Option<LocalId> {
		let local = body.temporary(value.span(), expected)?;
		for (field, side) in &value.field_inputs {
			let slot = body.observe(local, field.path.clone(), field.ty, value.span())?;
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
		expression: usize,
		ty: Type,
	) -> DefaultArgument {
		let implementation = *entry.get_or_insert_with(|| {
			self.generated_function(
				"pattern",
				self.span(expression),
				0,
				Type::Void,
				CheckedBody {
					modules: Vec::new(),
					locals: Vec::new(),
					block: Block::default(),
					errors: Type::Never,
				},
			)
		});
		self.optional_input(Some(implementation), expression, ty)
	}

	pub(super) fn optional_input(
		&mut self,
		implementation: Option<FunctionId>,
		expression: usize,
		ty: Type,
	) -> DefaultArgument {
		let provided = Type::Object(
			self.types
				.add_object(vec![Field::new("value".to_owned(), ty)]),
		);
		DefaultArgument::Entry(EntryDefault {
			implementation,
			expression,
			provided,
			incoming: self.optional(provided),
		})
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
			modules: Vec::new(),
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
