//! The text of the JavaScript tree: tabs, semicolons, double quotes, braces always, and the
//! parentheses the precedence needs.

use std::collections::BTreeMap;

use fa_ir::{
	Builtin, FunctionId, Label, LocalId, Place, Program, Type, field_names, is_tuple, step,
};

use crate::helpers;
use crate::names::Names;
use crate::tree::{
	Callee, Expression, Function, Helper, Module, Operator, Statement, TemplatePart,
};

/// The precedence levels of the operators the output uses, from the loosest.
const CONDITIONAL: u8 = 1;
/// `??` is looser than `||` here, so that the two never stand side by side without parentheses,
/// which JavaScript refuses.
const COALESCE: u8 = 2;
const OR: u8 = 3;
const AND: u8 = 4;
const EQUALITY: u8 = 5;
const RELATIONAL: u8 = 6;
const ADDITIVE: u8 = 7;
const MULTIPLICATIVE: u8 = 8;
const UNARY: u8 = 9;
const PRIMARY: u8 = 10;

pub fn print(module: &Module, program: &Program, names: &Names) -> String {
	let mut printer = Printer {
		program,
		names,
		output: String::new(),
		helpers: BTreeMap::new(),
		calls_stop: false,
		function: module.top_level.id,
		assigned: Vec::new(),
		loops: Vec::new(),
		depth: 0,
	};
	let mut sections = Vec::new();
	for function in &module.functions {
		printer.function(function);
		sections.push(std::mem::take(&mut printer.output));
	}
	printer.enter(&module.top_level);
	if module.catch_limits {
		printer.line("try {");
		printer.block(&module.top_level.body);
		printer.line("} catch (error) {");
		printer.depth += 1;
		printer.line("$limit(error);");
		printer.depth -= 1;
		printer.line("}");
	} else {
		printer.statements(&module.top_level.body);
	}
	sections.push(std::mem::take(&mut printer.output));
	if printer.helpers.contains_key(&Helper::CheckedPower) {
		printer.helpers.entry(Helper::Power).or_default();
	}
	for (&helper, &bounded) in &printer.helpers {
		sections.push(helpers::text(helper, bounded));
	}
	if printer.helpers.keys().any(|helper| helper.checks_result()) {
		sections.push(helpers::overflow(printer.calls_stop));
	}
	if printer.calls_stop {
		sections.push(helpers::stop());
	}
	if module.catch_limits {
		sections.push(helpers::LIMIT.to_string());
	}
	sections.retain(|section| !section.is_empty());
	sections.join("\n")
}

struct Printer<'program> {
	program: &'program Program,
	names: &'program Names,
	output: String,
	/// The helpers the program calls, each with whether one of its calls passes bounds.
	helpers: BTreeMap<Helper, bool>,
	calls_stop: bool,
	/// The function whose statements are printed, with the locals it assigns again and the
	/// labels of the loops around the current statement.
	function: FunctionId,
	assigned: Vec<bool>,
	loops: Vec<Label>,
	depth: usize,
}

