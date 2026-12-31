use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::{self, Display, Formatter, Write};

use crate::walk::{Step, walk};
use crate::*;

fn permission(ownership: Ownership, is_shared: bool, observed: &'static str) -> impl Display {
	let permission = match ownership {
		Ownership::Borrowed => "",
		Ownership::View => "view ",
		Ownership::Mutable if is_shared => "mut shared ",
		Ownership::Mutable => "mut ",
		Ownership::Owned => "own ",
	};
	fmt::from_fn(move |output| write!(output, "{permission}{observed}"))
}

fn observed(is_followed: bool, is_live: bool) -> &'static str {
	match (is_live, is_followed) {
		(true, _) => "live ",
		(false, true) => "followed ",
		(false, false) => "",
	}
}

impl Display for Type {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		match self {
			Type::Recursive(edge) => write!(output, "Rec<{}>", edge.key()),
			Type::Selection(selection) => {
				let prefix = if selection.optional { "Optional" } else { "" };
				write!(
					output,
					"{prefix}Selection<{}, {}>",
					selection.owner, selection.item
				)
			}
			Type::Function(signature) => {
				let mode = if signature.is_async { "async " } else { "" };
				write!(output, "Function<{mode}(")?;
				for (position, parameter) in signature.parameters.iter().enumerate() {
					if position > 0 {
						output.write_str(", ")?;
					}
					let observed = observed(parameter.is_followed, false);
					let permission = permission(parameter.ownership, false, observed);
					write!(output, "{permission}{}", parameter.value_type)?;
				}
				write!(output, "): {}", signature.result)?;
				if let Some(errors) = &signature.errors {
					write!(output, " throws {errors}")?;
				}
				output.write_str(">")
			}
			Type::Task(task) => {
				write!(output, "Task<{}", task.result)?;
				if let Some(errors) = &task.errors {
					write!(output, " throws {errors}")?;
				}
				output.write_str(">")
			}
			Type::Array(item, storage) => match storage {
				ArrayStorage::Dynamic => write!(output, "Array<{item}>"),
				ArrayStorage::Growing => write!(output, "GrowingArray<{item}>"),
				ArrayStorage::Pool => write!(output, "Pool<{item}>"),
				ArrayStorage::Columnar => write!(output, "Columnar<{item}>"),
				ArrayStorage::Inline(capacity) => write!(output, "InlineArray<{item}, {capacity}>"),
			},
			Type::Set(item) => write!(output, "Set<{item}>"),
			Type::Cell(cell) => {
				let contents = &cell.contents.value_type;
				match &cell.worker {
					Some(name) => write!(output, "Worker<{}, {contents}>", Quoted(name)),
					None => write!(output, "Cell<{contents}>"),
				}
			}
			Type::Map(item) => match item.fields() {
				Some([key, value]) => {
					write!(output, "Map<{}, {}>", key.value_type, value.value_type)
				}
				_ => write!(output, "Map<{item}>"),
			},
			Type::Observer => output.write_str("Observer"),
			Type::Source => output.write_str("Source"),
			Type::Pointer => output.write_str("Pointer"),
			Type::BigInt => output.write_str("BigInt"),
			Type::Float32 => output.write_str("Float32"),
			Type::Float64 => output.write_str("Float64"),
			Type::Percentage => output.write_str("Percentage"),
			Type::Boolean => output.write_str("Boolean"),
			Type::String => output.write_str("String"),
			Type::Bytes => output.write_str("Bytes"),
			Type::Void => output.write_str("Void"),
			Type::Never => output.write_str("Never"),
			Type::None => output.write_str("None"),
			Type::Fields(paths) if paths.is_empty() => output.write_str("Fields { }"),
			Type::Fields(paths) => write!(output, "Fields {{ {} }}", paths.join(", ")),
			Type::Enumeration(members) => {
				let pinned = !values_are_positions(members);
				output.write_str("Enum {")?;
				for (index, member) in members.iter().enumerate() {
					if index > 0 {
						output.write_str(",")?;
					}
					write!(output, " {}", member.name)?;
					if pinned {
						write!(output, " = {}", member.value)?;
					}
				}
				output.write_str(" }")
			}
			Type::Record(fields) if is_tuple(field_names(fields)) => {
				output.write_str("(")?;
				for (index, field) in fields.iter().enumerate() {
					if index > 0 {
						output.write_str(", ")?;
					}
					write!(output, "{}", field.value_type)?;
				}
				output.write_str(")")
			}
			Type::Record(fields) => {
				output.write_str("{")?;
				for (index, field) in fields.iter().enumerate() {
					if index > 0 {
						output.write_str(",")?;
					}
					let state = if field.is_state { "state " } else { "" };
					write!(output, " {state}{}: {}", field.name, field.value_type)?;
				}
				output.write_str(" }")
			}
			Type::Tagged(member) => {
				output.write_str(&member.tag)?;
				if let Some(data) = member.data() {
					let prefix = if member.is_transparent() { "= " } else { "" };
					write!(output, "({prefix}{data})")?;
				}
				Ok(())
			}
			Type::Union(types) => {
				if let [member, Type::None] = &**types {
					return write!(output, "{member}?");
				}
				for (index, member) in types.iter().enumerate() {
					if index > 0 {
						output.write_str(" | ")?;
					}
					write!(output, "{member}")?;
				}
				Ok(())
			}
			Type::Integer(range) => {
				for (name, named) in Range::NAMED {
					if *range == named {
						return output.write_str(name);
					}
				}
				let name = if range.wide { "WideInteger" } else { "Integer" };
				write!(output, "{name}<{}, {}>", range.minimum, range.maximum)
			}
		}
	}
}

