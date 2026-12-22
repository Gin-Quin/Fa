//! Collection methods with callbacks. The receiver and the function are
//! evaluated once, before the initial accumulator and the first iteration.

use fa_parser::SourceSpan;

use crate::array_methods::Change;
use crate::check::Checker;
use crate::checked::{ArrayId, Block, ExpressionKind, FunctionType, LocalId, Statement, Type};
use crate::codes;
use crate::contracts::Contract;
use crate::scopes::Body;
use crate::syntax;
use crate::values::{Effects, Value, Wants};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Traversal {
	Map,
	Filter,
	Reduce,
	Find,
	Some,
	Every,
}

impl Traversal {
	pub fn named(name: &str) -> Option<Self> {
		Some(match name {
			"map" => Self::Map,
			"filter" => Self::Filter,
			"reduce" => Self::Reduce,
			"find" => Self::Find,
			"some" => Self::Some,
			"every" => Self::Every,
			_ => return None,
		})
	}

	fn callback_result(self, initial: Option<&Value>) -> Option<Type> {
		match self {
			Self::Map => None,
			Self::Reduce => initial.map(Value::value_type),
			_ => Some(Type::Boolean),
		}
	}

	fn initial(self, checker: &mut Checker, item: Type, mapped: Type, span: SourceSpan) -> Value {
		match self {
			Self::Map | Self::Filter => {
				let ty = checker
					.types
					.array(if self == Self::Map { mapped } else { item });
				Value::new(ExpressionKind::Array(Vec::new()), ty, span)
			}
			Self::Find => Value::new(ExpressionKind::None, checker.optional(item), span),
			Self::Some | Self::Every => Value::boolean(self == Self::Every, span),
			Self::Reduce => unreachable!("reduce has an initial value"),
		}
	}

	fn step(
		self,
		local: LocalId,
		current: Value,
		item: Value,
		call: Value,
		span: SourceSpan,
	) -> Block {
		let mut statements = Vec::new();
		let assign = |value: Value| Statement::Assign {
			local,
			path: Vec::new(),
			value: value.expression,
		};
		let push = |item: Value| {
			Change::Push
				.call(vec![current, item], Type::Void, span)
				.into_statement()
				.0
		};
		match self {
			Self::Map => statements.push(push(call)),
			Self::Reduce => statements.push(assign(call)),
			_ => {
				let mut matched = match self {
					Self::Filter => vec![push(item)],
					Self::Find => vec![assign(item)],
					_ => vec![assign(Value::boolean(self == Self::Some, span))],
				};
				if self != Self::Filter {
					matched.push(Statement::Break(None));
				}
				let test = if self == Self::Every {
					Value::new(
						ExpressionKind::Not(Box::new(call.expression)),
						Type::Boolean,
						span,
					)
				} else {
					call
				};
				let kind = ExpressionKind::If {
					condition: Box::new(test.expression),
					then_block: Block {
						statements: matched,
						result: None,
					},
					else_block: None,
				};
				statements.push(Statement::Expression(
					Value::new(kind, Type::Void, span).expression,
				));
			}
		}
		Block {
			statements,
			result: None,
		}
	}
}

