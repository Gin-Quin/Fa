//! Collection methods with callbacks. The receiver and the function are
//! evaluated once, before the initial accumulator and the first iteration.

mod delete;

use fa_parser::SourceSpan;

use crate::access::Access;
use crate::array_methods::Change;
use crate::check::Checker;
use crate::checked::{
	Block, ExpressionKind, Field, FunctionType, LocalId, Statement, TableKind, Type,
};
use crate::codes;
use crate::contracts::Contract;
use crate::generics::Usage;
use crate::iterators::{Chain, Items};
use crate::scopes::Body;
use crate::syntax;
use crate::values::{Effects, Value, Wants};

/// How the receiver of a function calls it.
pub(crate) struct CallbackUse<'a> {
	pub parameters: Vec<Type>,
	/// The type of the function chooses the result when nothing does.
	pub result: Option<Type>,
	/// What the body of a lambda wants then.
	pub inferred: Wants,
	/// The positions of the arguments that the function takes.
	pub owned: &'a [usize],
	pub is_async: bool,
	/// The collection of the elements, and the parameter that receives one.
	pub elements: Option<(&'a Value, usize)>,
	/// Whether the caller only asks for the type of the result.
	pub is_probe: bool,
	pub needs_value: bool,
}

impl CallbackUse<'_> {
	/// The function borrows its arguments and never waits.
	pub fn borrowing(parameters: Vec<Type>, result: Option<Type>) -> Self {
		Self {
			parameters,
			result,
			inferred: Wants::Any,
			owned: &[],
			is_async: false,
			elements: None,
			is_probe: false,
			needs_value: true,
		}
	}
}

/// An entry is one value in storage, but map callbacks see two parameters.
#[derive(Clone, Copy)]
enum Inputs {
	Array(Type, Type),
	Set(Type),
	Map(Type, Type),
}

impl Inputs {
	fn new(checker: &Checker, source: Type) -> Self {
		match source {
			Type::Array(id) if id.is_pool() => Self::Set(checker.types.item_type(id)),
			Type::Array(id) => {
				let index = checker.count_type();
				Self::Array(checker.types.item_type(id), index)
			}
			Type::Table(id) if let Some((key, value)) = checker.types.map_pair(id) => {
				Self::Map(key, value)
			}
			Type::Table(id) => Self::Set(checker.types.table_item(id)),
			_ => unreachable!("collection callback"),
		}
	}

	fn parameters(self, parameters: &mut Vec<Type>) {
		match self {
			Self::Array(item, index) | Self::Map(item, index) => parameters.extend([item, index]),
			Self::Set(item) => parameters.push(item),
		}
	}

