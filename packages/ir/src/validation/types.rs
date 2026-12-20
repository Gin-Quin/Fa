use super::{Rule, Validator};
use crate::*;

impl Validator<'_, '_> {
	pub(super) fn operand(&mut self, operand: &Operand) -> Option<Type> {
		match operand {
			Operand::Constant(constant) => {
				if let Constant::Integer(value) = constant
					&& !Range::INT64.contains(*value)
				{
					self.report(
						Rule::ValidRange,
						format!("integer constant {value} is beyond 64 bits"),
					);
				}
				Some(constant.value_type())
			}
			Operand::Place(place) => self.place(place, false),
		}
	}

	pub(super) fn return_value(&mut self, value: Option<&Operand>) {
		let function = self.function;
		let result = &function.result;
		let valid = match value {
			None => *result == Type::Void,
			Some(operand) => {
				let given = self.operand(operand);
				result.has_values() && given.is_none_or(|given| fits(result, &given, Some(operand)))
			}
		};
		if !valid {
			self.report(
				Rule::ReturnValue,
				format!("return does not match result type {result}"),
			);
		}
	}

	/// The result type of the callee, whatever it is.
	pub(super) fn call(&mut self, call: &Call, as_value: bool) -> Option<Type> {
		let result = match call.callee {
			Callee::Builtin(_) => {
				for argument in &call.arguments {
					if self
						.operand(argument)
						.is_some_and(|given| !given.has_values())
					{
						self.report(Rule::CallArguments, "invalid console argument");
					}
				}
				Type::Void
			}
			Callee::Function(identifier) => {
				let Some(function) = self.program.functions.get(identifier.index()) else {
					self.report(
						Rule::KnownCallee,
						format!("missing function {}", identifier.0),
					);
					self.check_operands(&call.arguments);
					return None;
				};
				if let Some(parameters) = function.locals.get(..function.parameter_count) {
					self.arguments(
						&call.arguments,
						parameters
							.iter()
							.map(|parameter| (parameter.name.as_str(), &parameter.value_type)),
						Rule::CallArguments,
					);
				} else {
					self.check_operands(&call.arguments);
				}
				if let Some(errors) = &function.errors {
					self.failure(errors, None);
				}
				function.result.clone()
			}
		};
		if as_value && !result.has_values() {
			self.report(Rule::CallResult, format!("a {result} call has no value"));
		} else if !as_value && result.has_values() {
			self.report(Rule::CallResult, "a call result must be used");
		}
		Some(result)
	}

	/// An error goes, as a store does, to the error of the innermost handler around the statement,
	/// else out of the function.
	pub(super) fn failure(&mut self, given: &Type, operand: Option<&Operand>) {
		let function = self.function;
		let destination = match self.flow.handler() {
			Some(error) => match function.locals.get(error.index()) {
				Some(local) => Some(&local.value_type),
				// Reported where the handler declares it.
				None => return,
			},
			None => function.errors.as_ref(),
		};
		match destination {
			None => self.report(
				Rule::ErrorTypes,
				format!("nothing receives the error {given}"),
			),
			Some(expected) if !fits(expected, given, operand) => self.report(
				Rule::ErrorTypes,
				format!("{expected} does not accept the error {given}"),
			),
			Some(_) => {}
		}
	}

	fn check_operands(&mut self, operands: &[Operand]) {
		for operand in operands {
			self.operand(operand);
		}
	}