impl<'tree> Checker<'tree> {
	pub fn traverse_array(
		&mut self,
		body: &mut Body<'tree>,
		array: Value,
		id: ArrayId,
		method: Traversal,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		self.inferred_type(array.value_type(), array.span())?;
		if method == Traversal::Reduce {
			self.argument_count(
				"reduce",
				span,
				arguments,
				["callback", "initial"].into_iter(),
			)?;
		} else {
			self.argument_count(
				"collection method",
				span,
				arguments,
				["callback"].into_iter(),
			)?;
		}
		let length = array.side();
		let mut result = self.capture(body, array, span, true, |checker, body, source| {
			let array = checker.local_value(body, source, span)?;
			let item = checker.types.item_type(id);
			// A lambda cannot change facts in its enclosing scope. Other
			// expressions must be checked before the seed, in evaluation order.
			let supplied = if syntax::lambda(checker.tree, arguments[0]) {
				None
			} else {
				let value = checker.value(body, arguments[0], Wants::Value)?;
				if !value.effects.completes {
					return Some(value.at(span));
				}
				Some(value)
			};
			let seed = if let Some(&seed) = arguments.get(1) {
				let value = checker.value(body, seed, Wants::Value)?;
				checker.inferred_type(value.value_type(), value.span())?;
				Some(value)
			} else {
				None
			};
			let mut index = checker.integer();
			index.minimum = 0.into();
			let mut parameters: Vec<_> = seed
				.iter()
				.map(|seed| {
					if seed.effects.completes {
						seed.value_type()
					} else {
						item
					}
				})
				.collect();
			parameters.extend([item, Type::Integer(index)]);
			let expected = method.callback_result(seed.as_ref().filter(|v| v.effects.completes));
			let callback = if let Some(value) = supplied {
				checker.adapt_callback(body, value, parameters, expected)?
			} else {
				checker.callback(body, arguments[0], parameters, expected)?
			};
			checker.capture(body, callback, span, true, |checker, body, function| {
				let function = checker.local_value(body, function, span)?;
				let Type::Function(id) = function.value_type() else {
					return None;
				};
				let signature = checker.types.function(id);
				let (count, output, errors) = (
					signature.parameters.len(),
					signature.result,
					signature.errors,
				);
				let initial = seed.unwrap_or_else(|| method.initial(checker, item, output, span));
				if !initial.effects.completes {
					return Some(initial.at(span));
				}
				if errors != Type::Never {
					checker.fails(body, errors, Some("callback"), span)?;
				}
				let effects = initial.effects.then(Effects::effect(false, true));
				let mut folded = checker.fold_collection(
					body,
					array,
					initial,
					|_, _, local, current, item, position| {
						let mut args = Vec::new();
						if method == Traversal::Reduce {
							args.push(current.clone());
						}
						args.extend([item.clone(), position]);
						let called = function.invoke_callback(args, count, output, span);
						Some(method.step(local, current, item, called, span))
					},
				)?;
				folded.effects = effects;
				Some(folded)
			})
		})?;
		if method == Traversal::Map {
			result.interval = Some(length.interval);
			result.origin = length.origin;
		}
		Some(result)
	}

	/// A callback may ignore trailing arguments. Its inputs still have to
	/// establish every precondition of its visible function type.
	pub fn callback(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		parameters: Vec<Type>,
		result: Option<Type>,
	) -> Option<Value> {
		let span = self.span(index);
		let value = if syntax::lambda(self.tree, index) {
			let expected = FunctionType {
				parameters: parameters.clone(),
				result: result.unwrap_or(Type::Never),
				errors: Type::Never,
				contract: Contract::default(),
			};
			self.nested(span, 1, |checker| {
				checker.lambda(body, index, Some(&expected), result.is_none())
			})?
		} else {
			self.value(body, index, Wants::Value)?
		};
		self.adapt_callback(body, value, parameters, result)
	}

	fn adapt_callback(
		&mut self,
		body: &mut Body<'tree>,
		value: Value,
		mut parameters: Vec<Type>,
		result: Option<Type>,
	) -> Option<Value> {
		let span = value.span();
		if !value.effects.completes {
			return Some(value);
		}
		let Type::Function(id) = value.value_type() else {
			self.error(
				codes::TYPE_MISMATCH,
				"A collection callback must be a function",
				span,
			);
			return None;
		};
		let source = self.types.function(id);
		parameters.truncate(source.parameters.len());
		let result = result.unwrap_or(source.result);
		if !result.has_values() {
			self.error(
				codes::TYPE_MISMATCH,
				"This callback must return a value",
				span,
			);
			return None;
		}
		let target = self.types.function_type(FunctionType {
			parameters,
			result,
			errors: source.errors,
			contract: Contract::default(),
		});
		self.typed(body, value, Wants::Type(target), false)
	}
}

impl Value {
	pub fn invoke_callback(
		self,
		arguments: Vec<Value>,
		count: usize,
		result: Type,
		span: SourceSpan,
	) -> Value {
		let kind = ExpressionKind::IndirectCall {
			callee: Box::new(self.expression),
			arguments: arguments
				.into_iter()
				.take(count)
				.map(|value| value.expression)
				.collect(),
		};
		Value::new(kind, result, span).with(None, Effects::effect(false, true))
	}
}
