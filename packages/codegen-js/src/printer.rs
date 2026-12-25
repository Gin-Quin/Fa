//! The text of the JavaScript tree: tabs, semicolons, double quotes, braces always, and the
//! parentheses the precedence needs.

use std::collections::BTreeMap;

use fa_ir::{
	Builtin, FloatFunction, FunctionId, Kind, Label, LocalId, Place, Program, Type, field_names,
	is_tuple,
};

use crate::helpers::{self, CAUGHT, FAILURE};
use crate::names::Names;
use crate::tree::{
	Callee, Expression, Function, Helper, Iteration, Module, Operator, Read, Statement,
	TemplatePart,
};

/// The precedence levels of the operators the output uses, from the loosest.
const CONDITIONAL: u8 = 1;
/// `??` is looser than `||` here, so that the two never stand side by side without parentheses,
/// which JavaScript refuses.
const COALESCE: u8 = 2;
const OR: u8 = 3;
const AND: u8 = 4;
const BIT_OR: u8 = 5;
const BIT_XOR: u8 = 6;
const BIT_AND: u8 = 7;
const EQUALITY: u8 = 8;
const RELATIONAL: u8 = 9;
const SHIFT: u8 = 10;
const ADDITIVE: u8 = 11;
const MULTIPLICATIVE: u8 = 12;
const UNARY: u8 = 13;
const PRIMARY: u8 = 14;

pub fn print(module: &Module, program: &Program, names: &Names) -> String {
	let mut printer = Printer {
		rounds_integers: module.rounds_integers,
		program,
		names,
		output: String::new(),
		helpers: BTreeMap::new(),
		calls_stop: false,
		fails: false,
		function: module.top_level.id,
		assigned: Vec::new(),
		references: Vec::new(),
		rebound: Vec::new(),
		loops: Vec::new(),
		depth: 0,
		callbacks: Vec::new(),
	};
	let mut sections = Vec::new();
	if program.functions.iter().any(|f| {
		f.body
			.statements
			.iter()
			.any(|s| matches!(s, fa_ir::Statement::Expose { .. }))
	}) {
		sections.push("const $modules = [];\n".to_string());
	}
	for function in &module.functions {
		printer.function(function);
		sections.push(std::mem::take(&mut printer.output));
	}
	if module.catch_limits {
		printer.line("try {");
		printer.depth += 1;
		printer.entries(module);
		printer.depth -= 1;
		printer.line("} catch (error) {");
		printer.depth += 1;
		printer.line("$limit(error);");
		printer.depth -= 1;
		printer.line("}");
	} else {
		printer.entries(module);
	}
	sections.push(std::mem::take(&mut printer.output));
	if printer.helpers.contains_key(&Helper::CheckedPower)
		|| printer.helpers.contains_key(&Helper::RoundedBigPower)
	{
		printer.helpers.entry(Helper::Power).or_default();
	}
	if printer.helpers.keys().any(|helper| {
		matches!(
			helper,
			Helper::Table | Helper::TablePut | Helper::TableEqual | Helper::KeyIndex
		)
	}) {
		if printer.helpers.contains_key(&Helper::Table) {
			printer.helpers.entry(Helper::TablePut).or_default();
		}
		printer.helpers.entry(Helper::TableEqual).or_default();
		printer.helpers.entry(Helper::KeyIndex).or_default();
	}
	for (&helper, &bounded) in &printer.helpers {
		sections.push(helpers::text(helper, bounded));
	}
	if printer.helpers.keys().any(|helper| helper.checks_result()) {
		sections.push(helpers::overflow(printer.calls_stop));
	}
	if printer.calls_stop {
		sections.push(helpers::stop(!module.tests.is_empty()));
	}
	if printer.fails {
		sections.push(helpers::FAILURE_CLASS.to_string());
	}
	if module.catch_limits {
		sections.push(helpers::LIMIT.to_string());
	}
	sections.retain(|section| !section.is_empty());
	sections.join("\n")
}

/// A direct path with its already evaluated indices. The reference itself
/// allocates no object at run time.
#[derive(Clone)]
struct Reference {
	place: Place,
	indices: Vec<String>,
	present: Option<String>,
}

