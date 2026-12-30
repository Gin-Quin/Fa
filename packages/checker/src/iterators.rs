//! An iterator reads a collection item by item. It is not a value: the chain that starts at
//! `values()` or `keys()` ends where it is written, and becomes one loop. Each round takes an item
//! through every step before the next item is read.

use fa_parser::SourceSpan;

use crate::array_methods::Change;
use crate::callbacks::{CallbackUse, Traversal};
use crate::check::Checker;
use crate::checked::{
	ArithmeticOperator, Block, ComparisonOperator, ExpressionKind, LocalId, Overflow, Statement,
	Type,
};
use crate::codes;
use crate::scopes::{Body, LocalKind};
use crate::statements::initialize;
use crate::syntax::{self, View};
use crate::values::{Effects, Value, Wants};

/// A collection, then what each item goes through. Nothing has run yet.
pub(crate) struct Chain {
	pub source: Value,
	pub items: Items,
	/// The type of the collection that the code sees.
	pub collection_type: Type,
	/// The collection of the items, as the code names it.
	elements: Value,
	/// Whether the source has the slots of the items, in the pool of the elements.
	is_linked: bool,
	steps: Vec<Step>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Items {
	/// A method of the collection itself, which also gives the index or the key.
	Entries,
	Values,
	/// The keys or the values of a map: a field of its entries.
	Column(usize),
}

impl Items {
	pub fn named(collection: Type, name: &str) -> Option<Self> {
		let is_map = matches!(collection, Type::Table(id) if id.is_map());
		Some(match name {
			"keys" if is_map => Self::Column(0),
			"values" if is_map => Self::Column(1),
			"values" => Self::Values,
			_ => return None,
		})
	}
}

struct Step {
	kind: StepKind,
	arguments: Vec<usize>,
	span: SourceSpan,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StepKind {
	Map,
	Filter,
	FirstValues,
}

impl StepKind {
	fn named(name: &str) -> Option<Self> {
		Some(match name {
			"map" => Self::Map,
			"filter" => Self::Filter,
			"firstValues" => Self::FirstValues,
			_ => return None,
		})
	}
}

/// The steps once their arguments have run, in the order written.
pub(crate) struct Stages {
	column: Option<usize>,
	pub elements: Value,
	pub is_linked: bool,
	stages: Vec<Stage>,
	callbacks: Vec<Value>,
	/// The type of the items that the chain gives.
	pub item: Type,
	/// Whether a `try` before the chain already sends the errors of its functions.
	pub is_tried: bool,
	/// Whether a `map` made the items: they belong to their round.
	pub is_made: bool,
}

struct Stage {
	kind: StepKind,
	/// The function, or how many items are still wanted.
	local: LocalId,
	/// How many parameters the function has, and what it gives.
	count: usize,
	result: Type,
	span: SourceSpan,
}

impl Chain {
	pub fn entries(source: Value) -> Self {
		Self::over(source, Items::Entries)
	}

	pub fn over(source: Value, items: Items) -> Self {
		Self {
			collection_type: source.value_type(),
			elements: source.clone(),
			source,
			items,
			is_linked: false,
			steps: Vec::new(),
		}
	}

	/// The elements that the side of a relation gives.
	pub fn linked(mut side: Value) -> Self {
		match side.side.take() {
			Some(many) => Self {
				is_linked: true,
				collection_type: many.ty,
				..Self::held(side, many.items.clone())
			},
			None => Self::entries(side),
		}
	}

	/// The items of a collection that the code around already holds in `source`.
	pub fn held(source: Value, elements: Value) -> Self {
		Self {
			collection_type: elements.value_type(),
			elements,
			..Self::entries(source)
		}
	}