	fn arguments<'a>(
		&mut self,
		arguments: &[Operand],
		mut expected: impl ExactSizeIterator<Item = (&'a str, &'a Type)>,
		rule: Rule,
	) {
		if expected.len() != arguments.len() {
			self.report(
				rule,
				format!(
					"expected {} arguments, found {}",
					expected.len(),
					arguments.len()
				),
			);
		}
		for argument in arguments {
			if let (Some(given), Some((name, value_type))) =
				(self.operand(argument), expected.next())
				&& !fits(value_type, &given, Some(argument))
			{
				self.report(
					rule,
					format!("argument for {name} requires {value_type}, found {given}"),
				);
			}
		}
	}

	pub(super) fn value(&mut self, value: &Value, target: Option<Type>) {
		let result = match value {
			Value::Is(operand, member) => {
				self.written_type(member);
				if let Some(given) = self.operand(operand)
					&& !matches!(&given, Type::Union(types) if types.contains(member))
				{
					self.report(
						Rule::OperandTypes,
						format!("{member} is not an alternative of {given}"),
					);
				}
				Some(Type::Boolean)
			}
			Value::Array(_) | Value::Record(_) | Value::Tag(..) => {
				if let Some((record, arguments)) =
					target.as_ref().and_then(|target| value.constructor(target))
				{
					self.arguments(arguments, record.slots(arguments.len()), Rule::ResultType);
				} else {
					if target.is_some() {
						self.report(Rule::ResultType, "constructor does not match destination");
					}
					match value {
						Value::Tag(_, data) => self.check_operands(data.as_slice()),
						Value::Array(arguments) | Value::Record(arguments) => {
							self.check_operands(arguments)
						}
						_ => unreachable!(),
					}
				}
				return;
			}
			Value::Use(operand) => {
				let given = self.operand(operand);
				if let Some(given) = given.as_ref().filter(|given| !given.has_values()) {
					self.report(Rule::OperandTypes, format!("cannot use a {given} operand"));
				}
				given
			}
			Value::Call(call) => self.call(call, true).filter(|result| result.has_values()),
			Value::Unary {
				operator,
				operand,
				overflow,
			} => {
				let result = self.unary(*operator, operand);
				self.operation(result, overflow, target.as_ref())
			}
			Value::Binary {
				operator,
				left,
				right,
				overflow,
			} => {
				let result = self.binary(*operator, left, right);
				self.operation(result, overflow, target.as_ref())
			}
		};
		let operand = match value {
			Value::Use(operand) => Some(operand),
			_ => None,
		};
		if let (Some(target), Some(result)) = (target, result)
			&& !fits(&target, &result, operand)
		{
			self.report(
				Rule::ResultType,
				format!("cannot store {result} in {target}"),
			);
		}
	}

	fn unary(&mut self, operator: UnaryOperator, operand: &Operand) -> Output {
		let given = self.operand(operand);
		let given = given.as_ref();
		let (valid, output) = match operator {
			UnaryOperator::Negate if given == Some(&Type::Float64) => {
				(true, Output::Exact(Type::Float64))
			}
			UnaryOperator::Negate => (given.is_none_or(integer), Output::IntegerArithmetic),
			UnaryOperator::Length => (
				given.is_none_or(|given| matches!(given, Type::Array(_))),
				Output::Exact(Type::Integer(Range::new(0, 1 << 48))),
			),
			UnaryOperator::Not => (
				given.is_none_or(|given| *given == Type::Boolean),
				Output::Exact(Type::Boolean),
			),
			UnaryOperator::ToFloat => (given.is_none_or(integer), Output::Exact(Type::Float64)),
			UnaryOperator::ToText => (
				given.is_none_or(Type::has_values),
				Output::Exact(Type::String),
			),
		};
		if !valid {
			self.report(
				Rule::OperandTypes,
				format!("invalid operand for {operator}"),
			);
		}
		output
	}

	fn binary(&mut self, operator: BinaryOperator, left: &Operand, right: &Operand) -> Output {
		use BinaryOperator::*;
		if let Operand::Constant(Constant::Integer(value)) = right
			&& let Some(reason) = operator.invalid_right_operand(*value)
		{
			self.report(Rule::OperandTypes, format!("{reason} for {operator}"));
		}
		let left = self.operand(left);
		let right = self.operand(right);
		let (left, right) = (left.as_ref(), right.as_ref());
		let floats = both(left, right, &Type::Float64);
		let (valid, output) = match operator {
			Add | Subtract | Multiply | FloorDivide | FloorRemainder | Power
				if [left, right].contains(&Some(&Type::Float64)) =>
			{
				(floats, Output::Exact(Type::Float64))
			}
			Add | Subtract | Multiply | FloorDivide | FloorRemainder | Power => {
				(integers(left, right), Output::IntegerArithmetic)
			}
			Divide => (floats, Output::Exact(Type::Float64)),
			Concatenate => (
				both(left, right, &Type::String),
				Output::Exact(Type::String),
			),
			Less | LessOrEqual | Greater | GreaterOrEqual => {
				(ordered(left, right), Output::Exact(Type::Boolean))
			}
			Equal | NotEqual => (
				left.zip(right)
					.is_none_or(|(left, right)| left.comparable(right)),
				Output::Exact(Type::Boolean),
			),
		};
		if !valid {
			self.report(
				Rule::OperandTypes,
				format!("invalid operands for {operator}"),
			);
		}
		output
	}

	fn operation(
		&mut self,
		output: Output,
		overflow: &Overflow,
		target: Option<&Type>,
	) -> Option<Type> {
		if !matches!(output, Output::IntegerArithmetic) && *overflow != Overflow::Impossible {
			self.report(
				Rule::OverflowOnArithmeticOnly,
				"only integer arithmetic can overflow",
			);
		}
		match output {
			Output::Exact(result) => Some(result),
			// The exact result is only known at run time. Either `or stop` checks it against the
			// range of the destination, or the overflow is `Impossible`: the checker proved that it
			// fits, with facts the types of the IR do not carry. The validator trusts that proof
			// (the interpreter verifies it), so only the kind of the destination is checked here.
			Output::IntegerArithmetic => {
				if !target.is_none_or(integer) {
					self.report(
						Rule::ResultType,
						"integer arithmetic requires an integer destination",
					);
				}
				None
			}
		}
	}
}

enum Output {
	IntegerArithmetic,
	Exact(Type),
}

/// Whether a value of the type `given`, read from `operand`, goes where `expected` is expected. An
/// integer constant must fit the range or name a member of the enumeration. Other values follow
/// `Type::accepts`.
fn fits(expected: &Type, given: &Type, operand: Option<&Operand>) -> bool {
	if let Some(Operand::Constant(Constant::Integer(value))) = operand {
		return match expected.alternative(Kind::Number) {
			Some(Type::Integer(range)) => range.contains(*value),
			Some(number) => number.member(*value).is_some(),
			None => false,
		};
	}
	expected.accepts(given)
}

fn integer(value_type: &Type) -> bool {
	matches!(value_type, Type::Integer(_))
}

fn integers(left: Option<&Type>, right: Option<&Type>) -> bool {
	left.is_none_or(integer) && right.is_none_or(integer)
}

/// Whether two operands have an order: two integers, two floats or two strings.
fn ordered(left: Option<&Type>, right: Option<&Type>) -> bool {
	integers(left, right) || both(left, right, &Type::Float64) || both(left, right, &Type::String)
}

fn both(left: Option<&Type>, right: Option<&Type>, expected: &Type) -> bool {
	left.is_none_or(|given| given == expected) && right.is_none_or(|given| given == expected)
}