impl Display for Float64 {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		match self.value() {
			f64::INFINITY => output.write_str("Infinity"),
			f64::NEG_INFINITY => output.write_str("-Infinity"),
			value => write!(output, "{value:?}"),
		}
	}
}

struct Quoted<'text>(&'text str);

impl Display for Quoted<'_> {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		output.write_char('"')?;
		for character in self.0.chars() {
			match fa_operations::text::escape(character) {
				Some(escaped) => output.write_str(escaped)?,
				None if character.is_control() => write!(output, "\\u{{{:x}}}", character as u32)?,
				None => output.write_char(character)?,
			}
		}
		output.write_char('"')
	}
}

impl Display for Location {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		if let Some(file) = &self.file {
			write!(output, "{} ", Quoted(file))?;
		}
		write!(output, "{}:{}", self.line, self.column)
	}
}

impl Display for Overflow {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		match self {
			Self::Impossible => Ok(()),
			Self::Wrap => output.write_str(" or wrap"),
			Self::Saturate => output.write_str(" or saturate"),
			Self::None => output.write_str(" or none"),
			Self::Round => output.write_str(" or round"),
			Self::Stop {
				type_name,
				location,
			} => write!(output, " or stop {} at {location}", Quoted(type_name)),
		}
	}
}

impl Display for Program {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		let mut file = self.functions.first().map(|function| &function.file);
		if let Some(first) = file {
			writeln!(output, "file {}", Quoted(first))?;
		}
		let names = ShortNames::of(self);
		for (index, ty) in self.layouts.definitions().enumerate() {
			writeln!(output, "layout {index} = {}", names.shorten(ty))?;
		}
		for (index, ty) in self.modules.iter().enumerate() {
			writeln!(output, "module {index}: {}", names.shorten(ty))?;
		}
		writeln!(output, "entry {}", self.function_name(self.entry))?;
		for test in &self.tests {
			let mode = match test.mode {
				TestMode::Run => "",
				TestMode::Skip => " skip",
				TestMode::Only => " only",
			};
			writeln!(
				output,
				"test{mode} {} {} at {}",
				Quoted(&test.name),
				self.function_name(test.function),
				test.location
			)?;
		}
		for function in &self.functions {
			writeln!(output)?;
			if file != Some(&function.file) {
				file = Some(&function.file);
				writeln!(output, "file {}", Quoted(&function.file))?;
			}
			Printer {
				program: self,
				names: &names,
				function,
			}
			.print(output)?;
		}
		Ok(())
	}
}

impl Program {
	fn function_name(&self, identifier: FunctionId) -> String {
		self.functions.get(identifier.index()).map_or_else(
			|| format!("<function {}>", identifier.0),
			|function| function.name.clone(),
		)
	}
}

/// The keys of a program are numbers that nobody reads. The text numbers the layouts from 0 and
/// keeps the number of a tag only when two declarations share its label.
struct ShortNames<'program> {
	layouts: &'program Layouts,
	tags: HashMap<String, String>,
}