	fn makes_items(&self) -> bool {
		self.steps.iter().any(|step| step.kind == StepKind::Map)
	}
}

impl Stages {
	/// Whether a round can end before the reader sees an item.
	pub fn skips(&self) -> bool {
		self.stages.iter().any(|stage| stage.kind != StepKind::Map)
	}
}

impl<'tree> Checker<'tree> {
	/// Checks what reads a chain: the receiver of a method, or the source of a `for`. A chain gives
	/// no value, and leaves itself in `self.chain`.
	pub(crate) fn chain_or<T>(
		&mut self,
		index: usize,
		value: impl FnOnce(&mut Self) -> Option<T>,
	) -> Result<Chain, Option<T>> {
		self.reads_chain =
			matches!(syntax::view(self.tree, index), View::Call { .. }).then(|| self.span(index));
		let value = value(self);
		self.reads_chain = None;
		self.chain.take().map(|chain| *chain).ok_or(value)
	}

	/// Gives a chain to the code that reads it. Anywhere else, the chain would need a value.
	pub(crate) fn give_chain(&mut self, chain: Chain, is_read: bool, span: SourceSpan) {
		if is_read {
			self.chain = Some(Box::new(chain));
			return;
		}
		self.error(
			codes::KEPT_ITERATOR,
			"An iterator is read where it is written. Collect its values with `toArray()`, or read them with a `for`",
			span,
		);
	}

	/// The method that ends a chain, or its next step.
	pub(crate) fn chain_method(
		&mut self,
		body: &mut Body<'tree>,
		mut chain: Chain,
		member: usize,
		(explicit, arguments): (&[usize], &[usize]),
		is_read: bool,
		span: SourceSpan,
	) -> Option<Value> {
		let View::Name(name) = syntax::view(self.tree, member) else {
			return None;
		};
		self.no_generic_arguments(explicit, span)?;
		let text = self.text(name);
		if let Some(kind) = StepKind::named(text) {
			chain.steps.push(Step {
				kind,
				arguments: arguments.to_vec(),
				span,
			});
			self.give_chain(chain, is_read, span);
			return None;
		}
		// The arguments of the steps run after the source and before its first item is read.
		let source = Some(chain.source.expression.clone());
		self.after_arguments(body, &source, |checker, body| match text {
			"toArray" => {
				checker.argument_count(text, span, arguments, std::iter::empty())?;
				checker.collect_chain(body, chain, span)
			}
			"reduce" | "find" | "some" | "every" => {
				let method = Traversal::named(Type::Never, text)?;
				checker.traverse_collection(body, chain, method, arguments, span)
			}
			_ => {
				let message = format!(
					"An iterator has no member `{text}`. Collect its values first with `toArray()`"
				);
				checker.error(codes::UNKNOWN_MEMBER, message, name.span());
				None
			}
		})
	}