struct Printer<'program> {
	rounds_integers: bool,
	program: &'program Program,
	names: &'program Names,
	output: String,
	/// The helpers the program calls, each with whether one of its calls passes bounds.
	helpers: BTreeMap<Helper, bool>,
	calls_stop: bool,
	/// Whether the module throws or catches a failure, which needs the class of failures.
	fails: bool,
	/// The function whose statements are printed, with the locals it assigns again and the
	/// labels of the loops around the current statement.
	function: FunctionId,
	assigned: Vec<bool>,
	/// Direct JavaScript destinations, resolved when a borrow is printed.
	references: Vec<Option<Reference>>,
	rebound: Vec<bool>,
	loops: Vec<Label>,
	depth: usize,
	/// Callback parameters replace the local scope while printing an array operation.
	callbacks: Vec<Vec<(String, &'program Type)>>,
}

impl<'program> Printer<'program> {
	fn entries(&mut self, module: &Module) {
		if module.tests.is_empty() {
			self.enter(&module.top_level);
			self.statements(&module.top_level.body);
			return;
		}
		for (index, test) in module.tests.iter().enumerate() {
			self.enter(test);
			self.line(&format!("if (process.argv[2] === \"{index}\") {{"));
			self.block(&test.body);
			self.line("}");
		}
	}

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
		self.references = vec![None; self.assigned.len()];
		self.rebound = vec![false; self.assigned.len()];
		mark_assigned(&function.body, &mut self.assigned, &mut self.rebound);
	}

	fn local(&self, local: LocalId) -> &str {
		self.names.local(self.function, local)
	}

	fn root(&self, local: LocalId) -> (&str, &'program Type) {
		if let Some(bindings) = self.callbacks.last() {
			let (name, value_type) = &bindings[local.index()];
			return (name, value_type);
		}
		(
			self.local(local),
			&self.program.function(self.function).local(local).value_type,
		)
	}

	fn place_type(&self, place: &Place) -> &'program Type {
		place
			.resolve_from(self.root(place.local).1, |_, _| {})
			.expect("validated place")
	}

	fn binding(&self, local: LocalId) -> String {
		self.access(local, false)
	}

	fn access(&self, local: LocalId, writing: bool) -> String {
		if self.callbacks.is_empty()
			&& let Some(reference) = &self.references[local.index()]
		{
			let mut indices = reference.indices.iter();
			let path =
				self.path_with_indices(&reference.place, 0, |_| indices.next().unwrap().clone());
			let target = format!("{}{path}", self.local(reference.place.local));
			if !writing && let Some(present) = &reference.present {
				return format!("({present} ? {target} : undefined)");
			}
			return target;
		}
		self.root(local).0.into()
	}

	fn place(&self, place: &Place) -> String {
		format!("{}{}", self.binding(place.local), self.path(place, 0))
	}

	fn path(&self, place: &Place, skip: usize) -> String {
		self.path_with_indices(place, skip, |index| self.index(index))
	}

	fn index(&self, index: &fa_ir::Operand) -> String {
		match index {
			fa_ir::Operand::Place(index) => self.binding(index.local),
			fa_ir::Operand::Constant(fa_ir::Constant::Integer(number)) => {
				let suffix = if fa_ir::Range::INT53.contains(*number) {
					""
				} else {
					"n"
				};
				format!("{number}{suffix}")
			}
			_ => unreachable!("validated index"),
		}
	}

	fn path_with_indices(
		&self,
		place: &Place,
		mut skip: usize,
		mut index_name: impl FnMut(&fa_ir::Operand) -> String,
	) -> String {
		let mut text = String::new();
		place
			.resolve_from(self.root(place.local).1, |record, step| {
				if skip > 0 {
					skip -= 1;
					return;
				}
				match step {
					fa_ir::PathStep::AsArray | fa_ir::PathStep::AsSet | fa_ir::PathStep::AsMap => {}
					fa_ir::PathStep::Position(position) => {
						if !inline_data(record.value_type) {
							let index = position - record.offset;
							let field = &record.fields[index];
							if field.is_private() {
								text.push_str(&format!("[{}]", quoted(&field.name)));
							} else {
								text.push_str(&fa_ir::step(record.fields, index));
							}
						}
					}
					fa_ir::PathStep::Shared { name, .. } => {
						// Every participating tag carries an inline object.
						if name.starts_with('#') {
							text.push_str(&format!("[{}]", quoted(name)));
						} else {
							text.push('.');
							text.push_str(name);
						}
					}
					fa_ir::PathStep::Index(index) | fa_ir::PathStep::Byte(index) => {
						text.push('[');
						text.push_str(&index_name(index));
						text.push(']');
					}
				}
			})
			.expect("validated place");
		text
	}

	fn parameter(&self, name: &str) -> String {
		self.names
			.parameter(self.function, name, self.callbacks.len())
	}

	/// Parenthesize an expression where a leading brace would open a block.
	fn expression_outside_block(&mut self, value: &Expression) -> String {
		let text = self.expression(value, CONDITIONAL);
		if text.starts_with('{') {
			format!("({text})")
		} else {
			text
		}
	}

	/// The callback operates on an item and, for comparisons, its peer at the same index.
	fn iterate(
		&mut self,
		place: &Place,
		source: String,
		method: &Iteration,
		body: &Expression,
	) -> String {
		let item = self.place_type(place).sequence().unwrap().1;
		if matches!(method, Iteration::Join) && matches!(body, Expression::Place(_)) {
			return format!(r#"{source}.join(", ")"#);
		}
		let parameter = self.parameter("item");
		let mut bindings = vec![(parameter.clone(), item)];
		let parameters = match method {
			Iteration::Every(other) | Iteration::Some(other) => {
				let index = self.parameter("index");
				let peer = format!("{}[{index}]", self.place(other));
				bindings.push((peer, self.place_type(other).array().unwrap().1));
				format!("({parameter}, {index})")
			}
			_ => parameter,
		};
		self.callbacks.push(bindings);
		let text = self.expression_outside_block(body);
		self.callbacks.pop();
		let name = match method {
			Iteration::Join | Iteration::Map => "map",
			Iteration::Every(_) => "every",
			Iteration::Some(_) => "some",
		};
		let mut call = format!("{source}.{name}({parameters} => {text})");
		if matches!(method, Iteration::Join) {
			call.push_str(r#".join(", ")"#);
		}
		call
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

	/// Capture indices at the declaration. The root and inline fields stay
	/// live, including when a later assignment replaces the whole object.
	fn borrow(&mut self, local: LocalId, place: &Place, rebind: bool, guard: Option<&Expression>) {
		let mut reference = self.references[place.local.index()]
			.clone()
			.unwrap_or_else(|| Reference {
				place: place.local.into(),
				indices: Vec::new(),
				present: None,
			});
		// A projection already requires its base to be present. A direct
		// alias of an optional reference snapshots its designation as well.
		if !place.path.is_empty() {
			reference.present = None;
		}
		if let Some(guard) = guard {
			let test = self.expression(guard, CONDITIONAL);
			reference.present = Some(match reference.present {
				Some(previous) => format!("{previous} && {test}"),
				None => test,
			});
		}
		let inherited = reference.indices.len();
		reference.place.path.extend_from_slice(&place.path);
		reference
			.indices
			.extend(place.indices().map(|index| self.index(index)));
		if rebind {
			let previous = self.references[local.index()]
				.as_ref()
				.expect("declared reference");
			let mut targets = previous.indices.clone();
			let mut sources = reference.indices;
			if let Some(name) = &previous.present {
				targets.push(name.clone());
				sources.push(reference.present.unwrap_or_else(|| "true".into()));
			}
			match sources.as_slice() {
				[] => {}
				[value] => self.line(&format!("{} = {value};", targets[0])),
				_ => self.line(&format!(
					"[{}] = [{}];",
					targets.join(", "),
					sources.join(", ")
				)),
			}
			return;
		}
		let mutable = self.rebound[local.index()];
		let keyword = if mutable { "let" } else { "const" };
		if reference.present.is_some() || (mutable && self.root(local).1.has_none()) {
			let name = format!("$present${}", local.0);
			let initial = reference.present.as_deref().unwrap_or("true");
			self.line(&format!("{keyword} {name} = {initial};"));
			reference.present = Some(name);
		}
		for (position, (source, index)) in reference
			.place
			.indices()
			.zip(&mut reference.indices)
			.enumerate()
		{
			let stable = if position < inherited {
				!self.rebound[place.local.index()]
			} else {
				matches!(source, fa_ir::Operand::Constant(_))
			};
			if !mutable && stable {
				continue;
			}
			let name = format!("$index${}${position}", local.0);
			self.line(&format!("{keyword} {name} = {index};"));
			*index = name;
		}
		self.references[local.index()] = Some(reference);
	}

	fn statement(&mut self, statement: &Statement) {
		match statement {
			Statement::Borrow {
				local,
				place,
				rebind,
				guard,
			} => self.borrow(*local, place, *rebind, guard.as_ref()),
			Statement::ClearReference(local) => {
				let name = self.references[local.index()]
					.as_ref()
					.and_then(|r| r.present.as_deref())
					.expect("optional reference");
				self.line(&format!("{name} = false;"));
			}
			Statement::Live {
				local,
				declare,
				value,
			} => {
				let keyword = if *declare { "let " } else { "" };
				self.line(&format!("{keyword}$live${} = {value};", local.0));
			}
			Statement::Drop {
				local,
				destructor,
				conditional,
			} => {
				if *conditional {
					self.line(&format!("if ($live${}) {{", local.0));
					self.depth += 1;
				}
				if let Some(id) = destructor {
					self.line(&format!(
						"{}({});",
						self.names.function(*id),
						self.local(*local)
					));
				}
				self.line(&format!("{} = undefined;", self.local(*local)));
				if *conditional {
					self.depth -= 1;
					self.line("}");
				}
			}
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
				// JavaScript resolves a nested destination before the right side.
				// A removal can shift the very item whose field receives the result.
				let text = self.expression(value, CONDITIONAL);
				let destination =
					format!("{}{}", self.access(place.local, true), self.path(place, 0));
				if let Some(Expression::Place(source)) = value.changed_argument()
					&& source.local == place.local
					&& place.path.len() > source.path.len() + 1
				{
					let result = self.parameter("result");
					self.line("{");
					self.depth += 1;
					self.line(&format!("const {result} = {text};"));
					self.line(&format!("{destination} = {result};"));
					self.depth -= 1;
					self.line("}");
				} else {
					self.line(&format!("{destination} = {text};"));
				}
			}
			Statement::Expression(value) => {
				let text = self.expression_outside_block(value);
				self.line(&format!("{text};"));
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
			Statement::Throw(value) => {
				self.fails = true;
				let value = self.expression(value, CONDITIONAL);
				self.line(&format!("throw new {FAILURE}({value});"));
			}
			Statement::Try { body, handler } => {
				self.fails = true;
				self.line("try {");
				self.block(body);
				self.line(&format!("}} catch ({CAUGHT}) {{"));
				self.depth += 1;
				self.line(&format!("if (!({CAUGHT} instanceof {FAILURE})) {{"));
				self.line(&format!("\tthrow {CAUGHT};"));
				self.line("}");
				self.statements(handler);
				self.depth -= 1;
				self.line("}");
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
			Expression::Caught => (format!("{CAUGHT}.value"), PRIMARY),
			Expression::Place(place) => (self.place(place), PRIMARY),
			Expression::Optional { base, place, start } => {
				let base = self.expression(base, PRIMARY);
				let path = self.path(place, *start);
				(format!("{base}?.{}", path.trim_start_matches('.')), PRIMARY)
			}
			Expression::StringSlice(operands) => {
				let [text, start, end] = operands.as_ref();
				let text = self.expression(text, PRIMARY);
				let start = self.expression(start, CONDITIONAL);
				let end = self.expression(end, CONDITIONAL);
				(format!("{text}.slice({start}, {end})"), PRIMARY)
			}
			Expression::Slice {
				place,
				bounds,
				target,
			} => {
				let start = self.expression(&bounds[0], CONDITIONAL);
				let end = self.expression(&bounds[1], CONDITIONAL);
				let source = format!("{}.slice({start}, {end})", self.place(place));
				let text = match target.as_ref().and_then(Type::array) {
					Some((_, item)) => self.copy_array(place, Some(source), item),
					None => source,
				};
				(text, PRIMARY)
			}
			Expression::Length(value) => (
				format!("{}.length", self.expression(value, PRIMARY)),
				PRIMARY,
			),
			Expression::ReadString {
				read,
				text,
				argument,
			} => {
				let text = self.expression(text, PRIMARY);
				let argument = self.expression(argument, CONDITIONAL);
				let access = match read {
					Read::Unit => format!("{text}[{argument}]"),
					Read::CodeUnit => format!("{text}.charCodeAt({argument})"),
					Read::CodePoint => format!("{text}.codePointAt({argument})"),
					Read::Includes => format!("{text}.includes({argument})"),
					Read::StartsWith => format!("{text}.startsWith({argument})"),
					Read::EndsWith => format!("{text}.endsWith({argument})"),
					Read::IndexOf => format!("{text}.indexOf({argument})"),
					Read::LastIndexOf => format!("{text}.lastIndexOf({argument})"),
				};
				(access, PRIMARY)
			}
			Expression::Iterate {
				place,
				method,
				body,
			} => (
				self.iterate(place, self.place(place), method, body),
				PRIMARY,
			),
			Expression::TableKind(place) => (format!("{}?.$map", self.place(place)), PRIMARY),
			Expression::Tag { place, optional } => {
				let access = if *optional { "?.$t" } else { ".$t" };
				(format!("{}{access}", self.place(place)), PRIMARY)
			}
			Expression::TagIdentifier(name) => (self.names.tag(name).to_string(), PRIMARY),
			Expression::Copy { place, target } => self.copy(place, target),
			Expression::ProjectCall {
				callee,
				target,
				value,
			} => {
				let argument = self.expression(value, CONDITIONAL);
				let parameter = self.parameter("result");
				let source = callee.result(self.program, self.program.function(self.function));
				self.callbacks.push(vec![(parameter.clone(), source)]);
				let (converted, _) = self.copy(&crate::tree::ITEM.into(), target);
				self.callbacks.pop();
				(
					format!("({parameter} => ({converted}))({argument})"),
					PRIMARY,
				)
			}
			Expression::Object(shape, fields)
				if matches!(
					shape.kind(),
					Some(fa_ir::Kind::Tuple | fa_ir::Kind::Set | fa_ir::Kind::Map)
				) =>
			{
				let items: Vec<_> = fields
					.iter()
					.map(|value| self.expression(value, CONDITIONAL))
					.collect();
				let array = format!("[{}]", items.join(", "));
				if shape.key().is_some() {
					self.helpers.entry(Helper::Table).or_default();
					let map = matches!(shape, Type::Map(_));
					return format!("$table({array}, {map})");
				}
				(array, PRIMARY)
			}
			Expression::Object(shape, values) => {
				let fields = self.properties(shape, values);
				(format!("{{{}}}", fields.join(", ")), PRIMARY)
			}
			Expression::MemberName(members, value) => {
				let index = self.expression(value, CONDITIONAL);
				let names = if fa_ir::values_are_positions(members) {
					let names: Vec<_> = members.iter().map(|member| quoted(&member.name)).collect();
					format!("[{}]", names.join(", "))
				} else {
					let fields: Vec<_> = members
						.iter()
						.map(|member| property(&member.value.to_string(), quoted(&member.name)))
						.collect();
					format!("{{{}}}", fields.join(", "))
				};
				(format!("{names}[{index}]"), PRIMARY)
			}
			Expression::BigInt(value) => (
				format!("{value}n"),
				if value.starts_with('-') {
					UNARY
				} else {
					PRIMARY
				},
			),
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
			Expression::TypeOf(operand) => {
				(format!("typeof {}", self.expression(operand, UNARY)), UNARY)
			}
			Expression::Negate(operand) => {
				(format!("-{}", self.expression(operand, PRIMARY)), UNARY)
			}
			Expression::BitNot(operand) => (format!("~{}", self.expression(operand, UNARY)), UNARY),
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

	fn transform(&mut self, operation: fa_ir::StringOperation, arguments: &[Expression]) -> String {
		use fa_ir::StringOperation::*;
		let receiver = self.expression(&arguments[0], PRIMARY);
		let name = match operation {
			Utf8Length => {
				self.helpers.entry(Helper::Utf8Length).or_default();
				return format!("$utf8Length({receiver})");
			}
			Characters => {
				return format!(
					"Array.from(new Intl.Segmenter(\"und\").segment({receiver}), part => part.segment)"
				);
			}
			CodePoints => return format!("Array.from({receiver}, unit => unit.codePointAt(0))"),
			UpperCase => "toUpperCase",
			LowerCase => "toLowerCase",
			Trim => "trim",
			TrimStart => "trimStart",
			TrimEnd => "trimEnd",
			WellFormed => "isWellFormed",
			Split => "split",
			Join => "join",
			Replace => "replace",
			ReplaceAll => "replaceAll",
			Repeat => "repeat",
			PadStart => "padStart",
			PadEnd => "padEnd",
		};
		let mut parameters = Vec::new();
		for (index, argument) in arguments.iter().enumerate().skip(1) {
			let parameter = if index == 2 && matches!(operation, Replace | ReplaceAll) {
				// Pass a function for a dynamic replacement. Its argument is
				// evaluated once even if the search has no matches.
				match argument {
					Expression::String(text) => quoted(&text.replace('$', "$$")),
					value => {
						self.helpers.entry(Helper::Replacement).or_default();
						format!("$replacement({})", self.expression(value, CONDITIONAL))
					}
				}
			} else {
				self.expression(argument, CONDITIONAL)
			};
			parameters.push(parameter);
		}
		format!("{receiver}.{name}({})", parameters.join(", "))
	}

	fn call(&mut self, callee: Callee, arguments: &[Expression]) -> String {
		let binding;
		let callee = match callee {
			Callee::Function(function) => self.names.function(function),
			Callee::Indirect(local) => {
				binding = self.binding(local);
				&binding
			}
			// A test module receives the entry selector from the runner.
			Callee::Arguments if !self.program.tests.is_empty() => return "[]".to_owned(),
			Callee::Arguments => return "process.argv.slice(2)".to_owned(),
			Callee::Module(id) => return format!("$modules[{}]()", id.index()),
			Callee::Expose(id, local) => {
				let ty = &self.program.function(id).result;
				let (snapshot, _) = self.copy(&local.into(), ty);
				return format!("$modules[{}] = () => ({snapshot})", id.index());
			}
			Callee::Bind(function) => {
				let name = self.names.function(function);
				if arguments.is_empty() {
					return name.to_owned();
				}
				let mut captures = vec!["undefined".to_owned()];
				for argument in arguments {
					captures.push(self.expression(argument, CONDITIONAL));
				}
				return format!(
					"{}.bind({})",
					self.names.function(function),
					captures.join(", ")
				);
			}
			Callee::Transform(operation) => return self.transform(operation, arguments),
			Callee::Builtin(Builtin::ConsoleLog) => "console.log",
			Callee::Builtin(Builtin::ConsoleError) => "console.error",
			Callee::Builtin(Builtin::TablePut) => {
				self.helpers.entry(Helper::TablePut).or_default();
				helpers::name(Helper::TablePut)
			}
			Callee::Builtin(method) => {
				let receiver = self.expression(&arguments[0], PRIMARY);
				let mut argument = |index| self.expression(&arguments[index], CONDITIONAL);
				return match method {
					Builtin::ArrayPush => format!("{receiver}.push({})", argument(1)),
					Builtin::ArrayInsert => {
						format!("{receiver}.splice({}, 0, {})", argument(1), argument(2))
					}
					Builtin::ArrayDelete => format!("{receiver}.splice({}, 1)", argument(1)),
					Builtin::ArrayTake | Builtin::TableTake => {
						format!("{receiver}.splice({}, 1)[0]", argument(1))
					}
					Builtin::ArrayPop => format!("{receiver}.pop()"),
					Builtin::ArrayReverse => format!("{receiver}.reverse()"),
					// Relational comparisons cover exact integers and UTF-16
					// strings. Equivalent values keep their order and NaNs go last.
					Builtin::ArraySort => format!(
						"{receiver}.sort((a, b) => a < b ? -1 : a > b ? 1 : Number.isNaN(a) - Number.isNaN(b))"
					),
					_ => unreachable!("array method"),
				};
			}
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
			Callee::Exit => "process.exit",
			Callee::String => "String",
			Callee::Number => "Number",
			Callee::BigInt => "BigInt",
			Callee::AsIntN => "BigInt.asIntN",
			Callee::AsUintN => "BigInt.asUintN",
			Callee::IsArray => "Array.isArray",
			Callee::IsBytes => "ArrayBuffer.isView",
			Callee::ToBytes => "Uint8Array.from",
			Callee::BytesToArray => "Array.from",
			Callee::FloatFunction(function) => match function {
				FloatFunction::Floor => "Math.floor",
				FloatFunction::Ceiling => "Math.ceil",
				FloatFunction::Truncate => "Math.trunc",
				FloatFunction::Round => {
					self.helpers.entry(Helper::Round).or_default();
					helpers::name(Helper::Round)
				}
				FloatFunction::SquareRoot => "Math.sqrt",
				FloatFunction::Absolute => "Math.abs",
				FloatFunction::IsNan => "Number.isNaN",
				FloatFunction::IsFinite => "Number.isFinite",
			},
			Callee::Minimum => "Math.min",
			Callee::Maximum => "Math.max",
			Callee::Power => "Math.pow",
			Callee::RoundToFloat32 => "Math.fround",
			Callee::FromCodePoint => "String.fromCodePoint",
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

	fn properties(&mut self, shape: &Type, values: &[Expression]) -> Vec<String> {
		let mut entries = Vec::new();
		if let Type::Tagged(member) = shape {
			entries.push(format!("$t: {}", self.names.tag(&member.tag)));
			if inline_data(shape) {
				match &values[0] {
					Expression::Object(data, fields) => {
						entries.extend(self.properties(data, fields))
					}
					value => entries.push(format!("...{}", self.expression(value, CONDITIONAL))),
				}
				return entries;
			}
		}
		let fields = shape.fields().expect("record literal");
		// `{name}` when the value is the local of that name, which only a computed key
		// `["__proto__"]` cannot be.
		entries.extend(
			fields
				.iter()
				.map(|field| &field.name)
				.zip(values)
				.map(|(name, value)| match value {
					Expression::Place(place)
						if place.path.is_empty()
							&& name != "__proto__"
							&& self.binding(place.local) == *name =>
					{
						name.clone()
					}
					_ => property(name, self.expression(value, CONDITIONAL)),
				}),
		);

		entries
	}

	fn copy(&mut self, place: &Place, target: &Type) -> (String, u8) {
		let source_type = self.place_type(place);
		let source = self.place(place);
		let mut scalar = source_type
			.shared(target)
			.filter(|(member, _)| member.fields().is_none());
		let first = scalar.next();
		let only_none = matches!(first, Some((Type::None, _))) && scalar.next().is_none();
		let mut result = first.map(|_| {
			let scalar = crate::translate::assigned(
				Expression::Place(place.clone()),
				source_type,
				target,
				self.rounds_integers,
			);
			(self.expression(&scalar, PRIMARY), PRIMARY)
		});
		for (given, expected) in crate::tree::copied_records(source_type, target) {
			let copy = self.copy_record(place, given, expected);
			result = Some(match result {
				None => (copy, PRIMARY),
				Some((_, PRIMARY)) if only_none => (format!("{source} && {copy}"), AND),
				Some((other, precedence)) if other == copy => (other, precedence),
				Some((other, _)) => {
					let test = crate::translate::test_kind(place, source_type, given.kind());
					let condition = self.expression(&test, OR);
					(format!("{condition} ? {copy} : {other}"), CONDITIONAL)
				}
			});
		}
		result.unwrap_or((source, PRIMARY))
	}

	fn copy_array(&mut self, place: &Place, slice: Option<String>, target: &Type) -> String {
		let (_, item) = self.place_type(place).sequence().unwrap();
		if crate::tree::copied_records(item, target).next().is_none()
			&& !crate::translate::converts_number(item, target)
		{
			return slice.unwrap_or_else(|| format!("[...{}]", self.place(place)));
		}
		let body = Expression::Copy {
			place: crate::tree::ITEM.into(),
			target: target.clone(),
		};
		self.iterate(
			place,
			slice.unwrap_or_else(|| self.place(place)),
			&Iteration::Map,
			&body,
		)
	}

	/// Spread equal fields unless a tuple needs nested copies.
	fn copy_record(
		&mut self,
		place: &Place,
		given: fa_ir::Record,
		expected: fa_ir::Record,
	) -> String {
		if *expected.value_type == Type::Bytes {
			return format!("{}.slice()", self.place(place));
		}
		if let Some(target) = expected.value_type.sequence_item() {
			let mut selected = place.clone();
			selected
				.path
				.push(fa_ir::PathStep::for_sequence(given.value_type).unwrap());
			let copy = self.copy_array(&selected, None, target);
			if expected.value_type.key().is_some() {
				let map = matches!(expected.value_type, Type::Map(_));
				return format!("Object.assign({copy}, {{ $map: {map} }})");
			}
			return copy;
		}
		let mut data;
		let tag = given.value_type.kind();
		let (place, given, expected) = if inline_data(given.value_type) {
			data = place.clone();
			data.push_field(given.offset);
			(
				&data,
				given.fields[0].value_type.record().unwrap(),
				expected.fields[0].value_type.record().unwrap(),
			)
		} else {
			(place, given, expected)
		};
		let source = self.place(place);
		let fields = expected.fields;
		let source_fields = given.fields;
		let tuple = is_tuple(field_names(fields));
		let is_record = |field: &fa_ir::Field| field.value_type.records().next().is_some();
		let spread = fields == source_fields && !(tuple && fields.iter().any(is_record));
		let mut entries = Vec::new();
		if spread {
			entries.push(format!("...{source}"));
		} else if let Some(Kind::Tagged(name)) = tag {
			entries.push(format!("$t: {}", self.names.tag(name)));
		}
		for (index, field) in fields.iter().enumerate() {
			if spread && !is_record(field) {
				continue;
			}
			let position = field
				.position_in(source_fields, index)
				.expect("validated field");
			let mut path = place.clone();
			path.push_field(given.offset + position);
			let value = self.copy(&path, &field.value_type).0;
			entries.push(if tuple {
				value
			} else {
				property(&field.name, value)
			});
		}
		let entries = entries.join(", ");
		if tuple {
			format!("[{entries}]")
		} else {
			format!("{{{entries}}}")
		}
	}
}

/// Object data shares its enclosing object's fields. All other data uses the field `value`.
fn inline_data(shape: &Type) -> bool {
	matches!(shape, Type::Tagged(member) if member.data().and_then(Type::kind) == Some(Kind::Object))
}

fn property(name: &str, value: String) -> String {
	if name.starts_with('#') {
		return format!("{}: {value}", quoted(name));
	}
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
		Operator::BitAnd => ("&", BIT_AND),
		Operator::BitOr => ("|", BIT_OR),
		Operator::BitXor => ("^", BIT_XOR),
		Operator::ShiftLeft => ("<<", SHIFT),
		Operator::ShiftRight => (">>", SHIFT),
		Operator::UnsignedShiftRight => (">>>", SHIFT),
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

fn mark_assigned(statements: &[Statement], assigned: &mut [bool], rebound: &mut [bool]) {
	for statement in statements {
		if let Statement::ClearReference(local)
		| Statement::Borrow {
			local,
			rebind: true,
			..
		} = statement
		{
			rebound[local.index()] = true;
		}
		if let Statement::Drop { local, .. } = statement {
			assigned[local.index()] = true;
		}
		if let Statement::Borrow { place, .. } | Statement::Assign { place, .. } = statement
			&& place.path.is_empty()
		{
			assigned[place.local.index()] = true;
		}
		for block in statement.blocks() {
			mark_assigned(block, assigned, rebound);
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