impl<'program> ShortNames<'program> {
	fn of(program: &'program Program) -> Self {
		let mut found = BTreeSet::new();
		let functions = program.functions.iter().flat_map(|function| {
			let locals = function.locals.iter().map(|local| &local.value_type);
			locals.chain([&function.result]).chain(&function.errors)
		});
		for ty in (program.layouts.definitions())
			.chain(&program.modules)
			.chain(functions)
		{
			tags(&mut ty.clone(), &mut found);
		}
		let mut declarations: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
		let mut short = HashMap::new();
		for tag in &found {
			let (label, declaration) = tag.split_once('%').unwrap_or((tag, ""));
			let owner = label.rsplit_once('.').map_or(label, |(owner, _)| owner);
			let known = declarations.entry(owner).or_default();
			let number = known.iter().position(|&other| other == declaration);
			let number = number.unwrap_or_else(|| {
				known.push(declaration);
				known.len() - 1
			});
			let name = match number {
				0 => label.to_owned(),
				number => format!("{label}%{number}"),
			};
			short.insert(tag.clone(), name);
		}
		Self {
			layouts: &program.layouts,
			tags: short,
		}
	}

	fn tag<'a>(&'a self, tag: &'a str) -> &'a str {
		self.tags.get(tag).map_or(tag, String::as_str)
	}

	fn shorten(&self, ty: &Type) -> Type {
		let mut ty = ty.clone();
		self.rename(&mut ty);
		ty
	}

	fn rename(&self, ty: &mut Type) {
		match ty {
			Type::Recursive(edge) => {
				let position = self.layouts.position(edge.key());
				*ty = (self.layouts).reference(position.map_or(edge.key(), |index| index as u64));
			}
			Type::Tagged(member) => member.rename(self.tag(&member.tag).to_owned()),
			_ => {}
		}
		ty.each_part(&mut |part| self.rename(part));
	}
}

fn tags(ty: &mut Type, found: &mut BTreeSet<String>) {
	if let Type::Tagged(member) = ty {
		found.insert(member.tag.clone());
	}
	ty.each_part(&mut |part| tags(part, found));
}

struct Printer<'program> {
	program: &'program Program,
	names: &'program ShortNames<'program>,
	function: &'program Function,
}