	/// Hold the collection and evaluate the steps, then let the operation read the items.
	pub(crate) fn reading_chain(
		&mut self,
		body: &mut Body<'tree>,
		chain: Chain,
		(is_kept, later): (bool, bool),
		span: SourceSpan,
		operation: impl FnOnce(&mut Self, &mut Body<'tree>, Value, &Stages) -> Option<Value>,
	) -> Option<Value> {
		let item = self.items_of(chain.collection_type, chain.items)?;
		let mut source = chain.source.clone();
		if is_kept && !chain.is_linked && !chain.makes_items() {
			source = source.giving_items(&self.types, item);
		}
		self.held_operand(body, source, span, later, |checker, body, local| {
			let source = checker.local_value(body, local, span)?;
			let mut statements = Vec::new();
			let (stages, effects) = checker.stages(body, &source, chain, &mut statements)?;
			if !effects.completes {
				return Some(Value::stopped(statements, effects, span));
			}
			let value = operation(checker, body, source, &stages)?;
			if statements.is_empty() {
				return Some(value);
			}
			let (interval, origin) = (value.interval, value.origin);
			let mut block = value.into_block();
			block.block.statements.splice(..0, statements);
			block.effects = effects.then(block.effects);
			let mut value = block.into_value(span);
			(value.interval, value.origin) = (interval, origin);
			Some(value)
		})
	}

	fn items_of(&self, ty: Type, items: Items) -> Option<Type> {
		match (items, ty) {
			(Items::Column(field), Type::Table(id)) => {
				let (key, value) = self.types.map_pair(id)?;
				Some(if field == 0 { key } else { value })
			}
			_ => self.types.collection_item(ty),
		}
	}

	/// Evaluate the arguments of the steps.
	pub(crate) fn stages(
		&mut self,
		body: &mut Body<'tree>,
		source: &Value,
		chain: Chain,
		statements: &mut Vec<Statement>,
	) -> Option<(Stages, Effects)> {
		let item = self.items_of(chain.collection_type, chain.items)?;
		let mut stages = Stages {
			column: match chain.items {
				Items::Column(field) => Some(field),
				_ => None,
			},
			stages: Vec::new(),
			callbacks: Vec::new(),
			elements: chain.elements,
			is_linked: chain.is_linked,
			item,
			is_tried: false,
			is_made: false,
		};
		let mut effects = Effects::NONE;
		for step in chain.steps {
			let value = match step.kind {
				StepKind::FirstValues => self.wanted_items(body, &step)?,
				_ => {
					let name = if step.kind == StepKind::Map {
						"map"
					} else {
						"filter"
					};
					let argument =
						self.single_argument(name, step.span, &step.arguments, "callback")?;
					let result = (step.kind == StepKind::Filter).then_some(Type::Boolean);
					let usage = CallbackUse {
						elements: (!stages.is_made).then_some((&stages.elements, 0)),
						..CallbackUse::borrowing(vec![stages.item], result)
					};
					self.callback(body, Some(source), argument, usage)?
				}
			};
			effects = effects.then(value.effects);
			if !effects.completes {
				statements.push(value.into_statement().0);
				break;
			}
			// The number of items still wanted goes down to zero, whatever the type of the first one.
			let ty = match step.kind {
				StepKind::FirstValues => Type::Integer(self.integer()),
				_ => value.value_type(),
			};
			let mut stage = Stage {
				kind: step.kind,
				local: body.temporary(step.span, ty)?,
				count: 0,
				result: Type::Boolean,
				span: step.span,
			};
			if let Type::Function(id) = value.value_type() {
				let signature = self.types.function(id);
				(stage.count, stage.result) = (signature.parameters.len(), signature.result);
				stages.callbacks.push(value.clone());
			} else {
				body.locals[stage.local.0 as usize].kind = LocalKind::Mutable;
			}
			if stage.kind == StepKind::Map {
				(stages.item, stages.is_made) = (stage.result, true);
			}
			statements.push(initialize(self, body, stage.local, value, None).0);
			stages.stages.push(stage);
		}
		Some((stages, effects))
	}

	fn wanted_items(&mut self, body: &mut Body<'tree>, step: &Step) -> Option<Value> {
		let integer = Type::Integer(self.integer());
		if step.arguments.is_empty() {
			return Some(Value::integer(1.into(), integer, step.span));
		}
		let argument = self.single_argument("firstValues", step.span, &step.arguments, "count")?;
		self.value(body, argument, Wants::Type(integer))
	}

	/// The functions of the steps run in turn, so each one sees what the others change.
	pub(crate) fn run_stages(
		&mut self,
		body: &mut Body<'tree>,
		source: &Value,
		stages: &Stages,
		span: SourceSpan,
	) -> Option<()> {
		for callback in &stages.callbacks {
			self.run_callback(body, Some(source), callback, callback.span())?;
		}
		if !stages.is_tried {
			self.steps_fail(body, stages)?;
		}
		for callback in &stages.callbacks {
			self.check_repeated(body, callback, span)?;
		}
		Some(())
	}

	pub(crate) fn steps_fail(&mut self, body: &mut Body<'tree>, stages: &Stages) -> Option<()> {
		for callback in &stages.callbacks {
			if let Type::Function(id) = callback.value_type()
				&& let errors = self.types.function(id).errors
				&& errors != Type::Never
			{
				self.fails(body, errors, Some("callback"), callback.span())?;
			}
		}
		Some(())
	}

	/// What a round does before its item is read, and this item.
	pub(crate) fn staged(
		&mut self,
		body: &mut Body<'tree>,
		stages: &Stages,
		item: Value,
	) -> Option<(Vec<Statement>, Value)> {
		let mut statements = Vec::new();
		let mut item = match stages.column {
			None if stages.is_linked => {
				let pool = &stages.elements;
				let span = item.span();
				let slot = body.temporary(span, item.value_type())?;
				let ty = self.types.collection_item(pool.value_type())?;
				let index = Value::new(ExpressionKind::Local(slot), item.value_type(), span);
				statements.push(initialize(self, body, slot, item, None).0);
				pool.clone().indexed(None, index, ty, span)
			}
			Some(field) => {
				let Type::Object(entry) = item.value_type() else {
					unreachable!("the entry of a map")
				};
				let ty = self.types.fields(entry)[field].value_type;
				item.field(field, ty)
			}
			None => item,
		};
		// A full chain ends before it reads another item, or runs a function for it.
		let integer = Type::Integer(self.integer());
		for stage in &stages.stages {
			if stage.kind == StepKind::FirstValues {
				let remaining = Value::new(ExpressionKind::Local(stage.local), integer, stage.span);
				let zero = Value::integer(0.into(), integer, stage.span);
				let operators = &[ComparisonOperator::LessOrEqual];
				let is_full = self.compared(vec![remaining, zero], operators, stage.span)?;
				statements.push(is_full.leads_to(Statement::Break(None)));
			}
		}
		for stage in &stages.stages {
			let span = stage.span;
			if stage.kind == StepKind::FirstValues {
				let kind = ExpressionKind::Arithmetic {
					operator: ArithmeticOperator::Subtract,
					left: Box::new(
						Value::new(ExpressionKind::Local(stage.local), integer, span).expression,
					),
					right: Box::new(Value::integer(1.into(), integer, span).expression),
					overflow: Overflow::Impossible,
				};
				statements.push(Statement::Assign {
					local: stage.local,
					path: Vec::new(),
					value: Value::new(kind, integer, span).expression,
				});
				continue;
			}
			let function = self.local_value(body, stage.local, span)?;
			let arguments = self.with_slots(&function, vec![item.clone()]);
			let call = function.invoke_callback(arguments, stage.count, stage.result, span);
			if stage.kind == StepKind::Map {
				let local = body.temporary(span, stage.result)?;
				statements.push(initialize(self, body, local, call, None).0);
				item = self.local_value(body, local, span)?;
			} else {
				let kind = ExpressionKind::Not(Box::new(call.expression));
				let is_left = Value::new(kind, Type::Boolean, span);
				statements.push(is_left.leads_to(Statement::Continue));
			}
		}
		Some((statements, item))
	}

	fn collect_chain(
		&mut self,
		body: &mut Body<'tree>,
		chain: Chain,
		span: SourceSpan,
	) -> Option<Value> {
		self.inferred_type(chain.source.value_type(), chain.source.span())?;
		self.reading_chain(
			body,
			chain,
			(true, true),
			span,
			|checker, body, source, stages| {
				checker.run_stages(body, &source, stages, span)?;
				let array = checker.types.array(stages.item);
				let empty = Value::new(ExpressionKind::Array(Vec::new()), array, span);
				checker.fold_collection(body, source, empty, |checker, body, _, output, item, _| {
					let (mut statements, item) = checker.staged(body, stages, item)?;
					let item = stages.kept(checker, item);
					let push = Change::Push.call(vec![output, item], Type::Void, span);
					statements.push(push.into_statement().0);
					Some(Block {
						statements,
						result: None,
					})
				})
			},
		)
	}
}

impl Stages {
	/// The item as the result keeps it: a made one moves.
	pub fn kept(&self, checker: &Checker, item: Value) -> Value {
		match self.is_made {
			true => item,
			false => item.stored_item(&checker.types),
		}
	}
}

impl Value {
	/// `if self { statement }`
	fn leads_to(self, statement: Statement) -> Statement {
		let span = self.span();
		let kind = ExpressionKind::If {
			condition: Box::new(self.expression),
			then_block: Block {
				statements: vec![statement],
				result: None,
			},
			else_block: None,
		};
		Statement::Expression(Value::new(kind, Type::Void, span).expression)
	}
}
