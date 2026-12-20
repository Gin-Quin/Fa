//! The direct translation of section 3 of `design/javascript-output.md`: one JavaScript
//! statement per statement of the IR.

use std::borrow::Cow;

use fa_ir::{
	BinaryOperator, Block, Call, Callee, Constant, FunctionId, LocalId, Location, Operand,
	Overflow, Place, Program, Range, Statement, Type, UnaryOperator, Value,
};

use crate::tree::{self, Expression, Helper, Operator};

pub fn module(program: &Program) -> tree::Module {
	let entry = program.entry;
	let mut functions = Vec::with_capacity(program.functions.len());
	let mut calls = Vec::with_capacity(program.functions.len());
	let mut incoming = vec![0; program.functions.len()];
	let mut entry_returns = false;
	let mut loops = false;
	let mut concatenates = false;
	for (index, function) in program.functions.iter().enumerate() {
		let id = FunctionId(index as u32);
		let mut changed = vec![false; function.locals.len()];
		let mut returned = vec![false; function.locals.len()];
		mark_locals(&function.body, &mut changed, &mut returned);
		let mut translator = Translator {
			function,
			changed,
			returned,
			calls: Vec::new(),
			returns: false,
			loops: false,
			concatenates: false,
		};
		let body = translator.block(&function.body);
		functions.push(tree::Function { id, body });
		entry_returns |= id == entry && translator.returns;
		loops |= translator.loops;
		concatenates |= translator.concatenates;
		for &callee in &translator.calls {
			incoming[callee] += 1;
		}
		calls.push(translator.calls);
	}
	// A `return` cannot stand at the top level, and a call needs a function.
	let top_level = if entry_returns || incoming[entry.index()] != 0 {
		tree::Function {
			id: entry,
			body: vec![tree::Statement::Expression(Expression::Call {
				callee: tree::Callee::Function(entry),
				arguments: Vec::new(),
			})],
		}
	} else {
		functions.remove(entry.index())
	};
	tree::Module {
		catch_limits: (loops && concatenates) || has_cycle(&calls, incoming),
		functions,
		top_level,
	}
}

/// Remove functions with no callers until only cycles and their callees remain.
/// The chain of calls can be arbitrarily long, so never follow it on the Rust stack.
fn has_cycle(calls: &[Vec<usize>], mut incoming: Vec<usize>) -> bool {
	let mut ready: Vec<_> = (0..calls.len())
		.filter(|&index| incoming[index] == 0)
		.collect();
	while let Some(caller) = ready.pop() {
		for &callee in &calls[caller] {
			incoming[callee] -= 1;
			if incoming[callee] == 0 {
				ready.push(callee);
			}
		}
	}
	incoming.iter().any(|&count| count > 0)
}

/// Marks each local whose field the function assigns (changed), and each local at the root of a
/// place that a `return` gives (returned), wherever the statement stands.
fn mark_locals(block: &Block, changed: &mut [bool], returned: &mut [bool]) {
	for statement in &block.statements {
		match statement {
			Statement::Assign { place, .. } if !place.path.is_empty() => {
				changed[place.local.index()] = true;
			}
			Statement::Return(Some(Operand::Place(place))) => returned[place.local.index()] = true,
			Statement::If {
				then_block,
				else_block,
				..
			} => {
				mark_locals(then_block, changed, returned);
				mark_locals(else_block, changed, returned);
			}
			Statement::Loop { body, .. } => mark_locals(body, changed, returned),
			_ => {}
		}
	}
}

/// What receives a stored value: a local of the function, or the caller for a `return`.
#[derive(Clone, Copy)]
enum Receiver {
	Local(LocalId),
	Caller,
}

/// Record, in the same walk, what decides the shape of the entry (calls, `return`) and whether it
/// needs the `try` (calls, loops, string growth).
struct Translator<'program> {
	function: &'program fa_ir::Function,
	/// Indexed by local: see [`mark_locals`].
	changed: Vec<bool>,
	returned: Vec<bool>,
	calls: Vec<usize>,
	returns: bool,
	loops: bool,
	concatenates: bool,
}