impl Printer<'_> {
	fn function(&mut self, function: &Function) {
		self.enter(function);
		let parameters: Vec<&str> = (0..self.program.function(function.id).parameter_count)
			.map(|index| self.local(LocalId(index as u32)))
			.collect();
		let header = format!(
			"function {}({}) {{",
			self.names.function(function.id),
			parameters.join(", ")
		);
		self.line(&header);
		self.block(&function.body);
		self.line("}");
	}

	fn enter(&mut self, function: &Function) {
		self.function = function.id;
		self.assigned = vec![false; self.program.function(function.id).locals.len()];
		mark_assigned(&function.body, &mut self.assigned);
	}

	fn local(&self, local: LocalId) -> &str {
		self.names.local(self.function, local)
	}

	fn place(&self, place: &Place) -> String {
		format!(
			"{}{}",
			self.local(place.local),
			place.suffix(self.program.function(self.function))
		)
	}

	fn line(&mut self, text: &str) {
		for _ in 0..self.depth {
			self.output.push('\t');
		}
		self.output.push_str(text);
		self.output.push('\n');
	}

	fn block(&mut self, statements: &[Statement]) {
		self.depth += 1;
		self.statements(statements);
		self.depth -= 1;
	}

	fn statements(&mut self, statements: &[Statement]) {
		for statement in statements {
			self.statement(statement);
		}
	}

	fn statement(&mut self, statement: &Statement) {
		match statement {
			Statement::Declare { local, value: None } => {
				let text = format!("let {};", self.local(*local));
				self.line(&text);
			}
			Statement::Declare {
				local,
				value: Some(value),
			} => {
				let keyword = if self.assigned[local.index()] {
					"let"
				} else {
					"const"
				};
				let value = self.expression(value, CONDITIONAL);
				let text = format!("{keyword} {} = {value};", self.local(*local));
				self.line(&text);
			}
			Statement::Assign { place, value } => {
				let value = self.expression(value, CONDITIONAL);
				let text = format!("{} = {value};", self.place(place));
				self.line(&text);
			}
			Statement::Expression(value) => {
				let text = self.expression(value, CONDITIONAL);
				// A leading brace would open a block.
				if text.starts_with('{') {
					self.line(&format!("({text});"));
				} else {
					self.line(&format!("{text};"));
				}
			}
			Statement::If {
				condition,
				then_block,
				else_block,
			} => self.if_statement(condition, then_block, else_block, ""),
			Statement::While {
				label,
				condition,
				body,
			} => {
				let prefix = if needs_label(body, *label, false) {
					format!("{}: ", label_name(*label))
				} else {
					String::new()
				};
				let text = format!(
					"{prefix}while ({}) {{",
					self.expression(condition, CONDITIONAL)
				);
				self.line(&text);
				self.loops.push(*label);
				self.block(body);
				self.loops.pop();
				self.line("}");
			}
			Statement::Break(label) => self.jump("break", *label),
			Statement::Continue(label) => self.jump("continue", *label),
			Statement::Return(None) => self.line("return;"),
			Statement::Return(Some(value)) => {
				let text = format!("return {};", self.expression(value, CONDITIONAL));
				self.line(&text);
			}
		}
	}

	/// Writes an `if`, after `prefix` on its first line. An `else` block that holds one `if` and
	/// nothing else declares nothing, so `else if` keeps its meaning.
	fn if_statement(
		&mut self,
		condition: &Expression,
		then_block: &[Statement],
		else_block: &[Statement],
		prefix: &str,
	) {
		let text = format!(
			"{prefix}if ({}) {{",
			self.expression(condition, CONDITIONAL)
		);
		self.line(&text);
		self.block(then_block);
		match else_block {
			[] => self.line("}"),
			[
				Statement::If {
					condition,
					then_block,
					else_block,
				},
			] => self.if_statement(condition, then_block, else_block, "} else "),
			_ => {
				self.line("} else {");
				self.block(else_block);
				self.line("}");
			}
		}
	}

	/// A jump names its loop only when an inner loop stands between them.
	fn jump(&mut self, keyword: &str, label: Label) {
		if self.loops.last() == Some(&label) {
			self.line(&format!("{keyword};"));
		} else {
			self.line(&format!("{keyword} {};", label_name(label)));
		}
	}

	/// The text of an expression, in parentheses when its precedence is below `minimum`.
	fn expression(&mut self, expression: &Expression, minimum: u8) -> String {
		let (text, precedence) = match expression {
			Expression::Place(place) => (self.place(place), PRIMARY),
			Expression::Copy { place, target } => {
				let source = place
					.value_type(self.program.function(self.function))
					.expect("validated place");
				let text = copy_record(&self.place(place), source, target);
				let precedence = if may_be_none(source, target) {
					AND
				} else {
					PRIMARY
				};
				(text, precedence)
			}
			Expression::Object(fields) if is_tuple(fields.iter().map(|(name, _)| name)) => {
				let items: Vec<_> = fields
					.iter()
					.map(|(_, value)| self.expression(value, CONDITIONAL))
					.collect();
				(format!("[{}]", items.join(", ")), PRIMARY)
			}
			Expression::Object(fields) => {
				// `{name}` when the value is the local of that name, which only a computed key
				// `["__proto__"]` cannot be.
				let fields: Vec<_> = fields
					.iter()
					.map(|(name, value)| match value {
						Expression::Place(place)
							if place.path.is_empty()
								&& name != "__proto__"
								&& self.local(place.local) == name =>
						{
							name.clone()
						}
						_ => property(name, self.expression(value, CONDITIONAL)),
					})
					.collect();
				(format!("{{{}}}", fields.join(", ")), PRIMARY)
			}
			Expression::Integer(value) if *value < 0 => (value.to_string(), UNARY),
			Expression::Integer(value) => (value.to_string(), PRIMARY),
			Expression::Float64(value) if value.value().is_sign_negative() => {
				(value.to_string(), UNARY)
			}
			Expression::Float64(value) => (value.to_string(), PRIMARY),
			Expression::Boolean(value) => (value.to_string(), PRIMARY),
			Expression::String(text) => (quoted(text), PRIMARY),
			Expression::Undefined => ("undefined".into(), PRIMARY),
			// A nested minus must print as -(-x), never --x.
			Expression::Negate(operand) => {
				(format!("-{}", self.expression(operand, PRIMARY)), UNARY)
			}
			Expression::Not(operand) => (format!("!{}", self.expression(operand, UNARY)), UNARY),
			Expression::Binary {
				operator,
				left,
				right,
			} => {
				let (symbol, precedence) = binary_operator(*operator);
				let (left_minimum, right_minimum) = match operator {
					// `a ?? b ?? c` groups from the left, and `&&` or `||` stands in parentheses.
					Operator::Coalesce => match **left {
						Expression::Binary {
							operator: Operator::Coalesce,
							..
						} => (COALESCE, EQUALITY),
						_ => (EQUALITY, EQUALITY),
					},
					Operator::And | Operator::Or => (precedence, precedence),
					_ => (precedence, precedence + 1),
				};
				let left = self.expression(left, left_minimum);
				let right = self.expression(right, right_minimum);
				(format!("{left} {symbol} {right}"), precedence)
			}
			Expression::Conditional {
				condition,
				then_value,
				else_value,
			} => {
				let condition = self.expression(condition, OR);
				// `c ? (d ? e : f) : g` reads better than `c ? d ? e : f : g`.
				let then_value = self.expression(then_value, OR);
				let else_value = self.expression(else_value, CONDITIONAL);
				(
					format!("{condition} ? {then_value} : {else_value}"),
					CONDITIONAL,
				)
			}
			Expression::Call { callee, arguments } => (self.call(*callee, arguments), PRIMARY),
			Expression::Template(parts) => (self.template(parts), PRIMARY),
		};
		if precedence < minimum {
			format!("({text})")
		} else {
			text
		}
	}

	fn call(&mut self, callee: Callee, arguments: &[Expression]) -> String {
		let callee = match callee {
			Callee::Function(function) => self.names.function(function),
			Callee::Builtin(Builtin::ConsoleLog) => "console.log",
			Callee::Builtin(Builtin::ConsoleError) => "console.error",
			Callee::Helper {
				helper,
				explicit_bounds,
			} => {
				*self.helpers.entry(helper).or_default() |= explicit_bounds;
				helpers::name(helper)
			}
			Callee::Stop => {
				self.calls_stop = true;
				"$stop"
			}
			Callee::String => "String",
			Callee::Floor => "Math.floor",
		};
		let arguments: Vec<String> = arguments
			.iter()
			.map(|argument| self.expression(argument, CONDITIONAL))
			.collect();
		format!("{callee}({})", arguments.join(", "))
	}

	/// A template without a value is written as the string it is.
	fn template(&mut self, parts: &[TemplatePart]) -> String {
		match parts {
			[] => return quoted(""),
			[TemplatePart::Text(literal)] => return quoted(literal),
			_ => {}
		}
		let mut text = String::from("`");
		for part in parts {
			match part {
				TemplatePart::Text(literal) => escape(literal, '`', &mut text),
				TemplatePart::Value(value) => {
					let value = self.expression(value, 0);
					text.push_str(&format!("${{{value}}}"));
				}
			}
		}
		text.push('`');
		text
	}
}

