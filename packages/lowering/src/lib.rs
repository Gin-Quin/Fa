//! The lowering of Fa: from the checked program to the intermediate representation.
//! `design/lowering.md` specifies it.

use std::collections::HashMap;
use std::mem;

use fa_checker::checked::{
	self, ArithmeticOperator, ComparisonOperator, Expression, ExpressionKind, ObjectPart, Target,
	TemplatePart, Type,
};
use fa_checker::{SourceMap, SourceSpan};
use fa_ir::{
	BinaryOperator, Block, Call, Callee, Constant, Field, FieldOrigin, FloatFunction, Function,
	FunctionId, Label, Local, LocalId, Location, Operand, Overflow, PathStep, Place, Program,
	Range, Statement, UnaryOperator, Value,
};

mod order;
mod ranges;

/// Lowers a checked program. `file` is the name written in the IR and in the messages of the
/// runtime checks; `source_map` gives the line and the column of a span.
pub fn lower(program: &checked::Program, file: &str, source_map: &SourceMap) -> Program {
	lower_with_overflow_checks(program, file, source_map, true)
}

/// Choose how to execute arithmetic whose result may leave its destination.
pub fn lower_with_overflow_checks(
	program: &checked::Program,
	file: &str,
	source_map: &SourceMap,
	overflow_checks: bool,
) -> Program {
	let context = Context {
		overflow_checks,
		target: program.target,
		types: &program.types,
		source_map,
		file,
	};
	let mut functions = Vec::new();
	for function in &program.functions {
		functions.push(context.function(
			&function.name,
			source_map.file_position(file, function.span.start).0,
			function.parameter_count,
			function.result,
			&function.body,
			false,
		));
	}
	let mut tests = Vec::new();
	for (index, test) in program.tests.iter().enumerate() {
		let mode = match test.mode {
			checked::TestMode::Run => fa_ir::TestMode::Run,
			checked::TestMode::Skip => fa_ir::TestMode::Skip,
			checked::TestMode::Only => fa_ir::TestMode::Only,
		};
		tests.push(fa_ir::Test {
			name: test.name.clone(),
			mode,
			location: context.location(test.span),
			function: FunctionId(functions.len() as u32),
		});
		functions.push(context.function(
			&format!("%test{index}"),
			file,
			0,
			Type::Void,
			&test.body,
			true,
		));
	}
	let entry = FunctionId(functions.len() as u32);
	let result = program
		.entry
		.block
		.result
		.as_ref()
		.map_or(Type::Void, |expression| expression.value_type);
	functions.push(context.function("%entry", file, 0, result, &program.entry, true));
	Program {
		functions,
		entry,
		tests,
	}
}

struct Context<'source> {
	overflow_checks: bool,
	target: Target,
	types: &'source checked::Types,
	source_map: &'source SourceMap,
	file: &'source str,
}

impl Context<'_> {
	/// The first character of the span, its line and its column counted from 1.
	fn location(&self, span: SourceSpan) -> Location {
		let (file, line, column) = self.source_map.file_position(self.file, span.start);
		Location {
			file: (file != self.file).then(|| file.into()),
			line: (line + 1) as u32,
			column: (column + 1) as u32,
		}
	}

	fn function(
		&self,
		name: &str,
		file: &str,
		parameter_count: usize,
		result: Type,
		body: &checked::Body,
		root: bool,
	) -> Function {
		let mut builder = Builder {
			context: &Context { file, ..*self },
			source: &body.locals,
			names: HashMap::new(),
			locals: Vec::new(),
			bindings: HashMap::new(),
			direct: HashMap::new(),
			empty_item: fa_ir::Type::None,
			temporary_count: 0,
			label_count: 0,
			enclosing: Enclosing {
				label: Label(0),
				counter: None,
				result: None,
			},
			block: Block::default(),
		};
		for (index, local) in body.locals.iter().enumerate() {
			if local.is_capture {
				builder.parameter(checked::LocalId(index as u32));
			}
		}
		for index in 0..parameter_count {
			builder.parameter(checked::LocalId(index as u32));
		}
		let parameter_count = builder.locals.len();
		for parameter in &mut builder.locals {
			parameter.ownership = fa_ir::Ownership::Borrowed;
		}
		for &(local, function) in &body.modules {
			let initializer = FunctionId(function.0);
			let name = builder.named(local);
			let local = builder.local(name, body.locals[local.0 as usize].value_type);
			let value = if root {
				Value::Call(Call {
					callee: Callee::Function(initializer),
					arguments: vec![],
				})
			} else {
				Value::Module(initializer)
			};
			builder.emit(Statement::Declare {
				local,
				value: Some(value),
			});
			if root {
				builder.emit(Statement::Expose { local, initializer });
			}
		}
		builder.statements(&body.block, None);
		Function {
			name: name.to_owned(),
			file: file.to_owned(),
			parameter_count,
			result: builder.value_type(result),
			errors: body
				.errors
				.has_values()
				.then(|| builder.value_type(body.errors)),
			locals: builder.locals,
			body: builder.block,
		}
	}
}

struct Builder<'source> {
	context: &'source Context<'source>,
	source: &'source [checked::Local],
	names: HashMap<&'source str, usize>,
	locals: Vec<Local>,
	bindings: HashMap<checked::LocalId, Place>,
	/// A nonescaping local function takes these current locals at each use.
	direct: HashMap<checked::LocalId, (FunctionId, Vec<checked::LocalId>)>,
	/// Representation of an uninhabited item in the current expression.
	empty_item: fa_ir::Type,
	temporary_count: usize,
	label_count: u32,
	enclosing: Enclosing,
	block: Block,
}

/// The loop that a `break` leaves and that a `continue` starts again.
#[derive(Clone)]
struct Enclosing {
	label: Label,
	/// The counter of a `for`, which a `continue` advances first.
	counter: Option<Counter>,
	/// The value of a `loop` used as a value, which a `break` assigns before leaving.
	result: Option<LocalId>,
}

/// The counter of a `for` and the end of its range, read once before the loop.
#[derive(Clone)]
struct Counter {
	local: LocalId,
	limit: ranges::Limit,
	code_point: Option<checked::LocalId>,
	span: SourceSpan,
}

/// A value read can keep an earlier copy. A borrow or write must keep
/// the original owner, saving earlier indices before a later step writes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Projection {
	Read,
	Place,
	SaveIndices,
}

enum Destination {
	Operand,
	Temporary,
	Declare(checked::LocalId, String),
	Assign(Place),
}

impl Destination {
	/// Even an operand needs a place when its store gives the value its type or holds it
	/// across a branch.
	fn stored(self) -> Self {
		match self {
			Self::Operand => Self::Temporary,
			other => other,
		}
	}
}