impl Translator<'_> {
	fn block(&mut self, block: &Block) -> Vec<tree::Statement> {
		block
			.statements
			.iter()
			.map(|statement| self.statement(statement))
			.collect()
	}

	fn statement(&mut self, statement: &Statement) -> tree::Statement {
		match statement {
			Statement::Declare { local, value } => tree::Statement::Declare {
				local: *local,
				value: value.as_ref().map(|value| {
					let target = &self.function.local(*local).value_type;
					self.value(Receiver::Local(*local), target, value)
				}),
			},
			Statement::Assign { place, value } => tree::Statement::Assign {
				place: place.clone(),
				value: self.value(
					Receiver::Local(place.local),
					place.value_type(self.function).expect("validated place"),
					value,
				),
			},
			Statement::Call(call) => tree::Statement::Expression(self.call(call)),
			Statement::If {
				condition,
				then_block,
				else_block,
			} => tree::Statement::If {
				condition: self.operand(condition),
				then_block: self.block(then_block),
				else_block: self.block(else_block),
			},
			Statement::Loop { label, body } => {
				self.loops = true;
				tree::Statement::While {
					label: *label,
					condition: Expression::Boolean(true),
					body: self.block(body),
				}
			}
			Statement::Break(label) => tree::Statement::Break(*label),
			Statement::Continue(label) => tree::Statement::Continue(*label),
			Statement::Return(value) => {
				self.returns = true;
				tree::Statement::Return(
					value
						.as_ref()
						.map(|value| self.store(Receiver::Caller, &self.function.result, value)),
				)
			}
			Statement::Stop { reason, location } => tree::Statement::Expression(Expression::Call {
				callee: tree::Callee::Stop,
				arguments: vec![Expression::String(reason.clone()), self.place(*location)],
			}),
		}
	}

	fn place(&self, location: Location) -> Expression {
		Expression::String(format!("{}:{location}", self.function.file))
	}

	fn value(&mut self, receiver: Receiver, target: &Type, value: &Value) -> Expression {
		match value {
			Value::Use(operand) => self.store(receiver, target, operand),
			Value::Record(arguments) => {
				let fields = target.fields().expect("validated record");
				Expression::Object(
					fields
						.iter()
						.zip(arguments)
						.map(|(field, operand)| {
							let value = self.store(receiver, &field.value_type, operand);
							(field.name.clone(), value)
						})
						.collect(),
				)
			}
			Value::Unary {
				operator,
				operand,
				overflow,
			} => self.unary(target, *operator, operand, overflow),
			Value::Binary {
				operator,
				left,
				right,
				overflow,
			} => self.binary(target, *operator, left, right, overflow),
			Value::Call(call) => self.call(call),
		}
	}

	fn unary(
		&mut self,
		target: &Type,
		operator: UnaryOperator,
		operand: &Operand,
		overflow: &Overflow,
	) -> Expression {
		let value = self.operand(operand);
		match operator {
			UnaryOperator::Negate if target.present() == Some(&Type::Float64) => {
				Expression::Negate(Box::new(value))
			}
			UnaryOperator::Negate => match overflow {
				// `0 - a` and not `-a`, which makes `-0` from `0`.
				Overflow::Impossible => {
					Expression::binary(Operator::Subtract, Expression::Integer(0), value)
				}
				Overflow::Stop {
					type_name,
					location,
				} => self.checked(target, Helper::Negate, vec![value], type_name, *location),
			},
			UnaryOperator::Not => value.negated(),
			UnaryOperator::ToFloat => value,
			UnaryOperator::ToText => {
				let value_type = self.value_type(operand);
				let shown = shown(value, &value_type, false);
				match value_type.present() {
					Some(Type::Record(_)) => {
						self.concatenates |= contains_string(&value_type);
						shown
					}
					Some(Type::String) | None => shown,
					_ => to_text(shown),
				}
			}
		}
	}

	fn binary(
		&mut self,
		target: &Type,
		operator: BinaryOperator,
		left: &Operand,
		right: &Operand,
		overflow: &Overflow,
	) -> Expression {
		let (left, right) = (self.operand(left), self.operand(right));
		let Overflow::Stop {
			type_name,
			location,
		} = overflow
		else {
			return self.unchecked_binary(target, operator, left, right);
		};
		let helper = match operator {
			BinaryOperator::Add => Helper::Add,
			BinaryOperator::Subtract => Helper::Subtract,
			BinaryOperator::Multiply => Helper::Multiply,
			BinaryOperator::Power => Helper::CheckedPower,
			// A quotient or remainder is exact even when it leaves the destination.
			BinaryOperator::FloorDivide | BinaryOperator::FloorRemainder => {
				let result = self.unchecked_binary(target, operator, left, right);
				return self.checked(target, Helper::Check, vec![result], type_name, *location);
			}
			_ => unreachable!("only arithmetic can overflow"),
		};
		self.checked(target, helper, vec![left, right], type_name, *location)
	}

	fn unchecked_binary(
		&mut self,
		target: &Type,
		operator: BinaryOperator,
		left: Expression,
		right: Expression,
	) -> Expression {
		let operator = match operator {
			BinaryOperator::Add => Operator::Add,
			BinaryOperator::Subtract => Operator::Subtract,
			BinaryOperator::Divide => Operator::Divide,
			BinaryOperator::Multiply if target.present() == Some(&Type::Float64) => {
				Operator::Multiply
			}
			// Only integer products lose the sign of zero.
			BinaryOperator::Multiply => {
				let product = Expression::binary(Operator::Multiply, left, right);
				return Expression::binary(Operator::Add, product, Expression::Integer(0));
			}
			BinaryOperator::Power => return helper_call(Helper::Power, vec![left, right], false),
			// A nonintegral a/b is at least 1/|b| from an integer. Rounding
			// errs by at most |a/b| / 2^53, strictly less. Add 0 to remove -0.
			BinaryOperator::FloorDivide => {
				let quotient = Expression::Call {
					callee: tree::Callee::Floor,
					arguments: vec![Expression::binary(Operator::Divide, left, right)],
				};
				return Expression::binary(Operator::Add, quotient, Expression::Integer(0));
			}
			BinaryOperator::FloorRemainder => {
				return helper_call(Helper::FloorRemainder, vec![left, right], false);
			}
			BinaryOperator::Equal => return self.equality(Operator::Equal, left, right),
			BinaryOperator::NotEqual => return self.equality(Operator::NotEqual, left, right),
			BinaryOperator::Less => Operator::Less,
			BinaryOperator::LessOrEqual => Operator::LessOrEqual,
			BinaryOperator::Greater => Operator::Greater,
			BinaryOperator::GreaterOrEqual => Operator::GreaterOrEqual,
			BinaryOperator::Concatenate => {
				self.concatenates = true;
				Operator::Concatenate
			}
		};
		Expression::binary(operator, left, right)
	}

	/// Each operand is a constant or a place, so reading a field never repeats a call.
	fn equality(&self, operator: Operator, left: Expression, right: Expression) -> Expression {
		let (Expression::Place(left_place), Expression::Place(right_place)) = (&left, &right)
		else {
			return Expression::binary(operator, left, right);
		};
		let left_type = self.place_type(left_place);
		let right_type = self.place_type(right_place);
		let (Some(fields), Some(given)) = (left_type.fields(), right_type.fields()) else {
			return Expression::binary(operator, left, right);
		};

		if !left_type.accepts_for_equality(right_type) {
			return self.equality(operator, right, left);
		}
		let equal = operator == Operator::Equal;
		let guard = if equal {
			Operator::NotEqual
		} else {
			Operator::Equal
		};
		let mut tests = Vec::new();
		if right_type.has_none() {
			tests.push(test_none(right_place, guard));
		} else if left_type.has_none() {
			tests.push(test_none(left_place, guard));
		}
		for (index, member) in fields.iter().enumerate() {
			let position = member.position_in(given, index).expect("validated field");
			let test = self.equality(
				operator,
				field(left_place, index),
				field(right_place, position),
			);
			if !matches!(test, Expression::Boolean(_)) {
				tests.push(test);
			}
		}
		let result = combine(tests, equal);
		if left_type.has_none() && right_type.has_none() {
			Expression::Conditional {
				condition: Box::new(test_none(left_place, Operator::Equal)),
				then_value: Box::new(test_none(right_place, operator)),
				else_value: Box::new(result),
			}
		} else {
			result
		}
	}

	/// The destination gives the bounds. The source type name is only for the message.
	fn checked(
		&self,
		target: &Type,
		helper: Helper,
		mut arguments: Vec<Expression>,
		type_name: &str,
		location: Location,
	) -> Expression {
		arguments.push(Expression::String(type_name.to_string()));
		arguments.push(self.place(location));
		let Type::Integer(range) = target else {
			unreachable!("checked arithmetic requires an integer destination");
		};
		let explicit_bounds = *range != Range::INT53;
		if explicit_bounds {
			arguments.push(Expression::Integer(range.minimum));
			arguments.push(Expression::Integer(range.maximum));
		}
		helper_call(helper, arguments, explicit_bounds)
	}

	fn call(&mut self, call: &Call) -> Expression {
		let operands = &call.arguments;
		let (callee, arguments) = match call.callee {
			Callee::Function(function) => {
				self.calls.push(function.index());
				let arguments = operands
					.iter()
					.map(|operand| self.operand(operand))
					.collect();
				(tree::Callee::Function(function), arguments)
			}
			Callee::Builtin(builtin) => {
				let arguments = if self.needs_template(operands) {
					vec![self.joined(operands)]
				} else {
					operands
						.iter()
						.map(|operand| self.console_argument(operand))
						.collect()
				};
				(tree::Callee::Builtin(builtin), arguments)
			}
		};
		Expression::Call { callee, arguments }
	}

	fn console_argument(&self, operand: &Operand) -> Expression {
		let value_type = self.value_type(operand);
		let shown = shown(self.operand(operand), &value_type, false);
		if value_type.present() == Some(&Type::Float64) {
			to_text(shown)
		} else {
			shown
		}
	}

	/// Bun prints at most 255 console arguments and interprets directives such as `%s`
	/// in a string followed by another argument. One joined string avoids both limits.
	fn needs_template(&self, arguments: &[Operand]) -> bool {
		let mut followed = arguments.iter().rev().skip(1);
		let may_format = |argument: &Operand| match argument {
			Operand::Constant(Constant::String(text)) => text.contains('%'),
			operand => contains_string(&self.value_type(operand)),
		};
		arguments.len() > 255 || followed.any(may_format)
	}

	/// The arguments of a console call as one template, separated by one space as the console
	/// separates them.
	fn joined(&self, arguments: &[Operand]) -> Expression {
		let mut parts = Vec::new();
		for (index, argument) in arguments.iter().enumerate() {
			if index > 0 {
				tree::push_text(&mut parts, " ");
			}
			let value = shown(self.operand(argument), &self.value_type(argument), false);
			tree::push_value(&mut parts, value);
		}
		Expression::Template(parts)
	}

	fn place_type(&self, place: &Place) -> &Type {
		place.value_type(self.function).expect("validated place")
	}

	fn value_type(&self, operand: &Operand) -> Cow<'_, Type> {
		match operand {
			Operand::Constant(constant) => Cow::Owned(constant.value_type()),
			Operand::Place(place) => Cow::Borrowed(self.place_type(place)),
		}
	}

	/// A store of a record read from a place copies it, unless no change can be seen through
	/// either name. A call argument is never copied: the callee cannot change it.
	fn store(&self, receiver: Receiver, target: &Type, operand: &Operand) -> Expression {
		if let Operand::Place(place) = operand
			&& target.fields().is_some()
			&& self.place_type(place).fields().is_some()
			&& !self.shares(receiver, place.local)
		{
			return Expression::Copy {
				place: place.clone(),
				target: target.clone(),
			};
		}
		self.operand(operand)
	}

	/// The rule of `design/javascript-output.md` (record sharing): a local shares when neither it
	/// nor its source is changed and it is not returned; a `return` shares unless it gives a
	/// parameter.
	fn shares(&self, receiver: Receiver, source: LocalId) -> bool {
		match receiver {
			Receiver::Local(local) => {
				!self.changed[local.index()]
					&& !self.returned[local.index()]
					&& !self.changed[source.index()]
			}
			Receiver::Caller => source.index() >= self.function.parameter_count,
		}
	}

	fn operand(&self, operand: &Operand) -> Expression {
		match operand {
			Operand::Constant(Constant::Integer(value)) => Expression::Integer(*value),
			Operand::Constant(Constant::Float64(value)) => Expression::Float64(*value),
			Operand::Constant(Constant::Boolean(value)) => Expression::Boolean(*value),
			Operand::Constant(Constant::String(text)) => Expression::String(text.clone()),
			Operand::Constant(Constant::None) => Expression::Undefined,
			Operand::Place(place) => Expression::Place(place.clone()),
		}
	}
}