	fn arguments(self, args: &mut Vec<Value>, item: Value, index: Value) {
		match self {
			Self::Array(..) => args.extend([item, index]),
			Self::Set(_) => args.push(item),
			Self::Map(key, value) => {
				args.extend([item.clone().field(0, key), item.field(1, value)])
			}
		}
	}
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Traversal {
	Map,
	Filter,
	Reduce,
	Find,
	FindIndex,
	Some,
	Every,
	KeyedBy,
}

impl Traversal {
	pub fn named(receiver: Type, name: &str) -> Option<Self> {
		Some(match name {
			"keyedBy" if matches!(receiver, Type::Array(_)) => Self::KeyedBy,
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
			Self::Map | Self::KeyedBy => None,
			Self::Reduce => initial.map(Value::value_type),
			_ => Some(Type::Boolean),
		}
	}

	fn initial(
		self,
		checker: &mut Checker,
		receiver: Type,
		item: Type,
		mapped: Type,
		span: SourceSpan,
	) -> Value {
		match self {
			Self::Map | Self::Filter => {
				let ty = match (self, receiver) {
					(Self::Map, Type::Table(id))
						if let Some((key, _)) = checker.types.map_pair(id) =>
					{
						let fields =
							vec![Field::new("0".into(), key), Field::new("1".into(), mapped)];
						let pair = Type::Object(checker.types.add_object(fields));
						checker.types.table(pair, TableKind::Map)
					}
					(Self::Filter, Type::Table(id)) => {
						let kind = if id.is_map() {
							TableKind::Map
						} else {
							TableKind::Set
						};
						checker.types.table(item, kind)
					}
					_ => checker
						.types
						.array(if self == Self::Map { mapped } else { item }),
				};
				Value::new(ExpressionKind::Array(Vec::new()), ty, span)
			}
			Self::KeyedBy => {
				let fields = [mapped, item].into_iter().enumerate();
				let fields = fields.map(|(position, ty)| Field::new(position.to_string(), ty));
				let pair = Type::Object(checker.types.add_object(fields.collect()));
				let ty = checker.types.table(pair, TableKind::Map);
				Value::new(ExpressionKind::Array(Vec::new()), ty, span)
			}
			Self::Find => Value::new(ExpressionKind::None, checker.optional(item), span),
			Self::FindIndex => Value::integer((-1).into(), Type::Integer(checker.integer()), span),
			Self::Some | Self::Every => Value::boolean(self == Self::Every, span),
			Self::Reduce => unreachable!("reduce has an initial value"),
		}
	}

	fn step(
		self,
		checker: &Checker,
		local: LocalId,
		current: Value,
		item: Value,
		call: Value,
		span: SourceSpan,
	) -> Block {
		if self == Self::KeyedBy {
			let item = item.stored_item(&checker.types);
			let is_new = checker.map_put(current, call, item, span);
			return Block {
				statements: vec![Statement::Assert {
					text: "`keyedBy` gives a different key to each item".to_owned(),
					condition: is_new.expression,
					span,
				}],
				result: None,
			};
		}
		let mut statements = Vec::new();
		let assign = |value: Value| Statement::Assign {
			local,
			path: Vec::new(),
			value: value.expression,
		};
		let push = |value: Value| {
			let insert = match current.value_type() {
				Type::Table(id) if self == Self::Map => {
					let key = item.clone().field(0, checker.types.table_key(id));
					checker.map_put(current, key.stored_item(&checker.types), value, span)
				}
				Type::Table(_) => crate::table_methods::table_put(current, value, span),
				_ => Change::Push.call(vec![current, value], Type::Void, span),
			};
			insert.into_statement().0
		};
		match self {
			Self::Map => statements.push(push(call)),
			Self::Reduce => statements.push(assign(call)),
			_ => {
				let mut matched = match self {
					Self::Filter => vec![push(item.clone().stored_item(&checker.types))],
					Self::Find | Self::FindIndex => vec![assign(item)],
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
	pub fn traverse_collection(
		&mut self,
		body: &mut Body<'tree>,
		chain: Chain,
		method: Traversal,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let ty = self.inferred_type(chain.collection_type, chain.source.span())?;
		let (callback, seed, seed_first) = if method == Traversal::Reduce {
			let ordered = self.builtin_arguments(
				"reduce",
				span,
				arguments,
				["callback", "initial"].into_iter(),
			)?;
			let first = ordered[0].0;
			(ordered[first].1, Some(ordered[1 - first].1), first == 1)
		} else {
			(
				self.single_argument("collection method", span, arguments, "callback")?,
				None,
				false,
			)
		};
		let is_entries = chain.items == Items::Entries;
		let mut chain = chain;
		if method == Traversal::Map
			&& let Type::Table(id) = ty
			&& let Some((key, _)) = self.types.map_pair(id)
		{
			chain.source = chain.source.giving_items(&self.types, key);
		}
		let is_kept = match method {
			Traversal::Filter | Traversal::KeyedBy => true,
			Traversal::Find => !is_entries,
			_ => false,
		};
		let copy = method != Traversal::FindIndex;
		let mut receiver = chain.source.clone();
		let mut result = self.reading_chain(
			body,
			chain,
			(is_kept, copy),
			span,
			|checker, body, collection, stages| {
				let item = stages.item;
				let inputs = match is_entries {
					true => Inputs::new(checker, ty),
					false => Inputs::Set(item),
				};
				let apply = |checker: &mut Self,
				             body: &mut Body<'tree>,
				             early_seed: Option<Value>| {
					// A lambda can be checked once the seed type is known. Other
					// expressions are evaluated in the order written.
					let supplied = if syntax::lambda(checker.tree, callback)
						|| checker.callback_at(body, callback).is_some()
						|| checker
							.generic_at(Some(body), callback)
							.is_some_and(|(template, _)| template.is_function())
					{
						None
					} else {
						let value = checker.callback_expression(body, callback)?;
						if !value.effects.completes {
							return Some(value.at(span));
						}
						Some(value)
					};
					let seed = if let Some(value) = early_seed {
						Some(value)
					} else if let Some(seed) = seed {
						let value = checker.value(body, seed, Wants::Value)?;
						checker.inferred_type(value.value_type(), value.span())?;
						Some(value)
					} else {
						None
					};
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
					inputs.parameters(&mut parameters);
					// Each call takes the accumulator and gives the next one.
					let owns =
						|ty: &&Type| method == Traversal::Reduce && checker.types.takes(**ty);
					let owned: &[usize] = match parameters.first().filter(owns) {
						Some(_) => &[0],
						None => &[],
					};
					let expected =
						method.callback_result(seed.as_ref().filter(|v| v.effects.completes));
					let position = usize::from(method == Traversal::Reduce);
					let usage = CallbackUse {
						owned,
						elements: (!stages.is_made).then_some((&stages.elements, position)),
						..CallbackUse::borrowing(parameters, expected)
					};
					let callback = if let Some(value) = supplied {
						checker.adapt_callback(body, Some(&receiver), value, usage)?
					} else {
						checker.callback(body, Some(&receiver), callback, usage)?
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
						let initial =
							seed.unwrap_or_else(|| method.initial(checker, ty, item, output, span));
						if !initial.effects.completes {
							return Some(initial.at(span));
						}
						if let Type::Table(table) = initial.value_type() {
							let item = checker.types.table_item(table);
							checker.checked_table(item, table.kind, span)?;
						}
						if errors != Type::Never {
							checker.fails(body, errors, Some("callback"), span)?;
						}
						let effects = initial.effects.then(Effects::effect(false, true));
						checker.run_stages(body, &collection, stages, span)?;
						if !is_entries {
							checker.check_repeated(body, &function, span)?;
						}
						let mut folded = checker.fold_collection(
							body,
							collection,
							initial,
							|checker, body, local, current, item, position| {
								let (mut statements, item) = checker.staged(body, stages, item)?;
								let mut args = Vec::new();
								if method == Traversal::Reduce {
									args.push(current.clone());
								}
								let matched = match method {
									Traversal::FindIndex => {
										let slot = item.selected_slot();
										slot.filter(|_| stages.is_linked)
											.unwrap_or_else(|| position.clone())
									}
									Traversal::Find => stages.kept(checker, item.clone()),
									_ => item.clone(),
								};
								inputs.arguments(&mut args, item, position);
								let args = checker.with_slots(&function, args);
								let called = function.invoke_callback(args, count, output, span);
								let mut step =
									method.step(checker, local, current, matched, called, span);
								step.statements.splice(..0, statements.drain(..));
								Some(step)
							},
						)?;
						folded.effects = effects;
						Some(folded)
					})
				};
				if seed_first {
					let value = checker.value(body, seed?, Wants::Value)?;
					checker.inferred_type(value.value_type(), value.span())?;
					checker.capture(body, value, span, true, |checker, body, local| {
						let value = checker.local_value(body, local, span)?;
						apply(checker, body, Some(value))
					})
				} else {
					apply(checker, body, None)
				}
			},
		)?;
		if method == Traversal::Map {
			self.measure(body, &mut receiver);
			let length = receiver.side();
			result.interval = Some(length.interval);
			result.origin = length.origin;
		}
		Some(result)
	}

	/// Collection methods never store their callback. A directly supplied
	/// local function can read its captures at the call site.
	fn callback_expression(&mut self, body: &mut Body<'tree>, index: usize) -> Option<Value> {
		if let syntax::View::Name(name) = syntax::view(self.tree, index)
			&& let Some(local) = body.lookup(self.text(name))
		{
			return self.local_reference(body, local, self.span(index));
		}
		self.value(body, index, Wants::Value)
	}

	/// A callback may ignore trailing arguments. Its inputs still have to establish every
	/// precondition of its visible function type.
	pub fn callback(
		&mut self,
		body: &mut Body<'tree>,
		receiver: Option<&Value>,
		index: usize,
		mut usage: CallbackUse<'_>,
	) -> Option<Value> {
		let span = self.span(index);
		if let Some(elements) = usage.elements
			&& let Some(slot) = self.lends_elements(body, index, elements)
		{
			usage.parameters[elements.1] = slot;
		}
		let (parameters, result) = (&usage.parameters, usage.result);
		let value = if self.callback_at(body, index).is_some() {
			self.callback_instance(body, index, Usage::Callback(parameters, result))?
		} else if let Some((template, explicit)) = self.generic_at(Some(body), index)
			&& template.is_function()
		{
			let function = self.applied_function(
				template,
				explicit.unwrap_or_default(),
				span,
				Usage::Callback(parameters, result),
			)?;
			self.function_value(function, span)?
		} else if syntax::lambda(self.tree, index) {
			let expected = FunctionType {
				is_async: usage.is_async,
				prints_arguments: false,
				is_lent: false,
				variadic: false,
				names: Vec::new(),
				parameters: parameters.clone(),
				result: result.unwrap_or(Type::Never),
				errors: Type::Never,
				contract: Contract {
					access: Box::new(Access::taking(usage.owned)),
					..Contract::default()
				},
			};
			self.lending(body, index, |checker, body| {
				checker.nested(span, 1, |checker| {
					let inferred = result.is_none().then_some(usage.inferred);
					checker.lambda(body, index, Some(&expected), inferred)
				})
			})?
		} else {
			self.callback_expression(body, index)?
		};
		self.adapt_callback(body, receiver, value, usage)
	}

	fn adapt_callback(
		&mut self,
		body: &mut Body<'tree>,
		receiver: Option<&Value>,
		value: Value,
		usage: CallbackUse<'_>,
	) -> Option<Value> {
		let mut parameters = usage.parameters;
		let span = value.span();
		if !value.effects.completes {
			return Some(value);
		}
		let Type::Function(_) = value.value_type() else {
			self.error(
				codes::TYPE_MISMATCH,
				"A collection callback must be a function",
				span,
			);
			return None;
		};
		let value = self.bind_callback_requirements(body, value)?;
		let Type::Function(id) = value.value_type() else {
			return None;
		};
		let source = self.types.function(id);
		let result = usage.result.unwrap_or(source.result);
		if usage.needs_value && !result.has_values() {
			self.error(
				codes::TYPE_MISMATCH,
				"This callback must return a value",
				span,
			);
			return None;
		}
		if usage.is_probe {
			return Some(value);
		}
		parameters.truncate(source.parameters.len());
		let mut access = source.contract.access.clone();
		access.only_modules(usage.owned);
		let contract = Contract {
			access,
			..Contract::default()
		};
		let target = self.add_signature(FunctionType {
			is_async: usage.is_async,
			prints_arguments: false,
			is_lent: false,
			variadic: false,
			names: Vec::new(),
			parameters,
			result,
			errors: source.errors,
			contract,
		});
		let value = self.typed(body, value, Wants::Type(target), false)?;
		self.run_callback(body, receiver, &value, span)?;
		Some(value)
	}

	/// The effects of a callback on the code around the call that runs it. The call holds its
	/// receiver while the callback runs.
	pub(crate) fn run_callback(
		&mut self,
		body: &mut Body<'tree>,
		receiver: Option<&Value>,
		callback: &Value,
		span: SourceSpan,
	) -> Option<()> {
		let Type::Function(id) = callback.value_type() else {
			unreachable!("a callback is a function")
		};
		let signature = self.types.function(id);
		let (result, access) = (signature.result, signature.contract.access.clone());
		let values: Vec<_> = receiver.into_iter().chain([callback]).cloned().collect();
		self.leaves_blocks(body, result, |checker, body| {
			checker.apply_access(body, &access, &values, span)?;
			checker.check_repeated(body, callback, span)
		})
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