impl Builder<'_> {
	/// `Never` can occur in an empty array, a parameter with no possible
	/// argument, or an uninhabited field. These positions have no data.
	/// A function result keeps `Never` to describe its control flow.
	fn storage_type(&self, ty: Type) -> fa_ir::Type {
		match ty {
			Type::Never => fa_ir::Type::None,
			_ => self.value_type(ty),
		}
	}

	fn value_type(&self, value_type: Type) -> fa_ir::Type {
		match value_type {
			Type::Integer(integer) => {
				let (minimum, maximum) = integer.range();
				fa_ir::Type::Integer(Range {
					minimum,
					maximum,
					wide: integer.base.is_wide(),
				})
			}
			Type::Fields(id) => fa_ir::Type::Fields(self.context.types.flags(id).to_vec()),
			Type::Enumeration(id) => fa_ir::Type::Enumeration(
				self.context
					.types
					.enumeration(id)
					.members
					.iter()
					.map(|member| fa_ir::Member {
						name: member.name.clone(),
						value: member.value,
					})
					.collect(),
			),
			Type::Tagged(id) => {
				let member = self.context.types.tagged(id);
				let tag = member.ir_tag();
				fa_ir::Type::Tagged(
					if let Some(literal) = member.literal()
						&& !member.is_error
					{
						fa_ir::Tagged::transparent(tag, self.value_type(literal.value_type))
					} else {
						fa_ir::Tagged::new(tag, member.data().map(|data| self.storage_type(data)))
					},
				)
			}
			Type::Float | Type::FloatLiteral(_) => fa_ir::Type::Float64,
			Type::BigInt => fa_ir::Type::BigInt,
			Type::Float32 => fa_ir::Type::Float32,
			Type::Percentage => fa_ir::Type::Percentage,
			Type::Boolean | Type::BooleanLiteral(_) => fa_ir::Type::Boolean,
			Type::String | Type::Literal(_) => fa_ir::Type::String,
			Type::None => fa_ir::Type::None,
			Type::Union(union) => {
				let distinguish_objects = self.context.types.has_object_choice(value_type);
				// Keep one hull per integer representation. The string
				// literals follow each other and all become one String.
				let integers = [false, true].into_iter().filter_map(|wide| {
					self.context
						.types
						.integer_storage(value_type, Some(wide))
						.map(Type::Integer)
				});
				let others = self
					.context
					.types
					.alternatives(union)
					.iter()
					.copied()
					.filter(|item| !matches!(item, Type::Integer(_)));
				let mut alternatives: Vec<_> = integers
					.chain(others)
					.map(|alternative| {
						let data = self.value_type(alternative);
						if distinguish_objects
							&& let Type::Object(id) = alternative
							&& !self.context.types.is_tuple(id)
						{
							fa_ir::Type::Tagged(fa_ir::Tagged::transparent(id.ir_tag(), data))
						} else {
							data
						}
					})
					.collect();
				alternatives.dedup();
				fa_ir::Type::union(alternatives)
			}
			Type::Table(id) => {
				let item = Box::new(self.storage_type(self.context.types.table_item(id)));
				if id.is_map() {
					fa_ir::Type::Map(item)
				} else {
					fa_ir::Type::Set(item)
				}
			}
			Type::Function(id) => {
				let signature = self.context.types.function(id);
				fa_ir::Type::Function(Box::new(fa_ir::FunctionType {
					parameters: signature
						.parameters
						.iter()
						.map(|&parameter| fa_ir::Parameter {
							ownership: fa_ir::Ownership::Borrowed,
							value_type: self.storage_type(parameter),
						})
						.collect(),
					result: self.value_type(signature.result),
					errors: signature
						.errors
						.has_values()
						.then(|| self.value_type(signature.errors)),
				}))
			}
			Type::Array(id) if id.is_bytes() => fa_ir::Type::Bytes,
			Type::Array(id) => {
				let item = match self.context.types.item_type(id) {
					Type::Never => self.empty_item.clone(),
					item => self.value_type(item),
				};
				fa_ir::Type::Array(Box::new(item))
			}
			Type::Object(object) => {
				let fields = self.context.types.fields(object).iter();
				fa_ir::Type::Record(
					fields
						.map(|field| Field {
							name: field.name.clone(),
							value_type: self.storage_type(field.value_type),
						})
						.collect(),
				)
			}
			Type::Void => fa_ir::Type::Void,
			Type::Never => fa_ir::Type::Never,
		}
	}

	fn binding(&self, local: checked::LocalId) -> Place {
		self.bindings[&local].clone()
	}

	fn named(&mut self, local: checked::LocalId) -> Destination {
		let name = self.source[local.0 as usize].name.as_str();
		if name.is_empty() {
			return Destination::Declare(local, self.temporary_name());
		}
		let count = self.names.entry(name).or_default();
		let unique = match *count {
			0 => name.to_owned(),
			number => format!("{name}.{number}"),
		};
		*count += 1;
		Destination::Declare(local, unique)
	}

	/// A function or handler receives this local from its caller.
	fn parameter(&mut self, local: checked::LocalId) -> LocalId {
		let destination = self.named(local);
		self.local(destination, self.source[local.0 as usize].value_type)
	}

	fn temporary_name(&mut self) -> String {
		let name = format!("%{}", self.temporary_count);
		self.temporary_count += 1;
		name
	}

	// Only emitted declarations get a local. Dead declarations can still have checked identifiers.
	// A declared local has the type of its declaration, which may be wider than its value.
	fn local(&mut self, destination: Destination, value_type: Type) -> LocalId {
		let local = LocalId(self.locals.len() as u32);
		let (name, value_type) = match destination {
			Destination::Declare(source, name) => {
				self.bindings.insert(source, local.into());
				(name, self.source[source.0 as usize].value_type)
			}
			_ => (self.temporary_name(), value_type),
		};
		let value_type = self.storage_type(value_type);
		self.locals.push(Local {
			name,
			ownership: fa_ir::Ownership::Owned,
			value_type,
		});
		local
	}

	fn emit(&mut self, statement: Statement) {
		self.block.statements.push(statement);
	}

	fn nested(&mut self, build: impl FnOnce(&mut Self)) -> Block {
		let outer = mem::take(&mut self.block);
		build(self);
		mem::replace(&mut self.block, outer)
	}

	fn write(&mut self, destination: Destination, value_type: Type, value: Value) -> Operand {
		if self.needs_temporary(&destination, value_type, &value) {
			let result = self.write(Destination::Temporary, value_type, value);
			return self.write(destination, value_type, Value::Use(result));
		}
		let place = match (destination, value) {
			(Destination::Operand, Value::Use(operand)) => return operand,
			(Destination::Assign(place), value) => {
				self.emit(Statement::Assign {
					place: place.clone(),
					value,
				});
				place
			}
			(destination, value) => {
				let local = self.local(destination, value_type);
				self.emit(Statement::Declare {
					local,
					value: Some(value),
				});
				local.into()
			}
		};
		Operand::Place(place)
	}

	/// Integer arithmetic needs an integer destination for its range check, and a float operation
	/// a destination of its own float type, which says where it rounds. A record constructor
	/// needs its own fields in order before a store can select them by name.
	fn needs_temporary(&self, destination: &Destination, value_type: Type, value: &Value) -> bool {
		let arithmetic =
			matches!(value, Value::Binary { .. } | Value::Unary { .. }) && value_type.is_number();
		let conversion = match (value_type, value) {
			(Type::Integer(integer), Value::Use(operand)) => {
				let source = match operand {
					Operand::Constant(constant) => &constant.value_type(),
					Operand::Place(place)
					| Operand::Copy(place)
					| Operand::Move(place)
					| Operand::Borrow(place) => self.place_type(place),
				};
				source.both_integer_kinds()
					|| source
						.integer_range()
						.is_some_and(|range| range.wide != integer.base.is_wide())
			}
			_ => false,
		};
		let byte_array = matches!(
			value,
			Value::Unary {
				operator: UnaryOperator::BytesToArray,
				..
			}
		);
		let flags = matches!(value_type, Type::Fields(_))
			&& matches!(value, Value::Use(Operand::Constant(_)));
		if !conversion
			&& !arithmetic
			&& !byte_array
			&& !flags
			&& !matches!(value, Value::Record(_) | Value::Array(_))
		{
			return false;
		}
		let target = match destination {
			Destination::Declare(source, _) => {
				&self.value_type(self.source[source.0 as usize].value_type)
			}
			Destination::Assign(place) => self.place_type(place),
			_ => return false,
		};
		if matches!(value, Value::Array(_)) {
			return target.sequence().is_none();
		}
		if conversion || flags {
			// A dual numeric destination preserves the incoming kind, so
			// the conversion must first acquire a place of its own.
			target.both_numeric_kinds()
		} else if value_type.is_float() {
			target.float() != Some(&self.value_type(value_type))
		} else if matches!(
			value,
			Value::Unary {
				operator: UnaryOperator::BitNot,
				..
			} | Value::Binary {
				operator: BinaryOperator::BitAnd
					| BinaryOperator::BitOr
					| BinaryOperator::BitXor
					| BinaryOperator::ShiftLeft
					| BinaryOperator::ShiftRight,
				..
			}
		) {
			// Widening the store cannot change the width of the operation.
			target != &self.value_type(value_type)
		} else if byte_array {
			target != &self.value_type(value_type)
		} else if arithmetic {
			// A method computes against its receiver's bounds, even if a
			// later assignment stores its result in a wider destination.
			matches!(target, fa_ir::Type::Union(_)) || *target != self.value_type(value_type)
		} else {
			let literal = self.value_type(value_type);
			target.record().map(|record| record.fields)
				!= literal.record().map(|record| record.fields)
		}
	}

	/// The type of a place: the type of its local, then of each field it selects.
	fn place_type(&self, place: &Place) -> &fa_ir::Type {
		let local = &self.locals[place.local.0 as usize].value_type;
		place.path.iter().fold(local, |current, step| {
			step.resolve(current)
				.map_or(current, |(_, selected)| selected)
		})
	}

	/// The statements of a block, then its result: written to `destination`, or returned by the
	/// function when there is none.
	fn statements(
		&mut self,
		block: &checked::Block,
		destination: Option<Destination>,
	) -> Option<Operand> {
		self.leading_statements(block);
		let result = block.result.as_ref()?;
		match destination {
			Some(destination) => Some(self.expression(result, destination)),
			None => {
				self.return_value(Some(result));
				None
			}
		}
	}

	fn leading_statements(&mut self, block: &checked::Block) {
		for statement in &block.statements {
			if let checked::Statement::Declare { local, value } = statement
				&& let Some(place) = self.bound_place(block, *local, value)
			{
				self.bindings.insert(*local, place);
			} else {
				self.statement(statement);
			}
		}
	}

	/// A loop binding always names the indexed place, including through a
	/// narrowed array. A branch binding instead saves a copy before a write.
	fn bound_place(
		&mut self,
		block: &checked::Block,
		local: checked::LocalId,
		value: &Expression,
	) -> Option<Place> {
		let binding = &self.source[local.0 as usize];
		if binding.item_of.is_some() {
			return Some(self.project(value, Projection::Place));
		}
		if binding.is_binding
			&& !order::depends_on(value, &|subject| {
				order::block_writes(block, &self.same_root(subject))
			}) {
			let place = self.place(value);
			// A scalar operation needs its narrowed operand type. Keep a union
			// place for record access, as for an ordinary narrowed read.
			if matches!(value.value_type, Type::Object(_) | Type::Tagged(_))
				|| self.place_type(&place) == &self.value_type(value.value_type)
			{
				return Some(place);
			}
		}
		None
	}

	/// The checked position is already normalized. A miss is -1, so a
	/// guard can describe presence without reading the item or its value.
	fn reference(&mut self, value: &Expression) -> (Place, Option<Operand>) {
		let place = self.project(value, Projection::Place);
		let guard = if value.guarded_receiver().is_some() {
			let index = place.indices().last().expect("lookup position").clone();
			Some(self.write(
				Destination::Temporary,
				Type::Boolean,
				binary(
					BinaryOperator::GreaterOrEqual,
					index,
					Operand::Constant(Constant::Integer(0.into())),
				),
			))
		} else {
			None
		};
		(place, guard)
	}

	fn statement(&mut self, statement: &checked::Statement) {
		use checked::Statement::*;
		match statement {
			Reuse { local, value } => {
				let local = self.binding(*local).local;
				if matches!(value.kind, ExpressionKind::None) {
					self.emit(Statement::ClearReference(local));
				} else {
					let (place, guard) = self.reference(value);
					self.emit(Statement::Reborrow {
						local,
						place,
						guard,
					});
				}
			}
			Borrow { local, value } => {
				let (place, guard) = self.reference(value);
				let name = self.named(*local);
				let local = self.local(name, value.value_type);
				self.locals[local.index()].ownership = fa_ir::Ownership::Borrowed;
				self.emit(Statement::Borrow {
					local,
					place,
					guard,
				});
			}
			Declare { local, value } => {
				if self.source[local.0 as usize].direct_function
					&& let ExpressionKind::Closure(function, captures) = &value.kind
				{
					let captures = captures
						.iter()
						.map(|operand| {
							let ExpressionKind::Local(source) = operand.kind else {
								unreachable!("a local declaration captures only locals")
							};
							source
						})
						.collect();
					self.direct
						.insert(*local, (FunctionId(function.0), captures));
					return;
				}
				let destination = self.named(*local);
				self.expression(value, destination);
			}
			Assign { local, path, value } => {
				let place = self.path(self.binding(*local), path);
				self.expression(value, Destination::Assign(place));
			}
			Expression(expression) => {
				self.evaluate(expression);
			}
			While {
				binding,
				condition,
				body,
			} => self.repetition(Some((condition, *binding)), body, None),
			For {
				local,
				code_point,
				range,
				body,
				body_completes,
			} => self.for_range(*local, *code_point, range, body, *body_completes),
			Break(value) => {
				match (value, self.enclosing.result) {
					(Some(value), Some(result)) => {
						self.expression(value, Destination::Assign(result.into()));
					}
					(Some(value), None) => {
						self.evaluate(value);
					}
					(None, _) => {}
				}
				self.emit(Statement::Break(self.enclosing.label));
			}
			Continue => {
				let Enclosing { label, counter, .. } = self.enclosing.clone();
				if let Some(counter) = &counter {
					self.advance(label, counter);
				}
				self.emit(Statement::Continue(label));
			}
			Return(value) => self.return_value(value.as_ref()),
			Assert {
				condition,
				text,
				span,
			} => self.assertion(condition, text, self.context.location(*span)),
		}
	}

	fn return_value(&mut self, expression: Option<&Expression>) {
		let value = expression.and_then(|expression| self.evaluate(expression));
		self.emit(Statement::Return(value));
	}

	fn labeled_loop(&mut self, build: impl FnOnce(&mut Self, Label)) {
		let label = Label(self.label_count);
		self.label_count += 1;
		let body = self.nested(|builder| build(builder, label));
		self.emit(Statement::Loop { label, body });
	}

	// A jump in a condition or a bound belongs to the surrounding loop.
	fn loop_body(&mut self, enclosing: Enclosing, body: &checked::Block) {
		let outer = mem::replace(&mut self.enclosing, enclosing);
		self.statements(body, None);
		self.enclosing = outer;
	}

	fn leave_unless(&mut self, label: Label, test: Operand) {
		let leave = self.invert(test);
		self.when(leave, |builder| builder.emit(Statement::Break(label)));
	}

	fn repetition(
		&mut self,
		condition: Option<(&Expression, Option<checked::LocalId>)>,
		body: &checked::Block,
		result: Option<LocalId>,
	) {
		self.labeled_loop(|builder, label| {
			if let Some((condition, binding)) = condition {
				let value = builder.operand(condition);
				if let Some(local) = binding {
					let absent = binary(
						BinaryOperator::Equal,
						value.clone(),
						Operand::Constant(Constant::None),
					);
					let absent = builder.write(Destination::Temporary, Type::Boolean, absent);
					builder.when(absent, |builder| builder.emit(Statement::Break(label)));
					let destination = builder.named(local);
					builder.write(
						destination,
						builder.source[local.0 as usize].value_type,
						Value::Use(value),
					);
				} else {
					builder.leave_unless(label, value);
				}
			}
			let counter = None;
			let enclosing = Enclosing {
				label,
				counter,
				result,
			};
			builder.loop_body(enclosing, body);
		});
	}

	fn when(&mut self, condition: Operand, build: impl FnOnce(&mut Self)) {
		let then_block = self.nested(build);
		self.emit(Statement::If {
			condition,
			then_block,
			else_block: Block::default(),
		});
	}

	fn branch(&mut self, block: &checked::Block, result: Option<LocalId>) -> Block {
		self.nested(|builder| {
			builder.statements(block, result.map(|local| Destination::Assign(local.into())));
		})
	}

	fn conditional(
		&mut self,
		condition: Operand,
		consequent: &checked::Block,
		alternative: Option<&checked::Block>,
		result: Option<LocalId>,
	) {
		let then_block = self.branch(consequent, result);
		let else_block = match alternative {
			Some(block) => self.branch(block, result),
			None => Block::default(),
		};
		self.emit(Statement::If {
			condition,
			then_block,
			else_block,
		});
	}

	fn catch(
		&mut self,
		body: &checked::Block,
		error: checked::LocalId,
		handler: &checked::Block,
		result: Option<LocalId>,
	) {
		let body = self.branch(body, result);
		let error = self.parameter(error);
		let handler = self.branch(handler, result);
		self.emit(Statement::Catch {
			body,
			error,
			handler,
		});
	}

	fn evaluate(&mut self, expression: &Expression) -> Option<Operand> {
		if expression.value_type.has_values() {
			return Some(self.operand(expression));
		}
		match &expression.kind {
			ExpressionKind::IndirectCall { callee, arguments } => {
				let call = self.indirect_call(callee, arguments);
				self.emit(Statement::Call(call));
			}
			ExpressionKind::Call { callee, arguments } => {
				let call = self.call(*callee, arguments);
				self.emit(Statement::Call(call));
			}
			ExpressionKind::If {
				condition,
				then_block,
				else_block,
			} => {
				let condition = self.operand(condition);
				self.conditional(condition, then_block, else_block.as_ref(), None);
			}
			ExpressionKind::Catch {
				body,
				error,
				handler,
			} => self.catch(body, *error, handler, None),
			ExpressionKind::Do(block) => {
				self.statements(block, None);
			}
			ExpressionKind::Loop { body } => self.repetition(None, body, None),
			ExpressionKind::Throw(error) => {
				let error = self.operand(error);
				self.emit(Statement::Throw(error));
			}
			_ if expression.value_type == Type::Never => {
				// A read still evaluates the receiver and any index checks.
				// A successful read of an uninhabited place is impossible.
				self.operand(expression);
				self.emit(Statement::Stop {
					reason: "A place of type Never was read".into(),
					location: self.context.location(expression.span),
				});
			}
			_ => {}
		}
		None
	}

	fn operand(&mut self, expression: &Expression) -> Operand {
		self.expression(expression, Destination::Operand)
	}

	fn before<'later>(
		&mut self,
		first: &Expression,
		later: impl IntoIterator<Item = &'later Expression> + Clone,
	) -> Operand {
		if let ExpressionKind::Template(parts) = &first.kind
			&& let [TemplatePart::Expression(part)] = parts.as_slice()
			&& self.value_type(part.value_type) == fa_ir::Type::String
		{
			return self.before(part, later);
		}
		self.preserve(first, |local| {
			later
				.clone()
				.into_iter()
				.any(|next| order::writes(next, local))
		})
	}

	/// A write through an item can change a read of its array and vice versa.
	fn same_root(&self, local: checked::LocalId) -> impl Fn(checked::LocalId) -> bool + '_ {
		let root = |id: checked::LocalId| self.source[id.0 as usize].item_of.unwrap_or(id);
		move |other| root(local) == root(other)
	}

	fn preserve(
		&mut self,
		expression: &Expression,
		written: impl Fn(&dyn Fn(checked::LocalId) -> bool) -> bool,
	) -> Operand {
		if order::depends_on(expression, &|local| written(&self.same_root(local))) {
			return self.expression(expression, Destination::Temporary);
		}
		self.operand(expression)
	}

	/// An empty array has no item to convert. Use the item type of the accepting
	/// array throughout this operand, including any temporary that holds it.
	fn with_item_type<R>(
		&mut self,
		mut given: Type,
		expected: &fa_ir::Type,
		lower: impl FnOnce(&mut Self) -> R,
	) -> R {
		let mut target = expected;
		while let Some(source_item) = self.context.types.array_item(given) {
			let Some((_, item)) = target.array() else {
				break;
			};
			if source_item == Type::Never {
				let previous = mem::replace(&mut self.empty_item, item.clone());
				let result = lower(self);
				self.empty_item = previous;
				return result;
			}
			given = source_item;
			target = item;
		}
		lower(self)
	}

	fn expression(&mut self, expression: &Expression, destination: Destination) -> Operand {
		let given = expression.value_type;
		if self.context.types.needs_item_type(given) {
			if let Destination::Assign(place) = &destination {
				let target = self.place_type(place).clone();
				return self.with_item_type(given, &target, |builder| {
					builder.assign_expression(expression, destination)
				});
			}
			return self.assign_expression(expression, destination);
		}
		// An independent expression cannot inherit the surrounding array's item type.
		let previous = mem::replace(&mut self.empty_item, fa_ir::Type::None);
		let result = self.assign_expression(expression, destination);
		self.empty_item = previous;
		result
	}

	fn assign_expression(&mut self, expression: &Expression, destination: Destination) -> Operand {
		// A later step of the expression can still read the old value.
		if matches!(destination, Destination::Assign(_)) && multiple_writes(&expression.kind) {
			let operand = self.lower_expression(expression, Destination::Operand);
			return self.write(destination, expression.value_type, Value::Use(operand));
		}
		self.lower_expression(expression, destination)
	}

	fn lower_expression(&mut self, expression: &Expression, destination: Destination) -> Operand {
		use ExpressionKind::*;
		let value = match &expression.kind {
			Arguments => Value::Arguments,
			Copy(source) => {
				let operand = match self.operand(source) {
					Operand::Place(place) => Operand::Copy(place),
					literal => literal,
				};
				return self.write(
					destination.stored(),
					expression.value_type,
					Value::Use(operand),
				);
			}
			Integer(number) => Value::Use(Operand::Constant(Constant::Integer(*number))),
			Capacity(receiver, capacity) => {
				self.evaluate(receiver);
				Value::Use(Operand::Constant(Constant::Integer((*capacity).into())))
			}
			Flags(bits) => {
				// A flag literal is an integer constant. Its destination gives it the
				// flag paths and the representation, even when used as an operand.
				let value = Value::Use(Operand::Constant(Constant::Integer((*bits).into())));
				return self.write(destination.stored(), expression.value_type, value);
			}
			FlagsOperation {
				operator,
				left,
				right,
			} => binary(
				match operator {
					checked::FlagOperator::Union => BinaryOperator::FlagUnion,
					checked::FlagOperator::Difference => BinaryOperator::FlagDifference,
					checked::FlagOperator::Subset => BinaryOperator::FlagSubset,
				},
				self.before(left, [right.as_ref()]),
				self.operand(right),
			),
			BigInt(number) => Value::Use(Operand::Constant(Constant::BigInt(number.clone()))),
			ParseInteger(operand) => unary(UnaryOperator::ParseInteger, self.operand(operand)),
			ParseFloat(operand) => unary(UnaryOperator::ParseFloat, self.operand(operand)),
			ToBigInt(operand) => unary(UnaryOperator::ToBigInt, self.operand(operand)),
			Float(bits) => Value::Use(Operand::Constant(Constant::Float64(fa_ir::Float64::new(
				f64::from_bits(*bits),
			)))),
			ToInteger(operand) => {
				return self.integer_conversion(operand, destination, expression.value_type);
			}
			Boolean(boolean) => Value::Use(Operand::Constant(Constant::Boolean(*boolean))),
			String(text) => string(text),
			None => Value::Use(Operand::Constant(Constant::None)),
			Local(local) if self.direct.contains_key(local) => {
				let value = self.current_function(*local);
				return self.write(destination, expression.value_type, Value::Use(value));
			}
			Local(local) => {
				return self.read(self.binding(*local), expression.value_type, destination);
			}
			InRange { item, range } => self.in_range(item, range),
			KeyIndex {
				table,
				key,
				key_first,
			} => {
				let (table, key) = if *key_first {
					let key = self.before(key, [table.as_ref()]);
					(self.operand(table), key)
				} else {
					(self.before(table, [key.as_ref()]), self.operand(key))
				};
				binary(BinaryOperator::KeyIndex, table, key)
			}
			InArray { item, array } => {
				let ty = item.value_type;
				let item = self.before(item, [array.as_ref()]);
				let item = self.numeric_comparison(
					item,
					ty,
					self.context.types.array_item(array.value_type).unwrap(),
				);
				let receiver = self.operand(array);
				self.in_array(array, receiver, item, expression.value_type)
			}
			FindInArray { array, item } => {
				let receiver = self.before(array, [item.as_ref()]);
				let ty = item.value_type;
				let item = self.operand(item);
				let item = self.numeric_comparison(
					item,
					ty,
					self.context.types.array_item(array.value_type).unwrap(),
				);
				self.in_array(array, receiver, item, expression.value_type)
			}
			Slice(operands) => self.slice(operands),
			Transform(operation, operands) => Value::Transform(
				string_operation(*operation),
				self.operands(operands, false, Option::None),
			),
			ReadString {
				text,
				index,
				operation,
			} => binary(
				match operation {
					checked::StringRead::Unit => BinaryOperator::UnitAt,
					checked::StringRead::CodeUnit => BinaryOperator::CodeUnitAt,
					checked::StringRead::CodePoint => BinaryOperator::CodePointAt,
				},
				self.before(text, [index.as_ref()]),
				self.operand(index),
			),
			SearchString {
				text,
				search,
				operation,
			} => binary(
				match operation {
					checked::StringSearch::Includes => BinaryOperator::Includes,
					checked::StringSearch::StartsWith => BinaryOperator::StartsWith,
					checked::StringSearch::EndsWith => BinaryOperator::EndsWith,
					checked::StringSearch::IndexOf => BinaryOperator::IndexOf,
					checked::StringSearch::LastIndexOf => BinaryOperator::LastIndexOf,
				},
				self.before(text, [search.as_ref()]),
				self.operand(search),
			),
			Is { local, alternative } => {
				let place = self.binding(*local);
				let member = self
					.object_tag(&place, *alternative)
					.map(|record| record.value_type.clone())
					.unwrap_or_else(|| self.value_type(*alternative));
				Value::Is(Operand::Place(place), member)
			}
			Bits {
				receiver,
				operator,
				argument,
			} => self.bits(expression, receiver, *operator, argument.as_deref()),
			Negate { operand, overflow } => Value::Unary {
				operator: UnaryOperator::Negate,
				operand: self.operand(operand),
				overflow: self.overflow(*overflow, expression),
			},
			Arithmetic {
				operator,
				left,
				right,
				overflow,
			} => self.arithmetic(*operator, left, right, self.overflow(*overflow, expression)),
			FloatExtremum {
				maximum,
				left,
				right,
			} => binary(
				if *maximum {
					BinaryOperator::Maximum
				} else {
					BinaryOperator::Minimum
				},
				self.before(left, [right.as_ref()]),
				self.operand(right),
			),
			Concatenate { left, right } => binary(
				BinaryOperator::Concatenate,
				self.before(left, [right.as_ref()]),
				self.operand(right),
			),
			Tag(id, data) => Value::Tag(
				self.context.types.tagged(*id).ir_tag(),
				data.as_ref().map(|value| self.operand(value)),
			),
			ObjectAlternative(id, data) => Value::Tag(id.ir_tag(), Some(self.operand(data))),
			Object(fields) => self.record(fields),
			Array(items) => Value::Array(self.operands(
				items,
				false,
				match expression.value_type {
					Type::Table(id) => Some(self.context.types.table_item(id)),
					ty => self.context.types.array_item(ty),
				},
			)),
			FilledBytes(values) => {
				let [length, byte] = values.as_ref();
				binary(
					BinaryOperator::FilledBytes,
					self.before(length, [byte]),
					self.operand(byte),
				)
			}
			EncodeUtf8(operand)
			| DecodeUtf8(operand)
			| DecodeUtf8Lossy(operand)
			| ToBytes(operand)
			| BytesToArray(operand)
			| FlagNames(operand)
			| ToFloat(operand)
			| ToPercentage(operand)
			| Not(operand)
			| Length(operand)
			| FloatFunction { operand, .. } => {
				unary(unary_operator(&expression.kind), self.operand(operand))
			}
			Field { .. } | SharedField { .. } | Index { .. } => {
				let place = self.place(expression);
				return self.read(place, expression.value_type, destination);
			}
			Closure(id, captures) => Value::Closure(
				FunctionId(id.0),
				self.operands(captures, false, Option::None),
			),
			IndirectCall { callee, arguments } => {
				Value::Call(self.indirect_call(callee, arguments))
			}
			Call { callee, arguments } => Value::Call(self.call(*callee, arguments)),
			Template(parts) => return self.template(parts, destination),
			Comparison { first, rest } => {
				let left = self.before(first, rest.iter().map(|(_, next)| next));
				return self.comparison(left, first.value_type, rest, destination);
			}
			And { left, right } => return self.logic(left, right, false, destination),
			Or { left, right } => return self.logic(left, right, true, destination),
			Fallback { left, right } => {
				return self.fallback(left, right, destination, expression.value_type);
			}
			If {
				condition,
				then_block,
				else_block,
			} => {
				let condition = self.operand(condition);
				let local = self.result(destination, expression.value_type);
				self.conditional(condition, then_block, else_block.as_ref(), Some(local));
				return Operand::Place(local.into());
			}
			Catch {
				body,
				error,
				handler,
			} => {
				let local = self.result(destination, expression.value_type);
				self.catch(body, *error, handler, Some(local));
				return Operand::Place(local.into());
			}
			Do(block) => return self.do_value(block, destination, expression.value_type),
			Loop { body } => {
				let local = self.result(destination, expression.value_type);
				self.repetition(Option::None, body, Some(local));
				return Operand::Place(local.into());
			}
			Throw(_) => unreachable!("a `throw` gives no value: `evaluate` writes it"),
		};
		self.write(destination, expression.value_type, value)
	}

	fn do_value(
		&mut self,
		block: &checked::Block,
		destination: Destination,
		value_type: Type,
	) -> Operand {
		let result = block
			.result
			.as_ref()
			.expect("a `do` with a value ends with its result");
		self.with_item_type(result.value_type, &self.value_type(value_type), |builder| {
			builder.statements(block, Some(destination)).unwrap()
		})
	}

	fn integer_conversion(
		&mut self,
		operand: &Expression,
		destination: Destination,
		value_type: Type,
	) -> Operand {
		let value = match operand.value_type {
			Type::Fields(_) => unary(UnaryOperator::FlagBits, self.operand(operand)),
			ty if ty.is_float() || ty == Type::BigInt => {
				unary(UnaryOperator::ToInteger, self.operand(operand))
			}
			_ => Value::Use(self.operand(operand)),
		};
		self.write(destination.stored(), value_type, value)
	}

	fn slice(&mut self, operands: &[Expression; 3]) -> Value {
		let [sequence, start, end] = operands;
		Value::Slice(Box::new([
			self.before(sequence, [start, end]),
			self.before(start, [end]),
			self.operand(end),
		]))
	}

	/// These methods explicitly select a machine word. The JavaScript Integer
	/// bound still applies after the 64-bit operation in an unchecked build.
	fn bits(
		&mut self,
		expression: &Expression,
		receiver: &Expression,
		operator: checked::BitOperator,
		argument: Option<&Expression>,
	) -> Value {
		use checked::BitOperator::*;
		let overflow = if self.context.target == Target::JavaScript
			&& expression.value_type
				== Type::Integer(checked::IntegerBase::Integer.whole(Target::JavaScript))
		{
			Overflow::Stop {
				type_name: "Integer".to_owned(),
				location: self.context.location(expression.span),
			}
		} else {
			Overflow::Impossible
		};
		let operator = match operator {
			Not => {
				return Value::Unary {
					operator: UnaryOperator::BitNot,
					operand: self.operand(receiver),
					overflow,
				};
			}
			And => BinaryOperator::BitAnd,
			Or => BinaryOperator::BitOr,
			Xor => BinaryOperator::BitXor,
			ShiftLeft => BinaryOperator::ShiftLeft,
			ShiftRight => BinaryOperator::ShiftRight,
		};
		let right = argument.expect("binary bit operation");
		Value::Binary {
			operator,
			left: self.before(receiver, [right]),
			right: self.operand(right),
			overflow,
		}
	}

	fn arithmetic(
		&mut self,
		operator: ArithmeticOperator,
		left: &Expression,
		right: &Expression,
		overflow: Overflow,
	) -> Value {
		Value::Binary {
			operator: match operator {
				ArithmeticOperator::Add => BinaryOperator::Add,
				ArithmeticOperator::Subtract => BinaryOperator::Subtract,
				ArithmeticOperator::Multiply => BinaryOperator::Multiply,
				ArithmeticOperator::Divide => BinaryOperator::Divide,
				ArithmeticOperator::FloorDivide => BinaryOperator::FloorDivide,
				ArithmeticOperator::FloorRemainder => BinaryOperator::FloorRemainder,
				ArithmeticOperator::Power => BinaryOperator::Power,
			},
			left: self.before(left, [right]),
			right: self.operand(right),
			overflow,
		}
	}

	/// A narrowed read used by an operation goes into a local of its type:
	/// the store that the interpreter verifies. An object is only compared or printed, which
	/// accept a union containing a record: it goes where it is expected as the place it is.
	fn read(&mut self, mut place: Place, value_type: Type, destination: Destination) -> Operand {
		self.object_data(&mut place, value_type);
		self.sequence_storage(&mut place, value_type);
		// An empty array gets its item type from the enclosing destination.
		let is_narrowed = !self.context.types.needs_item_type(value_type)
			&& self.place_type(&place) != &self.value_type(value_type);
		let read = Value::Use(Operand::Place(place));
		let destination = match destination {
			Destination::Operand
				if is_narrowed && !matches!(value_type, Type::Object(_) | Type::Tagged(_)) =>
			{
				Destination::Temporary
			}
			destination => destination,
		};
		self.write(destination, value_type, read)
	}

	/// `record(…)`: the values and the sources of the spreads in the written order, then each
	/// operand in the order of its field. A spread reads each field of its source in place.
	fn record(&mut self, parts: &[ObjectPart]) -> Value {
		let mut operands = Vec::with_capacity(parts.len());
		let mut remaining = parts;
		while let Some((part, rest)) = remaining.split_first() {
			let operand = self.before(part.evaluated(), rest.iter().map(ObjectPart::evaluated));
			match part {
				ObjectPart::Value(position, _) => {
					operands.push((*position, (operand, FieldOrigin::Written)))
				}
				ObjectPart::ConfigurationDefault(position, _) => {
					operands.push((*position, (operand, FieldOrigin::Default)))
				}
				ObjectPart::Spread {
					fields,
					preserve_defaults,
					..
				} => {
					let Operand::Place(source) = operand else {
						unreachable!("an object is never a constant")
					};
					let origin = if *preserve_defaults {
						FieldOrigin::Spread
					} else {
						FieldOrigin::Written
					};
					operands.extend(fields.iter().map(|(path, to)| {
						let field = Operand::Place(self.path(source.clone(), path));
						(*to, (field, origin))
					}));
				}
			}
			remaining = rest;
		}
		operands.sort_by_key(|(position, _)| *position);
		Value::Record(operands.into_iter().map(|(_, operand)| operand).collect())
	}

	fn path(&mut self, mut place: Place, path: &checked::FieldPath) -> Place {
		for step in path {
			match step {
				checked::PathStep::Field(object, field) => self.select(&mut place, *object, *field),
				checked::PathStep::Index(sequence, index) => {
					self.index(&mut place, *sequence, index, false)
				}
				checked::PathStep::Shared(field) => place.path.push(self.shared_field(field)),
			}
		}
		place
	}

	fn shared_field(&self, field: &checked::SharedField) -> PathStep {
		let tags = field
			.choices
			.iter()
			.map(|choice| match choice.member {
				Type::Object(id) => id.ir_tag(),
				Type::Tagged(id) => self.context.types.tagged(id).ir_tag(),
				_ => unreachable!("a shared field belongs to an object"),
			})
			.collect();
		PathStep::Shared {
			tags,
			name: field.name.clone(),
		}
	}

	/// The transparent tag exists only while several objects share a union.
	fn object_tag(&self, place: &Place, object: Type) -> Option<fa_ir::Record<'_>> {
		let Type::Object(id) = object else {
			return None;
		};
		self.place_type(place).tagged(&id.ir_tag())
	}

	/// A narrowed read projects the record in place. A write through it
	/// changes the selected alternative, including through a nested path.
	fn object_data(&self, place: &mut Place, object: Type) {
		if let Some(record) = self.object_tag(place, object) {
			place.push_field(record.offset);
		}
	}

	/// A path counts tuple items, object fields and member data in the IR's order.
	fn select(&self, place: &mut Place, object: Type, field: usize) {
		self.object_data(place, object);
		let object = self.value_type(object);
		let kind = object.kind().unwrap();
		let record = self
			.place_type(place)
			.records()
			.find(|record| record.kind() == kind)
			.unwrap();
		place.push_field(record.offset + field);
	}

	/// A union may contain arrays, sets and maps simultaneously. Preserve a
	/// narrowed receiver as a path into the original storage, including writes.
	fn sequence_storage(&self, place: &mut Place, sequence: Type) {
		if matches!(sequence, Type::Table(_) | Type::Array(_))
			&& matches!(self.place_type(place), fa_ir::Type::Union(_))
			&& self
				.place_type(place)
				.records()
				.any(|r| r.value_type.key().is_some())
			&& let Some(step) = PathStep::for_sequence(&self.value_type(sequence))
		{
			place.path.push(step);
		}
	}

	fn index(&mut self, place: &mut Place, sequence: Type, index: &Expression, save: bool) {
		self.sequence_storage(place, sequence);
		let mut operand = self.operand(index);
		if matches!(&operand, Operand::Place(place) if save || !place.path.is_empty()) {
			operand = self.write(
				Destination::Temporary,
				index.value_type,
				Value::Use(operand),
			);
		}
		if matches!(sequence, Type::Array(id) if id.is_bytes())
			&& self.place_type(place).records().any(|record| {
				matches!(
					record.kind(),
					fa_ir::Kind::Tuple | fa_ir::Kind::Map | fa_ir::Kind::Set
				)
			}) {
			place.path.push(PathStep::Byte(operand));
		} else {
			place.path.push(PathStep::Index(operand));
		}
	}

	/// The place that a read selects: a field or item of a local, read where it is, even
	/// through a union narrowed to a record, or else a field of a temporary.
	fn place(&mut self, expression: &Expression) -> Place {
		self.project(expression, Projection::Read)
	}

	fn project(&mut self, expression: &Expression, mode: Projection) -> Place {
		let mut result = match &expression.kind {
			ExpressionKind::Local(local) => self.binding(*local),
			ExpressionKind::SharedField { object, field } => {
				let mut place = self.project(object, mode);
				place.path.push(self.shared_field(field));
				place
			}
			ExpressionKind::Field { object, field } => {
				let mut place = self.project(object, mode);
				self.select(&mut place, object.value_type, *field);
				place
			}
			ExpressionKind::Index {
				array,
				input,
				index,
			} => {
				let mut place = if mode == Projection::Read {
					let Operand::Place(place) = self.before(array, [index.as_ref()]) else {
						unreachable!("an array is never a constant")
					};
					place
				} else {
					let parent =
						if mode == Projection::SaveIndices || order::writes(index, &|_| true) {
							Projection::SaveIndices
						} else {
							Projection::Place
						};
					self.project(array, parent)
				};
				match input {
					Some(checked::IndexInput::Find(local)) => {
						self.bindings.insert(*local, place.clone());
					}
					Some(
						checked::IndexInput::Length(local) | checked::IndexInput::Lookup(local),
					) => {
						let length = unary(UnaryOperator::Length, Operand::Place(place.clone()));
						let destination = self.named(*local);
						self.write(
							destination,
							self.source[local.0 as usize].value_type,
							length,
						);
					}
					Some(checked::IndexInput::Map(local)) => {
						let saved = Value::Use(Operand::Place(place.clone()));
						let destination = self.named(*local);
						self.write(destination, array.value_type, saved);
					}
					None => {}
				}
				self.index(
					&mut place,
					array.value_type,
					index,
					mode == Projection::SaveIndices,
				);
				place
			}
			_ => match self.expression(expression, Destination::Temporary) {
				Operand::Place(place) => place,
				_ => unreachable!("an object must have a place"),
			},
		};
		self.sequence_storage(&mut result, expression.value_type);
		result
	}

	/// The local that each way of an `if`, a `catch` or a `loop` assigns, declared without a value.
	fn result(&mut self, destination: Destination, value_type: Type) -> LocalId {
		let local = self.local(destination, value_type);
		self.emit(Statement::Declare { local, value: None });
		local
	}

	fn overflow(&self, overflow: checked::Overflow, expression: &Expression) -> Overflow {
		match overflow {
			checked::Overflow::Impossible => return Overflow::Impossible,
			checked::Overflow::Wrap => return Overflow::Wrap,
			checked::Overflow::Saturate => return Overflow::Saturate,
			checked::Overflow::None => return Overflow::None,
			checked::Overflow::Stop | checked::Overflow::Possible => {}
		}
		let Type::Integer(integer) = expression.value_type else {
			return Overflow::Impossible;
		};
		if overflow == checked::Overflow::Possible && !self.context.overflow_checks {
			return if self.context.target == Target::JavaScript
				&& integer == checked::IntegerBase::Integer.whole(Target::JavaScript)
			{
				Overflow::Round
			} else {
				Overflow::Wrap
			};
		}
		Overflow::Stop {
			type_name: integer.name(self.context.target),
			location: self.context.location(expression.span),
		}
	}

	/// Local functions may call other local functions. Resolve their captures
	/// in declaration order, sharing any common dependencies for this use.
	fn current_function(&mut self, root: checked::LocalId) -> Operand {
		let mut pending = vec![root];
		let mut needed = std::collections::BTreeSet::new();
		while let Some(local) = pending.pop() {
			if let Some((_, captures)) = self.direct.get(&local)
				&& needed.insert(local)
			{
				pending.extend(captures);
			}
		}
		let mut built = HashMap::new();
		for local in needed {
			let (function, captures) = &self.direct[&local];
			let values = captures
				.iter()
				.map(|id| {
					built
						.get(id)
						.cloned()
						.unwrap_or_else(|| Operand::Place(self.binding(*id)))
				})
				.collect();
			let ty = self.source[local.0 as usize].value_type;
			let result = self.write(
				Destination::Temporary,
				ty,
				Value::Closure(*function, values),
			);
			built.insert(local, result);
		}
		built.remove(&root).expect("a direct function")
	}

	fn indirect_call(&mut self, callee: &Expression, arguments: &[Expression]) -> Call {
		if let ExpressionKind::Local(local) = callee.kind
			&& self.direct.contains_key(&local)
		{
			let arguments = self.operands(arguments, false, None);
			let Operand::Place(place) = self.current_function(local) else {
				unreachable!()
			};
			return Call {
				callee: Callee::Indirect(place.local),
				arguments,
			};
		}
		let Operand::Place(place) = self.expression(callee, Destination::Temporary) else {
			unreachable!("a function value always has storage")
		};
		debug_assert!(place.path.is_empty());
		Call {
			callee: Callee::Indirect(place.local),
			arguments: self.operands(arguments, false, None),
		}
	}

	fn call(&mut self, callee: checked::Callee, arguments: &[Expression]) -> Call {
		use checked::Builtin::*;
		let callee = match callee {
			checked::Callee::Function(function) => Callee::Function(FunctionId(function.0)),
			checked::Callee::Builtin(builtin) => {
				let callee = Callee::Builtin(match builtin {
					ConsoleLog => fa_ir::Builtin::ConsoleLog,
					ConsoleError => fa_ir::Builtin::ConsoleError,
					ArrayPush => fa_ir::Builtin::ArrayPush,
					ArrayInsert => fa_ir::Builtin::ArrayInsert,
					ArrayDelete => fa_ir::Builtin::ArrayDelete,
					ArrayTake => fa_ir::Builtin::ArrayTake,
					ArrayPop => fa_ir::Builtin::ArrayPop,
					ArraySort => fa_ir::Builtin::ArraySort,
					ArrayReverse => fa_ir::Builtin::ArrayReverse,
					TablePut => fa_ir::Builtin::TablePut,
					TableTake => fa_ir::Builtin::TableTake,
				});
				if builtin.changes_array() {
					let (receiver, rest) = arguments.split_first().expect("array receiver");
					let place = self.project(receiver, Projection::Place);
					let item = match receiver.value_type {
						Type::Table(id) => Some(self.context.types.table_item(id)),
						ty => self.context.types.array_item(ty),
					};
					let mut arguments = vec![Operand::Place(place)];
					arguments.extend(self.operands(rest, false, item));
					return Call { callee, arguments };
				}
				callee
			}
		};
		let arguments = self.operands(arguments, matches!(callee, Callee::Builtin(_)), None);
		Call { callee, arguments }
	}

	fn operands(
		&mut self,
		mut remaining: &[Expression],
		printed: bool,
		item: Option<Type>,
	) -> Vec<Operand> {
		let mut arguments = Vec::with_capacity(remaining.len());
		while let Some((first, rest)) = remaining.split_first() {
			let operand = if let Some(expected) = item
				&& self.context.types.needs_item_type(first.value_type)
			{
				self.with_item_type(first.value_type, &self.value_type(expected), |builder| {
					builder.before(first, rest)
				})
			} else {
				self.before(first, rest)
			};
			arguments.push(if printed {
				self.printed(first.value_type, operand)
			} else {
				operand
			});
			remaining = rest;
		}
		arguments
	}

	fn invert(&mut self, operand: Operand) -> Operand {
		let value = unary(UnaryOperator::Not, operand);
		self.write(Destination::Temporary, Type::Boolean, value)
	}

	fn logic(
		&mut self,
		left: &Expression,
		right: &Expression,
		invert: bool,
		destination: Destination,
	) -> Operand {
		let result = self.expression(left, destination.stored());
		if let Operand::Place(place) = &result {
			let test = result.clone();
			let condition = if invert { self.invert(test) } else { test };
			self.when(condition, |builder| {
				builder.expression(right, Destination::Assign(place.clone()));
			});
		}
		result
	}

	/// `left ?? right`: the left side once, then an `if` on `equal(left, none)` that evaluates
	/// the right side on one path only.
	fn fallback(
		&mut self,
		left: &Expression,
		right: &Expression,
		destination: Destination,
		value_type: Type,
	) -> Operand {
		let left = self.with_item_type(left.value_type, &self.value_type(value_type), |builder| {
			builder.operand(left)
		});
		// A statically missing `get` has already evaluated its receiver and index.
		if left == Operand::Constant(Constant::None) {
			return self.expression(right, destination);
		}
		let absent = binary(
			BinaryOperator::Equal,
			left.clone(),
			Operand::Constant(Constant::None),
		);
		let absent = self.write(Destination::Temporary, Type::Boolean, absent);
		let local = self.result(destination, value_type);
		let then_block = self.nested(|builder| {
			if right.value_type.has_values() {
				builder.expression(right, Destination::Assign(local.into()));
			} else {
				builder.evaluate(right);
			}
		});
		let else_block = self.nested(|builder| {
			builder.write(
				Destination::Assign(local.into()),
				value_type,
				Value::Use(left),
			);
		});
		self.emit(Statement::If {
			condition: absent,
			then_block,
			else_block,
		});
		Operand::Place(local.into())
	}

	/// Two narrowed records can share another kind whose alternatives cannot
	/// compare (Point | Integer and Point | Float). Store one proof first.
	fn needs_record_proof(&self, left: &Place, right: &Place) -> bool {
		let first = self.place_type(left);
		let second = self.place_type(right);
		matches!(first, fa_ir::Type::Union(_))
			&& matches!(second, fa_ir::Type::Union(_))
			&& !first.accepts_for_equality(second)
			&& !second.accepts_for_equality(first)
	}

	/// On an assertion the false link leaves the body immediately. Its operands are
	/// still in scope, and there is no need to evaluate any subsequent link.
	fn assertion(&mut self, condition: &Expression, text: &str, location: Location) {
		match &condition.kind {
			// A pattern on a computed value holds its subject in a temporary in a `do`.
			ExpressionKind::Do(block) if let Some(result) = &block.result => {
				self.leading_statements(block);
				self.assertion(result, text, location);
			}
			ExpressionKind::And { left, right } => {
				self.assertion(left, text, location.clone());
				self.assertion(right, text, location);
			}
			ExpressionKind::Comparison { first, rest } => {
				self.assert_comparisons(first, rest, text, location);
			}
			ExpressionKind::Or { left, right } => {
				let first = self.before(left, [right.as_ref()]);
				let next = self.invert(first.clone());
				self.when(next, |builder| {
					let second = builder.operand(right);
					let fails = builder.invert(second.clone());
					builder.when(fails, |builder| {
						builder.assertion_failed(text, location, vec![first, second]);
					});
				});
			}
			_ => {
				let (operand, negated) = match &condition.kind {
					ExpressionKind::Not(inner) => (inner.as_ref(), true),
					_ => (condition, false),
				};
				let result = self.operand(operand);
				let fails = if negated {
					result.clone()
				} else {
					self.invert(result.clone())
				};
				let value = match operand.kind {
					ExpressionKind::Is { local, .. } => Operand::Place(self.binding(local)),
					_ => result,
				};
				self.when(fails, |builder| {
					builder.assertion_failed(text, location, vec![value])
				});
			}
		}
	}

	fn assert_comparisons(
		&mut self,
		first: &Expression,
		rest: &[(ComparisonOperator, Expression)],
		text: &str,
		location: Location,
	) {
		let mut left = self.before(first, rest.iter().map(|(_, next)| next));
		let mut left_type = first.value_type;
		for (index, (operator, expression)) in rest.iter().enumerate() {
			let (first, right) =
				self.comparison_pair(left, left_type, expression, &rest[index + 1..]);
			let value = binary(comparison_operator(*operator), first.clone(), right.clone());
			let result = self.write(Destination::Temporary, Type::Boolean, value);
			let fails = self.invert(result);
			self.when(fails, |builder| {
				let operands = vec![
					builder.printed(left_type, first),
					builder.printed(expression.value_type, right.clone()),
				];
				builder.assertion_failed(text, location.clone(), operands);
			});
			left = right;
			left_type = expression.value_type;
		}
	}

	fn assertion_failed(&mut self, text: &str, location: Location, operands: Vec<Operand>) {
		self.emit(Statement::AssertionFailed(fa_ir::Assertion {
			text: text.to_owned(),
			location,
			operands,
		}));
	}

	/// In a mixed numeric union an enumeration member and a fixed integer
	/// can have the same digits. Keep the type of the constant for equality.
	fn numeric_comparison(&mut self, operand: Operand, ty: Type, other: Type) -> Operand {
		if let Operand::Constant(Constant::Integer(number)) = &operand
			&& self.context.types.enumeration_id(other).is_some()
			&& self.context.types.both_numeric_kinds(other)
			&& !matches!(ty, Type::Integer(n) if *number < n.minimum || *number > n.maximum)
		{
			return self.write(Destination::Temporary, ty, Value::Use(operand));
		}
		operand
	}

	fn comparison_pair(
		&mut self,
		mut left: Operand,
		left_type: Type,
		expression: &Expression,
		remaining: &[(ComparisonOperator, Expression)],
	) -> (Operand, Operand) {
		let mut right = self.before(expression, remaining.iter().map(|(_, next)| next));
		if let (Operand::Place(first), Operand::Place(second)) = (&left, &right)
			&& self.needs_record_proof(first, second)
		{
			let (operand, narrowed) = if matches!(left_type, Type::Object(_) | Type::Tagged(_)) {
				(&mut left, left_type)
			} else {
				(&mut right, expression.value_type)
			};
			*operand = self.write(
				Destination::Temporary,
				narrowed,
				Value::Use(operand.clone()),
			);
		}
		(
			self.numeric_comparison(left, left_type, expression.value_type),
			self.numeric_comparison(right, expression.value_type, left_type),
		)
	}

	fn comparison(
		&mut self,
		left: Operand,
		left_type: Type,
		rest: &[(ComparisonOperator, Expression)],
		destination: Destination,
	) -> Operand {
		let Some(((operator, expression), remaining)) = rest.split_first() else {
			return left;
		};
		let (left, right) = self.comparison_pair(left, left_type, expression, remaining);
		let value = binary(comparison_operator(*operator), left, right.clone());
		let result = self.write(destination, Type::Boolean, value);
		if !remaining.is_empty()
			&& let Operand::Place(place) = &result
		{
			self.when(result.clone(), |builder| {
				builder.comparison(
					right,
					expression.value_type,
					remaining,
					Destination::Assign(place.clone()),
				);
			});
		}
		result
	}

	fn template(&mut self, parts: &[TemplatePart], destination: Destination) -> Operand {
		if let [TemplatePart::Expression(part)] = parts
			&& self.value_type(part.value_type) == fa_ir::Type::String
		{
			return self.expression(part, destination);
		}
		let mut remaining = parts.iter();
		let Some(first) = remaining.next() else {
			return self.write(destination, Type::String, string(""));
		};
		let mut value = self.part(first, remaining.as_slice());
		while let Some(part) = remaining.next() {
			let left = self.write(Destination::Operand, Type::String, value);
			let next = self.part(part, remaining.as_slice());
			let right = self.write(Destination::Operand, Type::String, next);
			value = binary(BinaryOperator::Concatenate, left, right);
		}
		self.write(destination, Type::String, value)
	}

	/// A constant has no type in the IR. Printing a member needs its enumeration, and a `Float32`
	/// constant (`Float32.maxValue`) its type, which chooses its printed form.
	fn printed(&mut self, value_type: Type, operand: Operand) -> Operand {
		if matches!(value_type, Type::Enumeration(_) | Type::Float32)
			&& matches!(operand, Operand::Constant(_))
		{
			self.write(Destination::Temporary, value_type, Value::Use(operand))
		} else {
			operand
		}
	}

	fn part(&mut self, part: &TemplatePart, rest: &[TemplatePart]) -> Value {
		let expression = match part {
			TemplatePart::Text(text) => return string(text),
			TemplatePart::Expression(expression) => expression,
		};
		let later = rest.iter().filter_map(|part| match part {
			TemplatePart::Text(_) => None,
			TemplatePart::Expression(expression) => Some(expression),
		});
		let operand = self.before(expression, later);
		match self.value_type(expression.value_type) {
			fa_ir::Type::String => Value::Use(operand),
			_ => unary(
				UnaryOperator::ToText,
				self.printed(expression.value_type, operand),
			),
		}
	}
}