fn to_text(value: Expression) -> Expression {
	Expression::Call {
		callee: tree::Callee::String,
		arguments: vec![value],
	}
}

fn helper_call(helper: Helper, arguments: Vec<Expression>, explicit_bounds: bool) -> Expression {
	Expression::Call {
		callee: tree::Callee::Helper {
			helper,
			explicit_bounds,
		},
		arguments,
	}
}

fn field(place: &Place, index: usize) -> Expression {
	let mut field = place.clone();
	field.path.push(index);
	Expression::Place(field)
}

fn test_none(place: &Place, operator: Operator) -> Expression {
	Expression::binary(
		operator,
		Expression::Place(place.clone()),
		Expression::Undefined,
	)
}

/// A balanced tree keeps the expression depth logarithmic in the number of fields.
fn combine(mut tests: Vec<Expression>, equal: bool) -> Expression {
	match tests.len() {
		0 => Expression::Boolean(equal),
		1 => tests.pop().unwrap(),
		count => {
			let right = tests.split_off(count / 2);
			let operator = if equal { Operator::And } else { Operator::Or };
			Expression::binary(operator, combine(tests, equal), combine(right, equal))
		}
	}
}

fn contains_string(value_type: &Type) -> bool {
	match value_type.present() {
		Some(Type::String) => true,
		Some(Type::Record(fields)) => fields
			.iter()
			.any(|field| contains_string(&field.value_type)),
		_ => false,
	}
}