/// A spread copies all scalar fields. Override each record with its own copy: an object names it
/// after the spread, and a tuple, whose spread cannot be overridden, lists every item. The
/// receiver decides whether a copy must keep `none`: where it cannot be `none`, the checker
/// proved the record present.
fn copy_record(source: &str, source_type: &Type, target: &Type) -> String {
	// A value of the type `None` is `undefined`: there is nothing to copy.
	let Some(Type::Record(source_fields)) = source_type.present() else {
		return source.to_string();
	};
	let Some(Type::Record(fields)) = target.present() else {
		unreachable!("copy into a record")
	};
	let path = |index| format!("{source}{}", step(fields, index));
	let copies: Vec<Option<String>> = (source_fields.iter().zip(fields).enumerate())
		.map(|(index, (source_field, field))| {
			matches!(field.value_type.present(), Some(Type::Record(_)))
				.then(|| copy_record(&path(index), &source_field.value_type, &field.value_type))
		})
		.collect();
	let copy = if !is_tuple(field_names(fields)) {
		let mut entries = vec![format!("...{source}")];
		for (field, copy) in fields.iter().zip(copies) {
			entries.extend(copy.map(|copy| property(&field.name, copy)));
		}
		format!("{{{}}}", entries.join(", "))
	} else if copies.iter().all(Option::is_none) {
		format!("[...{source}]")
	} else {
		let items: Vec<String> = (copies.into_iter().enumerate())
			.map(|(index, copy)| copy.unwrap_or_else(|| path(index)))
			.collect();
		format!("[{}]", items.join(", "))
	};
	if may_be_none(source_type, target) {
		format!("{source} && {copy}")
	} else {
		copy
	}
}