fn multiple_writes(kind: &ExpressionKind) -> bool {
	use ExpressionKind::*;
	match kind {
		And { .. } | Or { .. } | Fallback { .. } | If { .. } | Catch { .. } | Loop { .. } => true,
		Comparison { rest, .. } => rest.len() > 1,
		_ => false,
	}
}

/// The operation of an expression of one operand. One arm of `Builder::expression` serves them
/// all, which keeps its frame small on the recursive path.
fn unary_operator(kind: &ExpressionKind) -> UnaryOperator {
	let function = match kind {
		ExpressionKind::FlagNames(_) => return UnaryOperator::FlagNames,
		ExpressionKind::ToFloat(_) => return UnaryOperator::ToFloat,
		ExpressionKind::ToPercentage(_) => return UnaryOperator::ToPercentage,
		ExpressionKind::Not(_) => return UnaryOperator::Not,
		ExpressionKind::EncodeUtf8(_) => return UnaryOperator::EncodeUtf8,
		ExpressionKind::DecodeUtf8(_) => return UnaryOperator::DecodeUtf8,
		ExpressionKind::DecodeUtf8Lossy(_) => return UnaryOperator::DecodeUtf8Lossy,
		ExpressionKind::ToBytes(_) => return UnaryOperator::ToBytes,
		ExpressionKind::BytesToArray(_) => return UnaryOperator::BytesToArray,
		ExpressionKind::Length(_) => return UnaryOperator::Length,
		ExpressionKind::FloatFunction { function, .. } => function,
		_ => unreachable!("an expression of one operand"),
	};
	UnaryOperator::FloatFunction(match function {
		checked::FloatFunction::Floor => FloatFunction::Floor,
		checked::FloatFunction::Ceiling => FloatFunction::Ceiling,
		checked::FloatFunction::Truncate => FloatFunction::Truncate,
		checked::FloatFunction::Round => FloatFunction::Round,
		checked::FloatFunction::SquareRoot => FloatFunction::SquareRoot,
		checked::FloatFunction::Absolute => FloatFunction::Absolute,
		checked::FloatFunction::IsNan => FloatFunction::IsNan,
		checked::FloatFunction::IsFinite => FloatFunction::IsFinite,
	})
}