/// Templates already convert numbers and Booleans. A record and a quoted string
/// need their own conversion, only on the path where the value is present.
fn shown(value: Expression, value_type: &Type, inside_record: bool) -> Expression {
	let none = || Expression::String("none".into());
	let place = match &value {
		Expression::Undefined => return none(),
		Expression::Place(place) => place,
		_ => return value,
	};
	let text = match value_type.present() {
		Some(Type::Record(fields)) => record_text(place, fields),
		Some(Type::String) if inside_record => {
			helper_call(Helper::Quote, vec![Expression::Place(place.clone())], false)
		}
		_ if value_type.has_none() => return Expression::binary(Operator::Coalesce, value, none()),
		_ => return value,
	};
	if value_type.has_none() {
		Expression::Conditional {
			condition: Box::new(test_none(place, Operator::Equal)),
			then_value: Box::new(none()),
			else_value: Box::new(text),
		}
	} else {
		text
	}
}

fn record_text(place: &Place, fields: &[fa_ir::Field]) -> Expression {
	if fields.is_empty() {
		return Expression::String("{}".into());
	}
	let tuple = fa_ir::is_tuple(fa_ir::field_names(fields));
	let mut parts = Vec::new();
	tree::push_text(&mut parts, if tuple { "(" } else { "{ " });
	for (index, member) in fields.iter().enumerate() {
		if index > 0 {
			tree::push_text(&mut parts, ", ");
		}
		if !tuple {
			tree::push_text(&mut parts, &format!("{} = ", member.name));
		}
		tree::push_value(
			&mut parts,
			shown(field(place, index), &member.value_type, true),
		);
	}
	tree::push_text(&mut parts, if tuple { ")" } else { " }" });
	Expression::Template(parts)
}