fn may_be_none(source: &Type, target: &Type) -> bool {
	source.has_none() && target.has_none()
}

fn property(name: &str, value: String) -> String {
	// In an object literal only a computed key makes __proto__ an own property.
	let key = if name == "__proto__" {
		r#"["__proto__"]"#
	} else {
		name
	};
	format!("{key}: {value}")
}

fn binary_operator(operator: Operator) -> (&'static str, u8) {
	match operator {
		Operator::Add | Operator::Concatenate => ("+", ADDITIVE),
		Operator::Subtract => ("-", ADDITIVE),
		Operator::Multiply => ("*", MULTIPLICATIVE),
		Operator::Divide => ("/", MULTIPLICATIVE),
		Operator::Equal => ("===", EQUALITY),
		Operator::NotEqual => ("!==", EQUALITY),
		Operator::Less => ("<", RELATIONAL),
		Operator::LessOrEqual => ("<=", RELATIONAL),
		Operator::Greater => (">", RELATIONAL),
		Operator::GreaterOrEqual => (">=", RELATIONAL),
		Operator::And => ("&&", AND),
		Operator::Or => ("||", OR),
		Operator::Coalesce => ("??", COALESCE),
	}
}

fn label_name(label: Label) -> String {
	format!("loop{}", label.0)
}

/// Whether a `break` or a `continue` aims at the loop `label` from a loop inside it.
fn needs_label(body: &[Statement], label: Label, nested: bool) -> bool {
	body.iter().any(|statement| match statement {
		Statement::Break(target) | Statement::Continue(target) => nested && *target == label,
		Statement::While { body, .. } => needs_label(body, label, true),
		other => other
			.blocks()
			.into_iter()
			.any(|block| needs_label(block, label, nested)),
	})
}

fn mark_assigned(statements: &[Statement], assigned: &mut [bool]) {
	for statement in statements {
		if let Statement::Assign { place, .. } = statement
			&& place.path.is_empty()
		{
			assigned[place.local.index()] = true;
		}
		for block in statement.blocks() {
			mark_assigned(block, assigned);
		}
	}
}

fn quoted(text: &str) -> String {
	let mut quoted = String::from("\"");
	escape(text, '"', &mut quoted);
	quoted.push('"');
	quoted
}

/// Writes `text` inside a literal closed by `quote`. A template also escapes `${`, and `\0`
/// becomes `\x00` before a digit, where strict code reads an octal escape.
fn escape(text: &str, quote: char, output: &mut String) {
	let mut characters = text.chars().peekable();
	while let Some(character) = characters.next() {
		match character {
			'\\' => output.push_str("\\\\"),
			'\n' => output.push_str("\\n"),
			'\r' => output.push_str("\\r"),
			'\t' => output.push_str("\\t"),
			'\0' if characters.peek().is_some_and(char::is_ascii_digit) => output.push_str("\\x00"),
			'\0' => output.push_str("\\0"),
			'$' if quote == '`' && characters.peek() == Some(&'{') => output.push_str("\\$"),
			control if control.is_control() => {
				output.push_str(&format!("\\u{:04x}", control as u32));
			}
			other if other == quote => {
				output.push('\\');
				output.push(other);
			}
			other => output.push(other),
		}
	}
}
