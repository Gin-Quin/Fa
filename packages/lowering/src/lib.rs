//! The lowering of Fa: from the checked program to the intermediate representation.
//! `design/lowering.md` specifies it.

use std::collections::HashSet;
use std::mem;
use std::sync::Arc;

use rustc_hash::FxHashMap as HashMap;

use fa_checker::checked::{
	self, ArithmeticOperator, ComparisonOperator, Expression, ExpressionKind, ObjectPart, Target,
	TemplatePart, Type,
};
use fa_checker::{Diagnostic, SourceMap, SourceSpan, identity};
use fa_ir::{
	BinaryOperator, Block, Call, Callee, Constant, FieldOrigin, FloatFunction, Foreign,
	ForeignCode, Function, FunctionId, Identities, Label, LengthUse, Libraries, Local, LocalId,
	Location, ModuleId, Operand, Outside, Overflow, Parallel, Passing, PathStep, Place, Program,
	Statement, UnaryOperator, Value,
};
use fa_parallel::in_parallel;

mod assembly;
mod blocking;
mod borrows;
mod branches;
mod closures;
mod observers;
mod order;
mod ownership;
mod ranges;
mod reactivity;
mod selections;
mod tasks;
mod types;

pub use assembly::Lowered;
use assembly::{Assembly, Piece, Placed};
use closures::{Capture, Environment, Lent};
use ownership::Root;
pub use reactivity::observe;

/// Lowers a checked program. `file` is the name written in the IR and in the messages of the
/// runtime checks; `source_map` gives the line and the column of a span.
pub fn lower(
	program: &checked::Program,
	file: &str,
	source_map: &SourceMap,
) -> Result<Program, Vec<Diagnostic>> {
	Ok(lower_after(None, Vec::new(), program, file, source_map, true)?.program)
}

/// Lowers a checked program with the functions that the checker reused: those of an earlier
/// program, or those of the parts of this one. `overflow_checks` chooses how to execute
/// arithmetic whose result may leave its destination. The list of errors is empty when only the
/// lowering of all the functions together can place an error.
pub fn lower_after(
	previous: Option<Lowered>,
	parts: Vec<checked::Program>,
	program: &checked::Program,
	file: &str,
	source_map: &SourceMap,
	overflow_checks: bool,
) -> Result<Lowered, Vec<Diagnostic>> {
	let shared = (!parts.is_empty()).then(types::Shared::default);
	let lower = |previous, program: &_| {
		let shared = shared.as_ref();
		assemble(previous, program, file, source_map, overflow_checks, shared)
	};
	let lower_part = |part: checked::Program| -> Result<_, Vec<Diagnostic>> {
		let assembly = lower(Vec::new(), &part)?;
		Ok(assembly.part(|place| part.functions.get(place).is_none_or(|f| !f.is_reused)))
	};
	let mut errors = Vec::new();
	let mut previous: Vec<_> = previous.into_iter().collect();
	let written = previous
		.first_mut()
		.map(Lowered::restore)
		.unwrap_or_default();
	for part in in_parallel(parts, lower_part) {
		match part {
			Ok(lowered) => previous.push(lowered),
			Err(found) => errors.extend(found),
		}
	}
	match lower(previous, program) {
		Ok(assembly) if errors.is_empty() => {
			let Placed { mut lowered, sites } = assembly.finish(program.declared);
			ownership::check_loans(&lowered.program, &lowered.limited, &sites, source_map)?;
			reactivity::check(&lowered.program, &sites)?;
			blocking::check(&lowered.program, &sites, program.target)?;
			assembly::drain(&mut lowered.program);
			lowered.observe(&written);
			return Ok(lowered);
		}
		Ok(_) => {}
		Err(found) => errors.extend(found),
	}
	let mut seen = HashSet::new();
	errors.retain(|error| seen.insert((error.span.start, error.span.end, error.code)));
	errors.sort_by_key(|error| error.span.start);
	Err(errors)
}

/// Lowers the functions that the checker read. The others come from the earlier programs.
fn assemble(
	previous: Vec<Lowered>,
	program: &checked::Program,
	file: &str,
	source_map: &SourceMap,
	overflow_checks: bool,
	shared_types: Option<&types::Shared>,
) -> Result<Assembly, Vec<Diagnostic>> {
	let types = &program.types;
	let layouts = types::layouts(types);
	let context = Context {
		modules: &program.modules,
		layouts: &layouts,
		overflow_checks,
		target: program.target,
		types,
		functions: &program.functions,
		source_map,
		known_types: types::Known::default(),
		shared_types,
	};
	let mut pieces = Vec::new();
	let mut functions = Vec::new();
	let mut sources = Vec::new();
	for function in &program.functions {
		let found = (function.is_reused).then(|| assembly::find(&previous, function.identity));
		let is_absent = matches!(found, Some(None));
		let (piece, earlier) = found.flatten().unzip();
		pieces.push(piece.unwrap_or_else(|| Piece::new(function.identity)));
		functions.push(earlier.or_else(|| is_absent.then(|| Arc::new(context.absent(function)))));
		sources.push(Source {
			name: function.name.clone(),
			file: source_map.file_position(file, function.span.start).0,
			parameter_count: function.parameter_count,
			result: function.result,
			body: &function.body,
			outside: function.outside.as_ref(),
			asked_at: function.asked_at,
			is_root: false,
		});
	}
	// The compiler reads the value of a test that it runs.
	let given = |body: &checked::Body| {
		let result = body.block.result.as_ref();
		result.map_or(Type::Void, |expression| expression.value_type)
	};
	let mut root = |name: String, identity, body| {
		pieces.push(Piece::new(identity));
		functions.push(None);
		sources.push(Source {
			name,
			file,
			parameter_count: 0,
			result: given(body),
			body,
			outside: None,
			asked_at: None,
			is_root: true,
		});
		FunctionId(functions.len() as u32 - 1)
	};
	let tests = program
		.tests
		.iter()
		.enumerate()
		.map(|(index, test)| fa_ir::Test {
			name: test.name.clone(),
			mode: match test.mode {
				checked::TestMode::Run => fa_ir::TestMode::Run,
				checked::TestMode::Skip => fa_ir::TestMode::Skip,
				checked::TestMode::Only => fa_ir::TestMode::Only,
			},
			location: context.location(file, test.span),
			function: root(format!("%test{index}"), test.identity, &test.body),
		});
	let tests = tests.collect();
	let entry = root("%entry".to_owned(), identity("%entry"), &program.entry);
	let (functions, notes) = context.functions(&sources, functions);
	let contracts = ownership::Contracts::new(&program.functions, &functions);
	let modules = program.modules.iter();
	let mut assembly = Assembly {
		program: Program {
			modules: (modules.clone())
				.map(|module| types::module(types, &layouts, module))
				.collect(),
			layouts,
			functions,
			entry,
			tests,
			libraries: Libraries::default(),
			identities: Identities::default(),
		},
		functions: pieces,
		modules: modules
			.map(|module| assembly::Module {
				identity: module.identity,
				start: module.start,
			})
			.collect(),
		previous,
	};
	let checks = program.executable..program.functions.len();
	ownership::analyze(&mut assembly, notes, &contracts, types, source_map, checks)?;
	Ok(assembly)
}

struct Context<'source> {
	layouts: &'source fa_ir::Layouts,
	modules: &'source [checked::Module],
	overflow_checks: bool,
	target: Target,
	types: &'source checked::Types,
	functions: &'source [checked::Function],
	source_map: &'source SourceMap,
	known_types: types::Known,
	shared_types: Option<&'source types::Shared>,
}

/// The code of a function, of a test or of the entry.
struct Source<'source> {
	name: String,
	file: &'source str,
	parameter_count: usize,
	result: Type,
	body: &'source checked::Body,
	outside: Option<&'source checked::Outside>,
	asked_at: Option<SourceSpan>,
	is_root: bool,
}