impl Printer<'_> {
	fn print(&self, output: &mut Formatter<'_>) -> fmt::Result {
		let function = self.function;
		let mode = if function.is_async { "async " } else { "" };
		write!(output, "{mode}function {}(", function.name)?;
		for (index, parameter) in function
			.locals
			.iter()
			.take(function.parameter_count)
			.enumerate()
		{
			if index > 0 {
				output.write_str(", ")?;
			}
			write!(
				output,
				"{}{}: {}",
				permission(
					parameter.ownership,
					parameter.is_shared,
					observed(parameter.is_followed, parameter.is_live)
				),
				parameter.name,
				self.names.shorten(&parameter.value_type)
			)?;
		}
		write!(output, "): {}", self.names.shorten(&function.result))?;
		if let Some(errors) = &function.errors {
			write!(output, " throws {}", self.names.shorten(errors))?;
		}
		if let Some(foreign) = function.foreign() {
			return self.foreign(output, foreign);
		}
		writeln!(output, " {{")?;
		let mut indent = String::from("\t");
		for step in walk(&function.body) {
			match step {
				Step::Statement(statement) => {
					write!(output, "{indent}")?;
					self.statement(output, statement)?;
					writeln!(output)?;
					if matches!(
						statement,
						Statement::If { .. } | Statement::Loop { .. } | Statement::Catch { .. }
					) {
						indent.push('\t');
					}
				}
				Step::Else(block) => {
					if !block.statements.is_empty() {
						indent.pop();
						writeln!(output, "{indent}}} else {{")?;
						indent.push('\t');
					}
				}
				Step::Handler(error) => {
					indent.pop();
					write!(output, "{indent}}} catch {}", self.name(error))?;
					self.annotation(output, error)?;
					writeln!(output, " {{")?;
					indent.push('\t');
				}
				Step::End => {
					indent.pop();
					writeln!(output, "{indent}}}")?;
				}
			}
		}
		writeln!(output, "}}")
	}

	fn foreign(&self, output: &mut Formatter<'_>, foreign: &Foreign) -> fmt::Result {
		output.write_str(" foreign ")?;
		match &foreign.code {
			ForeignCode::Symbol(name) => write!(output, "symbol {name}")?,
			ForeignCode::Read => output.write_str("read")?,
			ForeignCode::Write => output.write_str("write")?,
			ForeignCode::Offset(item) => write!(output, "offset<{}>", self.names.shorten(item))?,
			ForeignCode::Copy => output.write_str("copy")?,
			ForeignCode::Text => output.write_str("text")?,
		}
		let arguments = foreign.arguments.iter().map(|passing| match *passing {
			Passing::Value => "value".to_owned(),
			Passing::Address => "address".to_owned(),
			Passing::Items => "items".to_owned(),
			Passing::Text => "text".to_owned(),
			Passing::Code(function) => format!("code {}", self.program.function_name(function)),
		});
		writeln!(output, "({})", arguments.collect::<Vec<_>>().join(", "))
	}

	fn statement(&self, output: &mut Formatter<'_>, statement: &Statement) -> fmt::Result {
		match statement {
			Statement::Expose { local, module } => {
				write!(
					output,
					"expose {} as module {}",
					self.name(*local),
					module.0
				)
			}
			Statement::Resolve {
				local,
				owner,
				selection,
				rebind,
			} => {
				if *rebind {
					write!(output, "reselect {}", self.name(*local))?;
				} else {
					write!(output, "resolve {}", self.name(*local))?;
					self.annotation(output, *local)?;
				}
				write!(
					output,
					" = {} from {}",
					self.place(owner),
					self.operand(selection)
				)
			}
			Statement::ClearReference(local) => {
				write!(output, "reborrow {} = none", self.name(*local))
			}
			Statement::Borrow {
				local,
				place,
				guard,
			}
			| Statement::Reborrow {
				local,
				place,
				guard,
			} => {
				if matches!(statement, Statement::Borrow { .. }) {
					write!(output, "borrow {}", self.name(*local))?;
					self.annotation(output, *local)?;
				} else {
					write!(output, "reborrow {}", self.name(*local))?;
				}
				match guard {
					Some(guard) => write!(
						output,
						" = guarded({}, {})",
						self.operand(guard),
						self.place(place)
					),
					None => write!(output, " = {}", self.place(place)),
				}
			}
			Statement::Defer { local, destructor } => write!(
				output,
				"defer_drop({}, {})",
				self.name(*local),
				self.program.function_name(*destructor)
			),
			Statement::DeferDrain => output.write_str("defer_drain()"),
			Statement::DeferChild { place, destructor } => write!(
				output,
				"defer_child({}, {})",
				self.place(place),
				self.program.function_name(*destructor)
			),
			Statement::Finalize { place, destructor } => write!(
				output,
				"finalize({}, {})",
				self.place(place),
				self.program.function_name(*destructor)
			),
			Statement::Drop {
				local,
				destructor,
				conditional,
			} => {
				let operation = if *conditional { "drop_if_live" } else { "drop" };
				write!(output, "{operation}({}", self.name(*local))?;
				if let Some(id) = destructor {
					write!(output, ", {}", self.program.function_name(*id))?;
				}
				output.write_str(")")
			}
			Statement::Declare { local, value } => {
				let declared = self.function.locals.get(local.index());
				let keyword = match declared.map(|local| local.ownership) {
					Some(Ownership::Mutable) => "mut",
					Some(Ownership::View) => "view",
					_ if declared.is_some_and(|local| local.is_static) => "static",
					_ => "local",
				};
				let is_state = declared.is_some_and(|local| local.is_state);
				let state = if is_state { "state " } else { "" };
				write!(output, "{keyword} {state}{}", self.name(*local))?;
				self.annotation(output, *local)?;
				if let Some(value) = value {
					write!(output, " = {}", self.value(value))?;
				}
				Ok(())
			}
			Statement::Assign { place, value } => {
				write!(output, "{} = {}", self.place(place), self.value(value))
			}
			Statement::Call(call) => output.write_str(&self.call(call)),
			Statement::Start(start) => output.write_str(&self.start(start)),
			Statement::Read(path) => write!(output, "read({})", self.source(path)),
			Statement::Change(path) => write!(output, "change({})", self.source(path)),
			Statement::If { condition, .. } => write!(output, "if {} {{", self.operand(condition)),
			Statement::Loop {
				label, parallel, ..
			} => {
				write!(output, "loop @{} ", label.0)?;
				if let Some(parallel) = parallel {
					let [counter, end] = [parallel.counter, parallel.end].map(|id| self.name(id));
					let to = if parallel.is_inclusive {
						"through"
					} else {
						"to"
					};
					write!(output, "parallel({counter} {to} {end}")?;
					if let Some(threads) = parallel.threads {
						write!(output, ", {}", self.name(threads))?;
					}
					output.write_str(") ")?;
				}
				output.write_str("{")
			}
			Statement::Break(label) => write!(output, "break @{}", label.0),
			Statement::Continue(label) => write!(output, "continue @{}", label.0),
			Statement::Return(None) => output.write_str("return"),
			Statement::Return(Some(operand)) => write!(output, "return {}", self.operand(operand)),
			Statement::Stop { reason, location } => {
				write!(output, "stop {} at {location}", Quoted(reason))
			}
			Statement::AssertionFailed(assertion) => write!(
				output,
				"assertion_failed {}({}) at {}",
				Quoted(&assertion.text),
				self.arguments(&assertion.operands),
				assertion.location
			),
			Statement::Throw(operand) => write!(output, "throw {}", self.operand(operand)),
			Statement::Catch { .. } => output.write_str("do {"),
		}
	}

	/// The type of a local after its name.
	fn annotation(&self, output: &mut Formatter<'_>, local: LocalId) -> fmt::Result {
		match self.function.locals.get(local.index()) {
			Some(local) => write!(output, ": {}", self.names.shorten(&local.value_type)),
			None => Ok(()),
		}
	}

	fn name(&self, identifier: LocalId) -> String {
		self.function.locals.get(identifier.index()).map_or_else(
			|| format!("<local {}>", identifier.0),
			|local| local.name.clone(),
		)
	}

	fn place(&self, place: &Place) -> String {
		let mut text = self.name(place.local);
		let selected = place.resolve(self.function, |record, step| match step {
			PathStep::Position(position) => match record.kind() {
				Kind::Tagged(tag) => text.push_str(&format!("[{}]", self.names.tag(tag))),
				_ => text.push_str(&record.step(position - record.offset)),
			},
			PathStep::Shared { tags, name } => {
				let tags: Vec<_> = tags.iter().map(|tag| self.names.tag(tag)).collect();
				text.push_str(&format!("[{}].{name}", tags.join("|")))
			}
			PathStep::AsArray => text.push_str("[as:array]"),
			PathStep::AsSet => text.push_str("[as:set]"),
			PathStep::AsMap => text.push_str("[as:map]"),
			PathStep::Contents => text.push_str("[contents]"),
			PathStep::View(bounds) => text.push_str(&format!(
				"[view:{}:{}]",
				self.operand(&bounds[0]),
				self.operand(&bounds[1])
			)),
			PathStep::Byte(index) => text.push_str(&format!("[byte:{}]", self.operand(index))),
			PathStep::Index(index) => text.push_str(&format!("[{}]", self.operand(index))),
		});
		if selected.is_none() && !place.path.is_empty() {
			text.push_str(".<missing field>");
		}
		text
	}

	fn operand(&self, operand: &Operand) -> String {
		match operand {
			Operand::Constant(Constant::Boolean(value)) => value.to_string(),
			Operand::Constant(Constant::Integer(value)) => value.to_string(),
			Operand::Constant(Constant::BigInt(value)) => format!("{value}n"),
			Operand::Constant(Constant::Float64(value)) => value.to_string(),
			Operand::Constant(Constant::String(value)) => Quoted(value).to_string(),
			Operand::Constant(Constant::None) => "none".into(),
			Operand::Copy(place) => format!("copy({})", self.place(place)),
			Operand::Move(place) => format!("move({})", self.place(place)),
			Operand::Forward(place) => format!("forward({})", self.place(place)),
			Operand::Borrow(place) => format!("borrow({})", self.place(place)),
			Operand::Gather(parts) => {
				let parts = parts
					.iter()
					.map(|part| {
						let slot = self.place(&part.place);
						if part.spread {
							format!("spread({slot})")
						} else {
							slot
						}
					})
					.collect::<Vec<_>>()
					.join(", ");
				format!("gather({parts})")
			}
			Operand::Place(place) => {
				let name = self.place(place);
				if super::is_named_float(&name) {
					format!("@{name}")
				} else {
					name
				}
			}
		}
	}

	fn call(&self, call: &Call) -> String {
		let name = match call.callee {
			Callee::Function(identifier) => self.program.function_name(identifier),
			Callee::Indirect(local) => format!("@{}", self.name(local)),
			Callee::Builtin(builtin) => builtin.to_string(),
		};
		let keyword = if call.blocks { "block" } else { "call" };
		format!("{keyword} {name}({})", self.arguments(&call.arguments))
	}

	fn start(&self, start: &Start) -> String {
		let name = self.program.function_name(start.function);
		let keyword = if start.is_action { "act" } else { "start" };
		let mut text = format!("{keyword} {name}({})", self.arguments(&start.arguments));
		if let Some(destructor) = start.destructor {
			text.push_str(" finalize ");
			text.push_str(&self.program.function_name(destructor));
		}
		text
	}

	fn source(&self, path: &SourcePath) -> String {
		let mut text = self.place(&path.source);
		for step in &path.steps {
			text.push_str(", ");
			match step {
				SourceStep::Field(name) => text.push_str(&Quoted(name).to_string()),
				SourceStep::Length => text.push_str("length"),
				SourceStep::Items => text.push_str("items"),
				SourceStep::Item(item) => text.push_str(&format!("item({})", self.operand(item))),
				SourceStep::Present => text.push_str("present"),
			}
		}
		text
	}

	fn arguments(&self, arguments: &[Operand]) -> String {
		arguments
			.iter()
			.map(|argument| self.operand(argument))
			.collect::<Vec<_>>()
			.join(", ")
	}

	fn value(&self, value: &Value) -> String {
		match value {
			Value::Use(operand) => self.operand(operand),
			Value::Select(None) => "absent()".to_owned(),
			Value::Select(Some(source)) => {
				let place = self.place(&source.place);
				let place = if let Some(guard) = &source.guard {
					format!("guarded({}, {place})", self.operand(guard))
				} else {
					place
				};
				format!("select({}, {place})", self.place(&source.owner))
			}
			Value::Arguments => "arguments()".to_owned(),
			Value::Observer => "observer()".to_owned(),
			Value::Source(None) => "source()".to_owned(),
			Value::Source(Some(path)) => format!("source({})", self.source(path)),
			Value::SourceAmong(places) => {
				let places = Vec::from_iter(places.iter().map(|place| self.place(place)));
				format!("source_among({})", places.join(", "))
			}
			Value::Module(id) => format!("module {}", id.0),
			Value::Closure(id, captures) => format!(
				"closure {}({})",
				self.program.function_name(*id),
				self.arguments(captures)
			),
			Value::Is(operand, member) => {
				let member = self.names.shorten(member);
				format!("is({}, {member})", self.operand(operand))
			}
			Value::Tag(tag, Some(data)) => {
				format!("tag({}, {})", self.names.tag(tag), self.operand(data))
			}
			Value::Tag(tag, None) => format!("tag({})", self.names.tag(tag)),
			Value::Transform(operation, operands) => {
				format!("{operation}({})", self.arguments(operands))
			}
			Value::Slice(operands) => format!("slice({})", self.arguments(operands.as_ref())),
			Value::Array(items) => format!("array({})", self.arguments(items)),
			Value::Record(fields) => {
				let items = fields
					.values
					.iter()
					.enumerate()
					.map(|(index, operand)| {
						let value = self.operand(operand);
						match fields.origin(index) {
							FieldOrigin::Written => value,
							FieldOrigin::Default => format!("default({value})"),
							FieldOrigin::Spread => format!("spread({value})"),
						}
					})
					.collect::<Vec<_>>();
				format!("record({})", items.join(", "))
			}
			Value::Call(call) => self.call(call),
			Value::Start(start) => self.start(start),
			Value::Unary {
				operator,
				operand,
				overflow,
			} => {
				format!("{operator}({}){overflow}", self.operand(operand))
			}
			Value::Binary {
				operator,
				left,
				right,
				overflow,
			} => {
				format!(
					"{operator}({}, {}){overflow}",
					self.operand(left),
					self.operand(right)
				)
			}
		}
	}
}