fn comparison_operator(operator: ComparisonOperator) -> BinaryOperator {
	match operator {
		ComparisonOperator::Equal => BinaryOperator::Equal,
		ComparisonOperator::NotEqual => BinaryOperator::NotEqual,
		ComparisonOperator::Less => BinaryOperator::Less,
		ComparisonOperator::LessOrEqual => BinaryOperator::LessOrEqual,
		ComparisonOperator::Greater => BinaryOperator::Greater,
		ComparisonOperator::GreaterOrEqual => BinaryOperator::GreaterOrEqual,
	}
}

fn string(text: &str) -> Value {
	Value::Use(Operand::Constant(Constant::String(text.to_owned())))
}

fn unary(operator: UnaryOperator, operand: Operand) -> Value {
	Value::Unary {
		operator,
		operand,
		overflow: Overflow::Impossible,
	}
}

fn binary(operator: BinaryOperator, left: Operand, right: Operand) -> Value {
	Value::Binary {
		operator,
		left,
		right,
		overflow: Overflow::Impossible,
	}
}

fn string_operation(operation: checked::StringOperation) -> fa_ir::StringOperation {
	use checked::StringOperation::*;
	match operation {
		UpperCase => fa_ir::StringOperation::UpperCase,
		LowerCase => fa_ir::StringOperation::LowerCase,
		Trim => fa_ir::StringOperation::Trim,
		TrimStart => fa_ir::StringOperation::TrimStart,
		TrimEnd => fa_ir::StringOperation::TrimEnd,
		Utf8Length => fa_ir::StringOperation::Utf8Length,
		WellFormed => fa_ir::StringOperation::WellFormed,
		CodePoints => fa_ir::StringOperation::CodePoints,
		Characters => fa_ir::StringOperation::Characters,
		Split => fa_ir::StringOperation::Split,
		Join => fa_ir::StringOperation::Join,
		Replace => fa_ir::StringOperation::Replace,
		ReplaceAll => fa_ir::StringOperation::ReplaceAll,
		Repeat => fa_ir::StringOperation::Repeat,
		PadStart => fa_ir::StringOperation::PadStart,
		PadEnd => fa_ir::StringOperation::PadEnd,
	}
}