impl<'source> Context<'source> {
	/// The first character of the span, its line and its column counted from 1.
	fn location(&self, around: &str, span: SourceSpan) -> Location {
		let (file, line, column) = self.source_map.file_position(around, span.start);
		Location {
			file: (file != around).then(|| file.into()),
			line: (line + 1) as u32,
			column: (column + 1) as u32,
		}
	}

	fn outside(&self, outside: &checked::Outside) -> Outside {
		let foreign = match outside {
			checked::Outside::Element(element) => {
				return Outside::Element(written_platform(element));
			}
			checked::Outside::Platform(platform) => {
				return Outside::Platform(written_platform(platform));
			}
			checked::Outside::Foreign(foreign) => foreign,
		};
		let code = match &foreign.code {
			checked::ForeignCode::Symbol(name) => ForeignCode::Symbol(name.clone()),
			checked::ForeignCode::Read => ForeignCode::Read,
			checked::ForeignCode::Write => ForeignCode::Write,
			&checked::ForeignCode::Offset(item) => {
				ForeignCode::Offset(types::storage(self.types, self.layouts, item))
			}
			checked::ForeignCode::Copy => ForeignCode::Copy,
			checked::ForeignCode::Text => ForeignCode::Text,
		};
		let arguments = foreign.arguments.iter().map(written_passing).collect();
		Outside::Foreign(Foreign { code, arguments })
	}

	/// A function whose code is in another part of the program: only what a call does after it.
	fn absent(&self, function: &checked::Function) -> Function {
		let storage = |ty| types::storage(self.types, self.layouts, ty);
		let errors = function.body.errors;
		Function {
			name: String::new(),
			file: String::new(),
			parameter_count: 0,
			result: storage(function.result),
			errors: errors.has_values().then(|| storage(errors)),
			is_async: function.body.is_async,
			locals: Vec::new(),
			body: Block::default(),
			outside: None,
		}
	}

	/// Lowers the functions that no earlier build has. One that captures something comes after the
	/// code that creates it, which knows what it receives.
	fn functions(
		&'source self,
		sources: &[Source<'source>],
		mut functions: Vec<Option<Arc<Function>>>,
	) -> (Vec<Arc<Function>>, Vec<Option<ownership::Notes>>) {
		let mut notes: Vec<_> = sources.iter().map(|_| None).collect();
		let pending = sources
			.iter()
			.map(|source| Environment::unknown(source.body));
		let mut pending: Vec<_> = pending.enumerate().collect();
		pending.sort_by_key(|(_, environment)| environment.is_empty());
		while let Some((index, environment)) = pending.pop() {
			if functions[index].is_some() {
				continue;
			}
			let id = FunctionId(index as u32);
			let (function, note, inner) = self.function(id, &sources[index], environment);
			functions[index] = Some(Arc::new(function));
			notes[index] = Some(note);
			pending.extend((inner.into_iter()).map(|(id, environment)| (id.index(), environment)));
		}
		(functions.into_iter().flatten().collect(), notes)
	}

	fn function(
		&'source self,
		id: FunctionId,
		source: &Source<'source>,
		environment: Environment<'source>,
	) -> (
		Function,
		ownership::Notes,
		Vec<(FunctionId, Environment<'source>)>,
	) {
		let &Source {
			ref name,
			file,
			parameter_count,
			result,
			body,
			outside,
			asked_at,
			is_root: root,
		} = source;
		let mut builder = Builder {
			// A returned selection carries its path, without transferring its payload.
			notes: ownership::Notes::new(body.returned.is_none().then_some(result), asked_at),
			context: self,
			id,
			file,
			source: &body.locals,
			parameters: &body.locals[..parameter_count],
			modules: &body.modules,
			returned: body.returned.as_deref(),
			names: HashMap::default(),
			locals: Vec::new(),
			bindings: HashMap::default(),
			lent: HashMap::default(),
			received: Vec::new(),
			owners: HashMap::default(),
			environments: Vec::new(),
			empty_item: fa_ir::Type::None,
			temporary_count: 0,
			label_count: 0,
			enclosing: Enclosing {
				label: Label(0),
				counter: None,
				result: None,
			},
			reserved: HashMap::default(),
			block: Block::default(),
			is_async: body.is_async,
			awaits: false,
		};
		builder.enter(environment);
		for input in body.parameters(parameter_count) {
			builder.parameter(input);
		}
		let visible = parameter_count;
		let parameter_count = builder.locals.len();
		// In a function the first read can be the alias rather than its
		// owner. Import all module slots before resolving any selection.
		let mut aliases = Vec::new();
		for &(id, module) in &body.modules {
			let checked::Module {
				initializer,
				selection,
				is_constant,
				..
			} = self.modules[module.0 as usize];
			let module = ModuleId(module.0);
			let binding = &body.locals[id.0 as usize];
			if root
				&& binding.is_derived
				&& let Some(compute) = initializer
			{
				let compute = Expression {
					kind: ExpressionKind::Closure(compute, Vec::new()),
					value_type: self.types.computation(),
					span: self.functions[compute.0 as usize].span,
				};
				builder.derive(id, &compute);
				builder.expose(id, None);
				continue;
			}
			let value = match initializer {
				// The entry exposes this value once it has declared it.
				None if root => continue,
				Some(initializer) if root => Value::Call(Call::new(
					Callee::Function(FunctionId(initializer.0)),
					Vec::new(),
				)),
				_ => Value::Module(module),
			};
			let local = if let Some(selection) = selection {
				let key = builder.selection_local(selection, Some(value));
				if let Some(owner) = binding.item_of {
					aliases.push((id, owner, key));
				}
				key
			} else {
				let name = builder.named(id);
				let local = builder.local(name, binding.value_type);
				if !root {
					builder.lend_from(local, fa_ir::Ownership::Mutable);
				}
				if is_constant {
					builder.notes.constants.push(local);
				}
				builder.emit(Statement::Declare {
					local,
					value: Some(value),
				});
				local
			};
			if root {
				builder.emit(Statement::Expose { local, module });
			}
		}
		for (alias, owner, key) in aliases {
			let name = builder.named(alias);
			let local = builder.local(name, body.locals[alias.0 as usize].value_type);
			builder.locals[local.index()].ownership = fa_ir::Ownership::Borrowed;
			builder.emit(Statement::Resolve {
				local,
				owner: builder.bindings[&owner].clone(),
				selection: Operand::Place(key.into()),
				rebind: false,
			});
		}
		builder.resolve_parameters(visible);
		builder.statements(&body.block, None);
		let function = Function {
			name: name.clone(),
			file: file.to_owned(),
			parameter_count,
			result: builder.returned.map_or_else(
				|| builder.value_type(result),
				|r| builder.selection_type(r.selection),
			),
			errors: body
				.errors
				.has_values()
				.then(|| builder.value_type(body.errors)),
			is_async: body.is_async,
			locals: builder.locals,
			body: builder.block,
			outside: outside.map(|outside| self.outside(outside)),
		};
		(function, builder.notes, builder.environments)
	}
}

struct Builder<'source> {
	notes: ownership::Notes,
	context: &'source Context<'source>,
	id: FunctionId,
	file: &'source str,
	source: &'source [checked::Local],
	parameters: &'source [checked::Local],
	modules: &'source [(checked::LocalId, checked::ModuleId)],
	returned: Option<&'source checked::Returned>,
	names: HashMap<&'source str, usize>,
	locals: Vec<Local>,
	bindings: HashMap<checked::LocalId, Place>,
	/// The functions that no value keeps: each use builds them from the current locals.
	lent: HashMap<checked::LocalId, Lent<'source>>,
	/// What the code around this function gives it, for a recursive call.
	received: Vec<Capture<'source>>,
	/// The owner of the place that each other name designates.
	owners: HashMap<LocalId, Root>,
	/// What the code gives to the functions that it creates.
	environments: Vec<(FunctionId, Environment<'source>)>,
	/// Representation of an uninhabited item in the current expression.
	empty_item: fa_ir::Type,
	temporary_count: usize,
	label_count: u32,
	enclosing: Enclosing,
	/// The temporaries of the branches of the current expressions.
	reserved: HashMap<*const Expression, branches::Reserved>,
	block: Block,
	/// The function can wait.
	is_async: bool,
	/// The next call is awaited.
	awaits: bool,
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

#[derive(Clone)]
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

impl<'source> Builder<'source> {
	fn location(&self, span: SourceSpan) -> Location {
		self.context.location(self.file, span)
	}

	fn named(&mut self, local: checked::LocalId) -> Destination {
		let name = self.unique(&self.source[local.0 as usize].name);
		Destination::Declare(local, name)
	}

	fn unique(&mut self, name: &'source str) -> String {
		if name.is_empty() {
			return self.temporary_name();
		}
		let count = self.names.entry(name).or_default();
		let unique = match *count {
			0 => name.to_owned(),
			number => format!("{name}.{number}"),
		};
		*count += 1;
		unique
	}

	/// A function or handler receives this local from its caller.
	fn parameter(&mut self, local: checked::LocalId) -> LocalId {
		let destination = self.named(local);
		let source = &self.source[local.0 as usize];
		let id = self.local(destination, source.value_type);
		if let Some(d) = &source.dependent {
			self.locals[id.index()].value_type = self.selection_type(d.input());
		}
		if source.is_taken {
			return id;
		}
		self.lend_from(
			id,
			match source.is_changed() {
				true => fa_ir::Ownership::Mutable,
				false => fa_ir::Ownership::Borrowed,
			},
		);
		self.locals[id.index()].is_followed = source.is_followed;
		id
	}

	/// The local names a place of other code, which declares it.
	fn lend_from(&mut self, local: LocalId, ownership: fa_ir::Ownership) {
		let local = &mut self.locals[local.index()];
		local.ownership = ownership;
		local.is_state = false;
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
		let short = !matches!(&destination, Destination::Declare(..));
		let temporary = match &destination {
			Destination::Declare(id, _) => self.source[id.0 as usize].is_temporary,
			_ => true,
		};
		let (name, value_type, is_state) = match destination {
			Destination::Declare(source, name) => {
				self.bindings.insert(source, local.into());
				let source = &self.source[source.0 as usize];
				if source.is_lasting {
					self.notes.lasting.push(local);
				}
				(name, source.value_type, source.is_state)
			}
			_ => (self.temporary_name(), value_type, false),
		};
		self.notes.local(local, value_type, temporary, short);
		if !temporary && name.starts_with('%') {
			self.notes.providers.push(local);
		}
		let value_type = self.storage_type(value_type);
		self.locals.push(Local {
			is_state,
			..Local::new(name, fa_ir::Ownership::Owned, value_type)
		});
		local
	}

	fn emit(&mut self, statement: Statement) {
		self.notes.emit(&statement);
		self.follow_owner(&statement);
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
				// Nothing changes the function of an operand, which no function has to keep.
				let is_static = matches!(destination, Destination::Operand)
					&& matches!(&value, Value::Closure(_, captures) if captures.is_empty());
				let local = self.local(destination, value_type);
				self.locals[local.index()].is_static = is_static;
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
		// A projected call result must acquire its original owner before
		// a narrower destination can select fields from it.
		if matches!(value, Value::Call(_) | Value::Record(_))
			&& self.context.types.ownership(value_type) == checked::Category::Unique
			&& match destination {
				Destination::Declare(id, _) => self.source[id.0 as usize].value_type != value_type,
				Destination::Assign(_) => true,
				_ => false,
			} {
			return true;
		}
		let arithmetic =
			matches!(value, Value::Binary { .. } | Value::Unary { .. }) && value_type.is_number();
		let conversion = match (value_type, value) {
			(Type::Integer(integer), Value::Use(operand)) => {
				let source = match operand {
					Operand::Gather(_) => unreachable!("a variadic list is not an integer"),
					Operand::Constant(constant) => &constant.value_type(),
					Operand::Place(place)
					| Operand::Copy(place)
					| Operand::Move(place)
					| Operand::Forward(place)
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
		self.prefix(block, false);
	}

	fn prefix(&mut self, block: &checked::Block, sequence: bool) {
		for statement in &block.statements {
			let start = self.block.statements.len();
			if let checked::Statement::Declare { local, value } = statement
				&& let Some(place) = {
					let previous = self.notes.enter(self.context.types, value);
					let place = self.bound_place(block, *local, value);
					self.notes.leave(previous);
					place
				} {
				self.bindings.insert(*local, place);
			} else {
				self.statement(statement);
				if let checked::Statement::Declare { local, .. }
				| checked::Statement::Derive { local, .. } = statement
				{
					self.expose(*local, None);
				}
			}
			if sequence {
				self.notes.prepare(&self.block.statements[start..]);
			} else {
				self.end_lifetime(start, false, None);
			}
		}
	}

	/// Functions can read a value of the entry once its statement has run.
	fn expose(&mut self, name: checked::LocalId, local: Option<LocalId>) {
		if let Some(&(_, id)) = self.modules.iter().find(|(shared, _)| *shared == name) {
			let local = local.unwrap_or_else(|| self.bindings[&name].local);
			let module = ModuleId(id.0);
			self.emit(Statement::Expose { local, module });
		}
	}

	fn end_lifetime(&mut self, start: usize, scope: bool, keep: Option<LocalId>) {
		self.notes.end(&self.block.statements[start..], scope, keep);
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
		// The functions that a call runs cannot reach the owner that it takes: only the evaluation
		// of the other arguments comes before the move.
		let is_unique =
			self.context.types.ownership(binding.value_type) == checked::Category::Unique;
		let is_written = |subject| {
			let written = self.same_root(subject);
			if is_unique {
				let mut arguments = block.statements.iter();
				return arguments.any(|statement| match statement {
					checked::Statement::Declare { value, .. } => self.writes(value, &written),
					_ => false,
				});
			}
			self.block_writes(block, &written)
		};
		// Nothing can replace a place before the last use of a name for it.
		if binding.is_binding
			&& (binding.item_of.is_some()
				|| !order::depends_on(value, &|subject| {
					!self.is_fixed(subject) && is_written(subject)
				})) {
			let place = self.place(value);
			// A scalar operation needs its narrowed operand type. Keep a union
			// place for record access, as for an ordinary narrowed read.
			if matches!(value.value_type, Type::Object(_) | Type::Tagged(_))
				|| self.place_type(&place) == &self.value_type(value.value_type)
			{
				return Some(place);
			}
		}
		if binding.item_of.is_some() {
			let place = self.project(value, Projection::Place);
			// Keep the item a borrow until ownership sees the complete control flow.
			if self.context.types.ownership(binding.value_type) != checked::Category::Ordinary {
				let item = self.borrow(local, value.value_type, place.clone(), None);
				if let Some(Counter {
					local: counter,
					limit: ranges::Limit::Bound {
						end: Operand::Place(end),
						..
					},
					..
				}) = &self.enclosing.counter
					&& let [PathStep::Index(Operand::Place(index))] = place.path.as_slice()
					&& index.local == *counter
					&& matches!(
						self.locals[place.local.index()].value_type,
						fa_ir::Type::Array(
							_,
							fa_ir::ArrayStorage::Dynamic | fa_ir::ArrayStorage::Inline(_)
						)
					) {
					self.notes.iterations.push(ownership::Iteration {
						item,
						array: place.local,
						length: end.local,
						label: self.enclosing.label,
					});
				}
				return Some(item.into());
			}
			return Some(place);
		}
		None
	}

	/// No code of a function can write a parameter it only reads, whatever it
	/// calls, nor a subject held for a match.
	fn is_fixed(&self, local: checked::LocalId) -> bool {
		let source = &self.source[local.0 as usize];
		source.is_temporary && source.item_of.is_none()
			|| self
				.parameters
				.get(local.0 as usize)
				.is_some_and(|parameter| !parameter.writes_through)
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

	fn borrow(
		&mut self,
		source: checked::LocalId,
		ty: Type,
		place: Place,
		guard: Option<Operand>,
	) -> LocalId {
		let name = self.named(source);
		self.borrow_at(name, ty, place, guard)
	}

	fn borrow_at(
		&mut self,
		destination: Destination,
		ty: Type,
		place: Place,
		guard: Option<Operand>,
	) -> LocalId {
		let local = self.local(destination, ty);
		// A branch binding stands for the union, whose alternative each read selects.
		if matches!(ty, Type::Object(_) | Type::Tagged(_))
			&& let union @ fa_ir::Type::Union(_) = self.place_type(&place)
		{
			self.locals[local.index()].value_type = union.clone();
		}
		self.locals[local.index()].ownership = fa_ir::Ownership::Borrowed;
		self.emit(Statement::Borrow {
			local,
			place,
			guard,
		});
		local
	}

	fn statement(&mut self, statement: &checked::Statement) {
		use checked::Statement::*;
		match statement {
			Reuse { local, value } => {
				let previous = self.notes.enter(self.context.types, value);
				self.reuse(*local, value);
				self.notes.leave(previous);
			}
			Borrow { local, value } => {
				if self.project_reference(*local, value, false) {
					return;
				}
				let (place, guard) = match self.optional_place(value) {
					Some(place) => (place, None),
					None => self.reference(value),
				};
				self.borrow(*local, value.value_type, place, guard);
			}
			Declare { local, value } => {
				if self.source[local.0 as usize].direct_function {
					let lent = self.lend(value, false);
					self.lent.insert(*local, lent);
					return;
				}
				let source = &self.source[local.0 as usize];
				if source.is_temporary
					&& source.value_type == value.value_type
					&& let Some(place) = self.reserved_temporary(value)
				{
					self.bindings.insert(*local, place);
					return;
				}
				let destination = self.named(*local);
				self.expression(value, destination);
			}
			Derive { local, compute } => self.derive(*local, compute),
			Assign { local, path, value } => {
				let ty = self.slot_type(self.source[local.0 as usize].value_type, path);
				let place = self.binding(*local);
				let mut place = self.path(place, path);
				let ownership = self.locals[place.local.index()].ownership;
				if value.kind == checked::ExpressionKind::Cleared
					&& ownership != fa_ir::Ownership::Owned
				{
					// A lent place still has its value: the very collection that it holds is emptied.
					self.sequence_storage(&mut place, value.value_type);
					self.expression(value, Destination::Assign(place));
					self.notes.replacement(value.value_type);
				} else if self.context.types.ownership(ty) == checked::Category::Unique {
					self.store_resource(place, value, Some(ty));
				} else {
					self.expression(value, Destination::Assign(place));
				}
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
				parallel,
			} => {
				let counted = (*local, *code_point);
				self.for_range(counted, range, body, *body_completes, *parallel);
			}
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
			} => {
				let previous = self.notes.enter(self.context.types, condition);
				self.assertion(condition, text, self.location(*span));
				self.notes.leave(previous);
			}
		}
	}

	/// Gives another place to a reference.
	fn reuse(&mut self, local: checked::LocalId, value: &Expression) {
		let is_cleared = matches!(value.kind, ExpressionKind::None);
		if !is_cleared && self.project_reference(local, value, true) {
			return;
		}
		let local = self.binding(local).local;
		if is_cleared {
			self.emit(Statement::ClearReference(local));
			return;
		}
		let (place, guard) = self.reference(value);
		self.emit(Statement::Reborrow {
			local,
			place,
			guard,
		});
	}

	fn return_value(&mut self, expression: Option<&Expression>) {
		if let (Some(result), Some(expression)) = (self.returned, expression)
			&& expression.value_type.has_values()
		{
			let local = self.selection_local(result.selection, None);
			self.select_result(expression, local);
			self.emit(Statement::Return(Some(Operand::Place(local.into()))));
			return;
		}
		let value = expression.and_then(|expression| self.evaluate(expression));
		let previous =
			expression.map(|expression| self.notes.enter(self.context.types, expression));
		self.emit(Statement::Return(value));
		if let Some(previous) = previous {
			self.notes.leave(previous);
		}
	}

	fn labeled_loop(&mut self, build: impl FnOnce(&mut Self, Label)) {
		self.counted_loop(None, build);
	}

	/// The same, where several threads can share the rounds.
	fn counted_loop(&mut self, parallel: Option<Parallel>, build: impl FnOnce(&mut Self, Label)) {
		let label = Label(self.label_count);
		self.label_count += 1;
		let body = self.nested(|builder| build(builder, label));
		self.emit(Statement::Loop {
			label,
			parallel,
			body,
		});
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
					let previous = builder.notes.enter(builder.context.types, condition);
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
					builder.notes.leave(previous);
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
		let name = self.named(error);
		let error = self.local(name, self.source[error.0 as usize].value_type);
		let handler = self.branch(handler, result);
		self.emit(Statement::Catch {
			body,
			error,
			handler,
		});
	}

	fn evaluate(&mut self, expression: &Expression) -> Option<Operand> {
		let old = self.notes.enter(self.context.types, expression);
		let result = self.evaluate_at(expression);
		self.notes.leave(old);
		result
	}

	fn evaluate_at(&mut self, expression: &Expression) -> Option<Operand> {
		if expression.value_type.has_values() {
			return Some(self.operand(expression));
		}
		match &expression.kind {
			ExpressionKind::IndirectCall { callee, arguments } => {
				let call = self.indirect_call(callee, arguments);
				self.emit(Statement::Call(call));
			}
			ExpressionKind::Call {
				callee: checked::Callee::Builtin(checked::Builtin::TaskDetach),
				..
			} => {
				let closing = Call::new(Callee::Builtin(fa_ir::Builtin::TaskIsClosing), Vec::new());
				let closing =
					self.write(Destination::Temporary, Type::Boolean, Value::Call(closing));
				let location = self.location(expression.span);
				self.when(closing, |builder| {
					builder.emit(Statement::Stop {
						reason: "a detached task cannot start here".into(),
						location,
					});
				});
			}
			// Nothing else runs during a blocking call.
			ExpressionKind::Call {
				callee: checked::Callee::Builtin(checked::Builtin::TaskYield),
				..
			} if !self.awaits => {}
			ExpressionKind::Call { callee, arguments } => {
				let mut call = self.call(*callee, arguments);
				if call.callee == Callee::Builtin(fa_ir::Builtin::ArrayDelete)
					&& let Some(item) = self.context.types.collection_item(arguments[0].value_type)
					&& self.context.types.ownership(item) == checked::Category::Unique
				{
					// Taking into a statement temporary runs the normal item
					// destructor on removal.
					call.callee = Callee::Builtin(fa_ir::Builtin::ArrayTake);
					self.write(Destination::Temporary, item, Value::Call(call));
				} else {
					self.emit(Statement::Call(call));
				}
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
			ExpressionKind::Sequence(block) => {
				let start = self.block.statements.len();
				self.prefix(block, true);
				if let Some(result) = &block.result {
					self.evaluate(result);
				}
				self.end_lifetime(start, true, None);
			}
			ExpressionKind::Do(block) => {
				let start = self.block.statements.len();
				self.statements(block, None);
				self.end_lifetime(start, true, None);
			}
			ExpressionKind::Loop { body } => self.repetition(None, body, None),
			ExpressionKind::Throw(error) => self.throw(error),
			ExpressionKind::Await(call) => {
				self.awaits = true;
				self.evaluate_at(call);
			}
			ExpressionKind::Join {
				task,
				cancelled,
				blocks,
			} => {
				let call = self.join(task, cancelled.as_deref(), *blocks);
				self.emit(Statement::Call(call));
			}
			ExpressionKind::Start { call, is_action } if !expression.value_type.has_values() => {
				let start = self.start(call, *is_action);
				self.emit(Statement::Start(start));
			}
			_ if expression.value_type == Type::Never => {
				// A read still evaluates the receiver and any index checks.
				// A successful read of an uninhabited place is impossible.
				self.operand(expression);
				self.emit(Statement::Stop {
					reason: "A place of type Never was read".into(),
					location: self.location(expression.span),
				});
			}
			_ => {}
		}
		None
	}

	fn operand(&mut self, expression: &Expression) -> Operand {
		self.expression(expression, Destination::Operand)
	}

	/// An operand that its operation reads after evaluating the `later` ones.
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
		self.preserve(first, |builder, local| {
			builder.any_writes(later.clone(), local)
		})
	}

	/// A part of a literal, which stores the value that the part has before the `later` ones.
	fn stored<'later>(
		&mut self,
		part: &Expression,
		later: impl IntoIterator<Item = &'later Expression> + Clone,
	) -> Operand {
		let destination = self.saved_before(part, later);
		self.expression(part, destination)
	}

	/// Where a part of a literal keeps its value while the `later` ones run.
	fn saved_before<'later>(
		&self,
		part: &Expression,
		later: impl IntoIterator<Item = &'later Expression> + Clone,
	) -> Destination {
		let written = order::depends_on(part, &|local| {
			self.any_writes(later.clone(), &self.same_root(local))
		});
		if written {
			Destination::Temporary
		} else {
			Destination::Operand
		}
	}

	fn any_writes<'later>(
		&self,
		later: impl IntoIterator<Item = &'later Expression>,
		local: &dyn Fn(Option<checked::LocalId>) -> bool,
	) -> bool {
		later.into_iter().any(|next| self.writes(next, local))
	}

	/// A write through an item can change a read of its array and vice versa. Any write can
	/// change a derived value.
	fn same_root(&self, local: checked::LocalId) -> impl Fn(Option<checked::LocalId>) -> bool + '_ {
		let root = |id: checked::LocalId| self.source[id.0 as usize].item_of.unwrap_or(id);
		move |other| {
			let local = root(local);
			self.source[local.0 as usize].is_derived || other.is_some_and(|id| root(id) == local)
		}
	}

	/// A later step can change what `expression` reads. A value with parts is held as a
	/// `use` would, for its operation to read. Any other value is saved now.
	fn preserve(
		&mut self,
		expression: &Expression,
		written: impl Fn(&Self, &dyn Fn(Option<checked::LocalId>) -> bool) -> bool,
	) -> Operand {
		if !order::depends_on(expression, &|local| written(self, &self.same_root(local))) {
			return self.operand(expression);
		}
		if !self.context.types.may_have_places(expression.value_type) {
			return self.expression(expression, Destination::Temporary);
		}
		let (place, guard) = self.reference(expression);
		let held = self.borrow_at(Destination::Temporary, expression.value_type, place, guard);
		Operand::Place(held.into())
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
		while let Some(source_item) = self.context.types.nested_item(given) {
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
		if let Some(place) = self.reserved_temporary(expression) {
			let read = match destination {
				Destination::Operand | Destination::Temporary => return Operand::Place(place),
				Destination::Declare(..) => Operand::Place(place),
				// A narrower result that takes the storage would destroy the rest too early.
				Destination::Assign(_) => Operand::Copy(place),
			};
			return self.write(destination, expression.value_type, Value::Use(read));
		}
		self.reserve_temporaries(expression);
		let old = self.notes.enter(self.context.types, expression);
		let value = self.expression_at(expression, destination);
		self.notes.leave(old);
		value
	}

	fn expression_at(&mut self, expression: &Expression, destination: Destination) -> Operand {
		if let Destination::Assign(place) = &destination
			&& self.returned.is_some()
			&& matches!(self.place_type(place), fa_ir::Type::Selection(_))
		{
			self.select_result(expression, place.local);
			return Operand::Place(place.clone());
		}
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
			StoreItems(source) => {
				let operand = self.operand(source);
				return self.item_source(operand, expression.value_type, destination);
			}
			Copy(source) if is_made(source) => {
				return self.expression(source, destination.stored());
			}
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
			Shown(worker, field) => Value::Call(self.shown(worker, *field)),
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
			Float(bits) => {
				let number = fa_ir::Float64::new(f64::from_bits(*bits));
				let value = Value::Use(Operand::Constant(Constant::Float64(number)));
				if expression.value_type == Type::Percentage {
					// Its destination gives a percentage its type, like that of a flag literal.
					return self.write(destination.stored(), expression.value_type, value);
				}
				value
			}
			ToInteger(operand) => {
				return self.integer_conversion(operand, destination, expression.value_type);
			}
			Boolean(boolean) => Value::Use(Operand::Constant(Constant::Boolean(*boolean))),
			String(text) => string(text),
			None => Value::Use(Operand::Constant(Constant::None)),
			ReadView { value, .. } => return self.expression(value, destination),
			Local(local) if self.lent.contains_key(local) => {
				let lent = self.lend(expression, false);
				let built = self.build(lent, destination);
				self.notes
					.direct
					.extend(built.place().map(|place| place.local));
				return built;
			}
			Local(local) => {
				let place = self.binding(*local);
				return self.read(place, expression.value_type, destination);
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
			Slot { pool, element } => {
				let [pool, element] = [pool, element].map(|side| self.place(side));
				binary(
					BinaryOperator::SlotOf,
					Operand::Place(pool),
					Operand::Place(element),
				)
			}
			Departures { pool, slot } => {
				let pool = Operand::Place(self.place(pool));
				binary(BinaryOperator::Departures, pool, self.operand(slot))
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
			ObjectAlternative(id, data) => {
				Value::Tag(self.context.types.object_tag(*id), Some(self.operand(data)))
			}
			Object(fields) => self.record(fields),
			Share(contents) => {
				let contents = (self.operand(contents), FieldOrigin::Written);
				Value::Record([contents].into_iter().collect())
			}
			Contents { .. } => unreachable!("only a borrow names the contents of a handle"),
			Gather(_) => unreachable!("a gathered list is a call argument"),
			Item(_) => unreachable!("the checker places the items of a list"),
			Array(items)
				if let Type::Table(id) = expression.value_type
					&& !items.is_empty()
					&& self.context.types.ownership(expression.value_type)
						== checked::Category::Unique =>
			{
				// A repeated computed key in a literal must release one
				// of the entries just like an ordinary insertion.
				let table = expression.value_type;
				let values = self.operands(items, false, Some(self.context.types.table_item(id)));
				let target = self.write(destination.stored(), table, Value::Array(vec![]));
				for (item, value) in items.iter().zip(values) {
					let call = fa_ir::Call::new(
						Callee::Builtin(fa_ir::Builtin::TablePut),
						vec![target.clone(), value],
					);
					self.write(Destination::Temporary, Type::Boolean, Value::Call(call));
					self.notes.put(table, item);
				}
				return target;
			}
			Cleared => Value::Array(Vec::new()),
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
			| Length(operand, _)
			| FloatFunction { operand, .. } => {
				unary(unary_operator(&expression.kind), self.operand(operand))
			}
			Field { .. } | SharedField { .. } | Index { .. } => {
				if expression.guarded_receiver().is_some() {
					let (place, guard) = self.reference(expression);
					let alias =
						self.borrow_at(Destination::Temporary, expression.value_type, place, guard);
					self.notes.lookups.push(alias);
					return self.read(alias.into(), expression.value_type, destination);
				}
				let place = self.place(expression);
				return self.read(place, expression.value_type, destination);
			}
			Closure(..) => {
				let closure = self.lend(expression, false);
				return self.build(closure, destination);
			}
			IndirectCall { callee, arguments } => {
				Value::Call(self.indirect_call(callee, arguments))
			}
			Call { callee, arguments } => Value::Call(self.call(*callee, arguments)),
			Await(call) => {
				self.awaits = true;
				return self.expression(call, destination);
			}
			Join {
				task,
				cancelled,
				blocks,
			} => Value::Call(self.join(task, cancelled.as_deref(), *blocks)),
			Start { call, is_action } => Value::Start(self.start(call, *is_action)),
			Watch(block) => return self.watch(block, destination),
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
			OptionalField {
				receiver,
				local,
				absent,
				field,
			} => {
				if self.context.types.ownership(expression.value_type)
					!= checked::Category::Ordinary
					&& let Some(place) = self.optional_place(expression)
				{
					self.notes.lookups.push(place.local);
					return self.read(place, expression.value_type, destination);
				}
				let receiver = self.operand(receiver);
				let receiver = receiver.place().expect("optional owner");
				self.name_place(*local, receiver.clone());
				let condition = self.operand(absent);
				let result = self.result(destination, expression.value_type);
				let then_block = self.nested(|builder| {
					builder.write(
						Destination::Assign(result.into()),
						Type::None,
						Value::Use(Operand::Constant(Constant::None)),
					);
				});
				let else_block = self.nested(|builder| {
					builder.expression(field, Destination::Assign(result.into()));
				});
				self.emit(Statement::If {
					condition,
					then_block,
					else_block,
				});
				return Operand::Place(result.into());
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
			Sequence(block) => {
				let result = block
					.result
					.as_deref()
					.expect("a value sequence has a result");
				return self.with_item_type(
					result.value_type,
					&self.value_type(expression.value_type),
					|builder| {
						builder.prefix(block, true);
						builder.expression(result, destination)
					},
				);
			}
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
			let start = builder.block.statements.len();
			builder.leading_statements(block);
			let types = builder.context.types;
			// A block copies an ordinary record, as a store does.
			let copies = types.may_have_places(value_type)
				&& types.ownership(value_type) == checked::Category::Ordinary;
			let owns = builder.block.statements[start..].iter().any(|statement| {
				matches!(statement, Statement::Declare { local, .. }
					if types.ownership(builder.notes.ty(*local)) == checked::Category::Unique)
			});
			let result = builder.expression(
				result,
				if owns || copies {
					destination.stored()
				} else {
					destination
				},
			);
			builder.end_lifetime(start, true, result.place().map(|p| p.local));
			result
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

	fn item_source(&mut self, input: Operand, ty: Type, destination: Destination) -> Operand {
		let result = self.write(destination.stored(), ty, Value::Use(input));
		if let Some(place) = result.place() {
			self.notes.item_sources.push(place.local);
		}
		result
	}

	fn slice(&mut self, operands: &[Expression; 3]) -> Value {
		let [sequence, start, end] = operands;
		let mut source = self.before(sequence, [start, end]);
		let start = self.before(start, [end]);
		let end = self.operand(end);
		// Bounds can read the original collection. Transfer it only after
		// those reads. A borrowed slice takes the separate view path.
		if let Some(item) = self.context.types.array_item(sequence.value_type) {
			source = match self.context.types.ownership(item) {
				checked::Category::Ordinary => source,
				checked::Category::Structure => {
					self.item_source(source, sequence.value_type, Destination::Temporary)
				}
				checked::Category::Unique => {
					let copy =
						Operand::Copy(source.place().expect("a slice uses a collection").clone());
					self.write(
						Destination::Temporary,
						sequence.value_type,
						Value::Use(copy),
					)
				}
			};
		}
		Value::Slice(Box::new([source, start, end]))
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
		let overflow = if self.context.target.is_javascript()
			&& expression.value_type
				== Type::Integer(checked::IntegerBase::Integer.whole(Target::Bun))
		{
			Overflow::Stop {
				type_name: "Integer".to_owned(),
				location: self.location(expression.span),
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

	/// Reading a known union member can leave a record in place. A narrower
	/// structural view must expose just its own fields, even if a test
	/// already established the presence of the wider record.
	fn read(&mut self, mut place: Place, value_type: Type, destination: Destination) -> Operand {
		self.narrow(&mut place, value_type);
		// An empty array gets its item type from the enclosing destination.
		let destination = if matches!(destination, Destination::Operand)
			&& !self.context.types.needs_item_type(value_type)
		{
			let read = self.value_type(value_type);
			let stored = self.place_type(&place);
			if *stored == read
				|| matches!(value_type, Type::Object(_) | Type::Tagged(_))
					&& stored.alternatives().contains(&read)
			{
				destination
			} else {
				Destination::Temporary
			}
		} else {
			destination
		};
		let read = Value::Use(Operand::Place(place));
		self.write(destination, value_type, read)
	}

	/// `record(…)`: the values and the fields of the spreads in the written order, then each
	/// operand in the order of its field.
	fn record(&mut self, parts: &[ObjectPart]) -> Value {
		let mut operands = Vec::with_capacity(parts.len());
		let mut remaining = parts;
		while let Some((part, rest)) = remaining.split_first() {
			let later = rest.iter().map(ObjectPart::evaluated);
			match part {
				ObjectPart::Value(position, value) => {
					let operand = self.stored(value, later);
					operands.push((*position, (operand, FieldOrigin::Written)))
				}
				ObjectPart::ConfigurationDefault(position, value) => {
					let operand = self.stored(value, later);
					operands.push((*position, (operand, FieldOrigin::Default)))
				}
				ObjectPart::Spread {
					source,
					fields,
					preserve_defaults,
				} => {
					let origin = if *preserve_defaults {
						FieldOrigin::Spread
					} else {
						FieldOrigin::Written
					};
					let destination = self.saved_before(source, later);
					let Operand::Place(place) = self.operand(source) else {
						unreachable!("an object is never a constant")
					};
					operands.extend(fields.iter().map(|(path, to)| {
						let field = self.path(place.clone(), path);
						let ty = self.slot_type(source.value_type, path);
						let operand =
							if self.context.types.ownership(ty) == checked::Category::Structure {
								Operand::Place(field)
							} else {
								Operand::Copy(field)
							};
						let operand = self.write(destination.clone(), ty, Value::Use(operand));
						(*to, (operand, origin))
					}));
				}
			}
			remaining = rest;
		}
		operands.sort_by_key(|(position, _)| *position);
		Value::Record(operands.into_iter().map(|(_, operand)| operand).collect())
	}

	fn slot_type(&self, root: Type, path: &checked::FieldPath) -> Type {
		let types = self.context.types;
		match path.last() {
			None => root,
			Some(checked::PathStep::Field(ty, field)) => match ty {
				Type::Object(id) => types.fields(*id)[*field].value_type,
				Type::Tagged(id) => types.tagged(*id).data().unwrap_or(Type::None),
				_ => unreachable!("record or member data"),
			},
			Some(checked::PathStep::Index(sequence, _)) => {
				types.collection_item(*sequence).unwrap_or(Type::None)
			}
			Some(checked::PathStep::Shared(field)) => {
				let choice = field.choices[0];
				types.fields(choice.object)[choice.field].value_type
			}
			Some(checked::PathStep::View(..) | checked::PathStep::Within) => {
				unreachable!("an alias is named before a write replaces it")
			}
		}
	}

	fn path(&mut self, mut place: Place, path: &checked::FieldPath) -> Place {
		for step in path {
			match step {
				checked::PathStep::Field(object, field) => self.select(&mut place, *object, *field),
				checked::PathStep::View(..) | checked::PathStep::Within => {
					unreachable!("a view is named before writing")
				}
				checked::PathStep::Index(sequence, index) => {
					self.index(&mut place, *sequence, &index.operand, false)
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
				Type::Object(id) => self.context.types.object_tag(id),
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
		let stored = self.place_type(place);
		matches!(
			stored.unfold(),
			fa_ir::Type::Union(_) | fa_ir::Type::Tagged(_)
		)
		.then(|| stored.tagged(&self.context.types.object_tag(id)))?
	}

	/// The place of the only alternative that a test left of a union.
	fn narrow(&self, place: &mut Place, value_type: Type) {
		self.object_data(place, value_type);
		self.sequence_storage(place, value_type);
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
		let field = if let Some(view) = object.record()
			&& view.kind() == fa_ir::Kind::Object
			&& view.fields != record.fields
		{
			view.fields[field]
				.position_in(record.fields, field)
				.expect("structural view field")
		} else {
			field
		};
		place.push_field(record.offset + field);
	}

	/// A union may contain arrays, sets and maps simultaneously. Preserve a
	/// narrowed receiver as a path into the original storage, including writes.
	fn sequence_storage(&self, place: &mut Place, sequence: Type) {
		if matches!(sequence, Type::Table(_) | Type::Array(_))
			&& matches!(self.place_type(place), fa_ir::Type::Union(_))
			&& let Some(step) = PathStep::for_sequence(&self.value_type(sequence))
		{
			place.path.push(step);
		}
	}

	fn view(&mut self, place: &mut Place, mut bounds: &Expression) {
		while let ExpressionKind::Sequence(block) = &bounds.kind {
			self.leading_statements(block);
			bounds = block.result.as_deref().expect("checked view");
		}
		let (start, end) = match &bounds.kind {
			ExpressionKind::Slice(args) => {
				let [_, start, end] = args.as_ref();
				(self.before(start, [end]), self.operand(end))
			}
			ExpressionKind::ReadString { index, .. } => {
				let start = self.operand(index);
				let end = self.write(
					Destination::Temporary,
					index.value_type,
					binary(
						BinaryOperator::Add,
						start.clone(),
						Operand::Constant(Constant::Integer(1.into())),
					),
				);
				(start, end)
			}
			_ => unreachable!("slice or string unit"),
		};
		let mut operands = [start, end];
		for operand in &mut operands {
			if let Operand::Place(p) = operand
				&& !p.path.is_empty()
			{
				let value_type = self.place_type(p).clone();
				let local = self.local(Destination::Temporary, Type::None);
				self.locals[local.index()].value_type = value_type;
				self.emit(Statement::Declare {
					local,
					value: Some(Value::Use(operand.clone())),
				});
				*operand = Operand::Place(local.into());
			}
		}
		place.path.push(PathStep::View(Box::new(operands)));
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
			ExpressionKind::ReadView { local, .. } if mode != Projection::Read => {
				self.binding(*local)
			}
			ExpressionKind::SharedField { object, field } => {
				let mut place = self.project(object, mode);
				place.path.push(self.shared_field(field));
				place
			}
			ExpressionKind::Contents { cell, .. } => {
				let mut place = self.project(cell, mode);
				place.path.push(PathStep::Contents);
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
				let index = &index.operand;
				if let Some(checked::IndexInput::Returned { selection, .. }) = input {
					return self.returned_place(array, index, **selection);
				}
				// A map entry is selected after its key, which can insert it.
				let selects = matches!(input, Some(checked::IndexInput::MapSlot { .. }));
				let mut place = if mode == Projection::Read && !selects {
					let Operand::Place(place) = self.before(array, [index]) else {
						unreachable!("an array is never a constant")
					};
					place
				} else {
					let parent = if mode == Projection::SaveIndices
						|| self.writes(index, &|local| local.is_some())
					{
						Projection::SaveIndices
					} else {
						Projection::Place
					};
					self.project(array, parent)
				};
				match input {
					Some(checked::IndexInput::Returned { .. }) => unreachable!(),
					Some(checked::IndexInput::View(source)) => {
						if let Some(source) = source {
							self.name_place(*source, place.clone());
						}
						self.view(&mut place, index);
						return place;
					}
					Some(
						checked::IndexInput::MapSlot { table: local, .. }
						| checked::IndexInput::Within(local)
						| checked::IndexInput::Find(local),
					) => {
						self.name_place(*local, place.clone());
					}
					Some(checked::IndexInput::Length(local)) => {
						let length = unary(
							UnaryOperator::Length(LengthUse::Bound),
							Operand::Place(place.clone()),
						);
						let destination = self.named(*local);
						self.write(
							destination,
							self.source[local.0 as usize].value_type,
							length,
						);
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
		self.narrow(&mut result, expression.value_type);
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
			return if self.context.target.is_javascript()
				&& integer == checked::IntegerBase::Integer.whole(Target::Bun)
			{
				Overflow::Round
			} else {
				Overflow::Wrap
			};
		}
		Overflow::Stop {
			type_name: integer.name(self.context.target),
			location: self.location(expression.span),
		}
	}

	/// Select mutable places in evaluation order. A later argument may
	/// change the index variable without changing the selected element.
	fn user_arguments<'a>(
		&mut self,
		arguments: &[Expression],
		writes: impl Fn(usize) -> bool,
		target: impl Fn(usize) -> Type,
		dependent: impl Fn(usize) -> Option<&'a checked::Dependent>,
		is_value: bool,
	) -> Vec<Operand> {
		let runs_functions = is_value
			|| (arguments.iter()).any(|given| self.context.types.holds_function(given.value_type));
		let mut operands = Vec::with_capacity(arguments.len());
		for (position, argument) in arguments.iter().enumerate() {
			let operand = if let ExpressionKind::Gather(items) = &argument.kind {
				Operand::Gather(
					items
						.iter()
						.map(|item| fa_ir::VariadicItem {
							spread: item.spread,
							place: self.project(&item.value, Projection::SaveIndices),
						})
						.collect(),
				)
			} else if let Some(dependency) = dependent(position) {
				self.dependent_argument(dependency, &operands, argument)
			} else if let (Type::Function(source), Type::Function(expected)) =
				(argument.value_type, target(position))
				&& self.context.types.function(source).errors != Type::Never
				&& self.context.types.function(expected).errors == Type::Never
			{
				let value = self.before(argument, &arguments[position + 1..]);
				Operand::Forward(value.place().expect("borrowed callback").clone())
			} else if writes(position) {
				Operand::Borrow(self.project(argument, Projection::SaveIndices))
			} else if (position + 1..arguments.len()).any(|i| {
				dependent(i).is_some_and(|d| d.owner == checked::Owner::Parameter(position))
			}) {
				// A later lookup selects a place below this exact owner. Its
				// callback must not cause a snapshot of the collection.
				Operand::Place(self.project(argument, Projection::SaveIndices))
			} else {
				self.lent(argument, &arguments[position + 1..], runs_functions)
			};
			operands.push(operand);
		}
		operands
	}

	/// The callee can change the variable that a computed argument only reads. The caller also keeps
	/// a text whose place can change while the callee uses it: that of a module value, or any place
	/// when the call runs a function that can have captured it.
	fn lent(
		&mut self,
		argument: &Expression,
		later: &[Expression],
		runs_functions: bool,
	) -> Operand {
		let known = self.locals.len();
		let operand = self.before(argument, later);
		let Operand::Place(place) = &operand else {
			return operand;
		};
		let is_module = |local| self.modules.iter().any(|&(named, _)| named == local);
		let ty = self.place_type(place);
		let is_kept = match &argument.kind {
			ExpressionKind::Template(_) | ExpressionKind::Do(_) => true,
			_ => {
				ty.is_scalar()
					&& order::depends_on(argument, &|local| runs_functions || is_module(local))
			}
		};
		if !is_kept || ty.is_immediate() || place.local.index() >= known {
			return operand;
		}
		self.write(
			Destination::Temporary,
			argument.value_type,
			Value::Use(operand),
		)
	}

	/// A call that is not awaited keeps the thread until an async function returns.
	fn mode(&mut self, is_async: bool) -> bool {
		let awaits = mem::take(&mut self.awaits);
		is_async && !(awaits && self.is_async)
	}

	fn indirect_call(&mut self, callee: &Expression, arguments: &[Expression]) -> Call {
		let Type::Function(id) = callee.value_type else {
			unreachable!("function value")
		};
		let signature = self.context.types.function(id);
		let blocks = self.mode(signature.is_async);
		let writes = |position| signature.mutates(position);
		if let ExpressionKind::Local(local) = callee.kind
			&& let Some(Lent::Closure(mut closure)) = self.lent.get(&local).cloned()
		{
			closure.lend_state();
			let arguments = self.user_arguments(
				arguments,
				writes,
				|i| signature.parameter(i),
				|position| signature.dependent(position),
				true,
			);
			let (function, arguments) = self.enter_call(closure, arguments);
			return Call {
				blocks,
				..Call::new(Callee::Function(function), arguments)
			};
		}
		let Operand::Place(place) = self.expression(callee, Destination::Temporary) else {
			unreachable!("a function value always has storage")
		};
		debug_assert!(place.path.is_empty());
		let arguments = self.user_arguments(
			arguments,
			writes,
			|i| signature.parameter(i),
			|position| signature.dependent(position),
			true,
		);
		Call {
			blocks,
			..Call::new(Callee::Indirect(place.local), arguments)
		}
	}

	/// The operands that a function without captures receives.
	fn function_arguments(
		&mut self,
		function: checked::FunctionId,
		arguments: &[Expression],
	) -> Vec<Operand> {
		let target = &self.context.functions[function.0 as usize];
		let parameter = |position: usize| {
			let index = if position < target.parameter_count {
				position
			} else {
				target.body.requirements[position - target.parameter_count].0 as usize
			};
			&target.body.locals[index]
		};
		self.user_arguments(
			arguments,
			|position| parameter(position).is_place(),
			|position| parameter(position).value_type,
			|position| parameter(position).dependent.as_deref(),
			false,
		)
	}

	fn call(&mut self, callee: checked::Callee, arguments: &[Expression]) -> Call {
		use checked::Builtin::*;
		let builtin = match callee {
			checked::Callee::Builtin(builtin) => builtin,
			checked::Callee::Function(function) => {
				let target = &self.context.functions[function.0 as usize];
				let blocks = self.mode(target.body.is_async);
				let arguments = self.function_arguments(function, arguments);
				return Call {
					blocks,
					..Call::new(Callee::Function(FunctionId(function.0)), arguments)
				};
			}
		};
		let blocks = self.mode(builtin.can_wait());
		let callee = match builtin {
			ConsoleLog => fa_ir::Builtin::ConsoleLog,
			ConsoleError => fa_ir::Builtin::ConsoleError,
			ArrayPush => fa_ir::Builtin::ArrayPush,
			ArrayAppend => fa_ir::Builtin::ArrayAppend,
			ArrayReserve => fa_ir::Builtin::ArrayReserve,
			PoolAdd => fa_ir::Builtin::PoolAdd,
			ArrayInsert => fa_ir::Builtin::ArrayInsert,
			ArrayDelete => fa_ir::Builtin::ArrayDelete,
			ArrayTake => fa_ir::Builtin::ArrayTake,
			ArrayPop => fa_ir::Builtin::ArrayPop,
			ArraySort => fa_ir::Builtin::ArraySort,
			ArraySwap => fa_ir::Builtin::ArraySwap,
			ArrayReverse => fa_ir::Builtin::ArrayReverse,
			TablePut => fa_ir::Builtin::TablePut,
			TableTake => fa_ir::Builtin::TableTake,
			TaskCancel => fa_ir::Builtin::TaskCancel,
			TaskFirst => fa_ir::Builtin::TaskFirst,
			TaskFirstFailed => fa_ir::Builtin::TaskFirstFailed,
			TaskYield => fa_ir::Builtin::TaskYield,
			TaskTurn => fa_ir::Builtin::TaskTurn,
			TaskBegin => fa_ir::Builtin::TaskBegin,
			TaskTicket => fa_ir::Builtin::TaskTicket,
			TaskPark => fa_ir::Builtin::TaskPark,
			TaskWake => fa_ir::Builtin::TaskWake,
			Sleep => fa_ir::Builtin::Sleep,
			TaskDetach => unreachable!("a check, which has its own statements"),
		};
		let arguments = match builtin {
			ConsoleLog | ConsoleError => self.operands(arguments, true, None),
			TaskYield | TaskTurn | TaskTicket | TaskPark | TaskWake | TaskDetach | Sleep => {
				self.operands(arguments, false, None)
			}
			_ => {
				let (receiver, rest) = arguments.split_first().expect("a place");
				let mut place = self.project(receiver, Projection::Place);
				if let Type::Task(_) = receiver.value_type
					&& let fa_ir::Type::Union(_) = self.place_type(&place)
				{
					let ty = receiver.value_type;
					let task = self.borrow_at(Destination::Temporary, ty, place, None);
					place = task.into();
				}
				let item = match receiver.value_type {
					Type::Table(id) => Some(self.context.types.table_item(id)),
					ty => self.context.types.array_item(ty),
				};
				let mut arguments = vec![Operand::Place(place)];
				match builtin {
					ArrayAppend => arguments.push(self.spread(&rest[0])),
					_ => arguments.extend(self.operands(rest, false, item)),
				}
				arguments
			}
		};
		Call {
			blocks,
			..Call::new(Callee::Builtin(callee), arguments)
		}
	}

	/// The collection whose items an append takes. A copy of them needs no list in between.
	fn spread(&mut self, source: &Expression) -> Operand {
		let (source, copies) = match &source.kind {
			ExpressionKind::Copy(source) => (source.as_ref(), true),
			_ => (source, false),
		};
		match self.operand(source) {
			Operand::Place(place) if copies => Operand::Copy(place),
			operand => operand,
		}
	}

	/// The operands of an operation, or the parts that a collection of `item` stores.
	fn operands(
		&mut self,
		mut remaining: &[Expression],
		printed: bool,
		item: Option<Type>,
	) -> Vec<Operand> {
		let mut arguments = Vec::with_capacity(remaining.len());
		while let Some((first, rest)) = remaining.split_first() {
			let operand = match item {
				Some(expected) if self.context.types.needs_item_type(first.value_type) => {
					let expected = self.value_type(expected);
					self.with_item_type(first.value_type, &expected, |builder| {
						builder.stored(first, rest)
					})
				}
				Some(_) => self.stored(first, rest),
				None => self.before(first, rest),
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
			ExpressionKind::Do(block) | ExpressionKind::Sequence(block)
				if let Some(result) = &block.result =>
			{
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

/// How an argument of C crosses the boundary.
fn written_passing(passing: &checked::Passing) -> Passing {
	match *passing {
		checked::Passing::Value => Passing::Value,
		checked::Passing::Address => Passing::Address,
		checked::Passing::Items => Passing::Items,
		checked::Passing::Text => Passing::Text,
		checked::Passing::Code(function) => Passing::Code(FunctionId(function.0)),
	}
}

fn written_platform(checked::Platform { file, name }: &checked::Platform) -> fa_ir::Platform {
	fa_ir::Platform {
		file: fa_ir::PlatformFile {
			package: file.package,
			path: file.path.clone(),
			text: file.text.clone(),
			exports: file.exports.clone(),
			is_renderer: file.is_renderer,
		},
		name: name.clone(),
	}
}

fn multiple_writes(kind: &ExpressionKind) -> bool {
	use ExpressionKind::*;
	match kind {
		And { .. }
		| Or { .. }
		| Fallback { .. }
		| OptionalField { .. }
		| If { .. }
		| Catch { .. }
		| Loop { .. } => true,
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
		ExpressionKind::Length(_, purpose) => return UnaryOperator::Length(length_use(*purpose)),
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

fn length_use(purpose: checked::LengthUse) -> LengthUse {
	match purpose {
		checked::LengthUse::Value => LengthUse::Value,
		checked::LengthUse::Bound => LengthUse::Bound,
		checked::LengthUse::Walk => LengthUse::Walk,
	}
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

/// Whether the expression makes its value, which nothing else then holds.
fn is_made(expression: &Expression) -> bool {
	match &expression.kind {
		ExpressionKind::Array(_) | ExpressionKind::Call { .. } => true,
		ExpressionKind::Sequence(block) => {
			let Some(ExpressionKind::Local(result)) =
				block.result.as_ref().map(|result| &result.kind)
			else {
				return false;
			};
			block.statements.iter().any(|statement| {
				matches!(statement, checked::Statement::Declare { local, value }
					if local == result && is_made(value))
			})
		}
		_ => false,
	}
}
