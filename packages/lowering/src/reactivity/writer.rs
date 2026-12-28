//! Writes a function again, with its sources, its reads and its changes.

use fa_ir::{
	BinaryOperator, Block, Builtin, Call, Callee, Constant, Function, FunctionId, LengthUse, Local,
	LocalId, ModuleId, Operand, Overflow, Ownership, Place, Range, SourcePath, SourceStep,
	Statement, Type, UnaryOperator, Value,
};
use rustc_hash::FxHashSet as HashSet;

use super::known::Known;
use super::parts::{Access, Argument, Code, Part, Taking, is_name, is_selection};
use super::signatures::{Signatures, optional_source, source_type};
use super::sources::{Sources, import};

pub(super) struct Writer<'a> {
	sources: &'a Sources<'a>,
	signatures: &'a Signatures<'a>,
	/// The value of the modules that holds the source of each one.
	modules: &'a [Option<ModuleId>],
	code: &'a Code<'a>,
	id: FunctionId,
	names: HashSet<String>,
	locals: Vec<Local>,
	/// The local that holds the source of each local.
	handles: Vec<Option<LocalId>>,
	/// Those of the block in progress.
	statements: Vec<Statement>,
	/// It stays just before the assignment that it prepares.
	finalize: Option<Statement>,
	/// None after a statement that never completes.
	known: Option<Known>,
}

impl<'a> Writer<'a> {
	pub fn new(
		sources: &'a Sources<'a>,
		signatures: &'a Signatures<'a>,
		modules: &'a [Option<ModuleId>],
		id: FunctionId,
	) -> Self {
		let code = &sources.codes[id.index()];
		let locals = &code.function.locals;
		Self {
			sources,
			signatures,
			modules,
			code,
			id,
			names: locals.iter().map(|local| local.name.clone()).collect(),
			locals: locals.clone(),
			handles: vec![None; locals.len()],
			statements: Vec::new(),
			finalize: None,
			known: Some(Known::default()),
		}
	}

	pub fn function(mut self) -> Function {
		let function = self.code.function;
		let mut parameters = Vec::with_capacity(function.parameter_count);
		for (local, declared) in (0..).map(LocalId).zip(&function.locals) {
			let is_parameter = local.index() < function.parameter_count;
			if self.sources.has_source(self.id, local) {
				let handle = self.handle(local, declared, is_parameter);
				self.handles[local.index()] = Some(handle);
				if is_parameter && !is_name(declared.ownership, &declared.value_type) {
					self.declare(handle, Value::Source(None));
				} else if is_parameter {
					parameters.push(handle);
					if self.sources.owns_source(self.id, local) {
						self.handles[local.index()] = Some(self.own_source(handle));
					}
				}
			}
			if is_parameter {
				self.locals[local.index()].is_followed = self.sources.is_followed(self.id, local);
				parameters.push(local);
			}
		}
		let start = std::mem::take(&mut self.statements);
		let mut body = self.block(&function.body);
		body.statements.splice(0..0, start);
		for local in &mut self.locals {
			local.value_type = self.signatures.written(local.value_type.clone());
		}
		let written = |ty: &Type| self.signatures.written(ty.clone());
		let mut written = Function {
			name: function.name.clone(),
			file: function.file.clone(),
			parameter_count: function.parameter_count,
			result: written(&function.result),
			errors: function.errors.as_ref().map(written),
			is_async: function.is_async,
			locals: self.locals,
			body,
		};
		written.order_locals(parameters);
		written
	}

	/// The source that the caller gives, or a new one.
	fn own_source(&mut self, given: LocalId) -> LocalId {
		let path = SourcePath {
			source: given.into(),
			steps: Vec::new(),
		};
		let own = self.temporary(optional_source(), Value::Source(Some(path)));
		let is_absent = Value::Is(Operand::Place(own.into()), Type::None);
		let is_absent = Operand::Place(self.temporary(Type::Boolean, is_absent).into());
		let make = |writer: &mut Self| {
			writer.statements.push(Statement::Assign {
				place: own.into(),
				value: Value::Source(None),
			});
		};
		self.when(is_absent, make, |_| {});
		own
	}

	/// The local for the source of this one.
	fn handle(&mut self, local: LocalId, declared: &Local, is_parameter: bool) -> LocalId {
		let mut statements = self.code.function.body.statements.iter();
		let is_import = statements.any(|s| import(s).is_some_and(|(import, _)| import == local));
		let (ownership, value_type) = match is_name(declared.ownership, &declared.value_type) {
			_ if is_import => (Ownership::Mutable, source_type(&declared.value_type)),
			false => (Ownership::Owned, Type::Source),
			true if is_parameter => (Ownership::Borrowed, optional_source()),
			true => (Ownership::Owned, optional_source()),
		};
		let name = format!("%{}", declared.name);
		if declared.name.starts_with('%') || !self.names.insert(name.clone()) {
			return self.local(ownership, value_type);
		}
		self.add(Local::new(name, ownership, value_type))
	}

	fn add(&mut self, local: Local) -> LocalId {
		self.locals.push(local);
		LocalId(self.locals.len() as u32 - 1)
	}

	fn local(&mut self, ownership: Ownership, value_type: Type) -> LocalId {
		let numbers = self.locals.len()..;
		let mut names = numbers.map(|number| format!("%{number}"));
		let name = names
			.find(|name| !self.names.contains(name))
			.expect("a free number");
		self.names.insert(name.clone());
		self.add(Local::new(name, ownership, value_type))
	}

	fn declare(&mut self, local: LocalId, value: Value) {
		let value = Some(value);
		self.statements.push(Statement::Declare { local, value });
	}

	fn temporary(&mut self, value_type: Type, value: Value) -> LocalId {
		let local = self.local(Ownership::Owned, value_type);
		self.declare(local, value);
		local
	}

	fn compute(
		&mut self,
		ty: Type,
		operator: BinaryOperator,
		left: Operand,
		right: Operand,
	) -> Operand {
		let value = Value::Binary {
			operator,
			left,
			right,
			overflow: Overflow::Impossible,
		};
		Operand::Place(self.temporary(ty, value).into())
	}

	/// Writes a block that runs in some cases only, beside the one of the other cases.
	fn when(
		&mut self,
		condition: Operand,
		write: impl FnOnce(&mut Self),
		write_else: impl FnOnce(&mut Self),
	) {
		let before = std::mem::take(&mut self.statements);
		write(self);
		let then_block = std::mem::take(&mut self.statements);
		write_else(self);
		let else_block = std::mem::replace(&mut self.statements, before);
		self.statements.push(Statement::If {
			condition,
			then_block: Block {
				statements: then_block,
			},
			else_block: Block {
				statements: else_block,
			},
		});
	}

	fn block(&mut self, block: &Block) -> Block {
		let before = std::mem::take(&mut self.statements);
		for statement in &block.statements {
			if !matches!(statement, Statement::Assign { .. }) {
				self.statements.extend(self.finalize.take());
			}
			self.statement(statement);
		}
		self.statements.extend(self.finalize.take());
		Block {
			statements: std::mem::replace(&mut self.statements, before),
		}
	}

	fn statement(&mut self, statement: &Statement) {
		for access in self.code.accesses(statement) {
			if let Access::Read(part) = access {
				self.read(part);
			}
		}
		match statement {
			Statement::If {
				condition,
				then_block,
				else_block,
			} => {
				let known = self.known.clone();
				let then_block = self.block(then_block);
				let after_then = std::mem::replace(&mut self.known, known);
				let else_block = self.block(else_block);
				self.known = Known::meet(after_then, self.known.take());
				self.statements.push(Statement::If {
					condition: condition.clone(),
					then_block,
					else_block,
				});
			}
			Statement::Loop { label, body } => {
				self.pass_any(body);
				let known = self.known.clone();
				let label = *label;
				let body = self.block(body);
				self.known = known;
				self.statements.push(Statement::Loop { label, body });
			}
			Statement::Catch {
				body,
				error,
				handler,
			} => {
				let mut known = self.known.clone();
				let written = self.block(body);
				if let Some(known) = &mut known {
					known.pass_any(body);
				}
				let after_body = std::mem::replace(&mut self.known, known);
				let mut handler = self.block(handler);
				if let Some(handle) = self.handles[error.index()] {
					let source = Statement::Declare {
						local: handle,
						value: Some(Value::Source(None)),
					};
					handler.statements.insert(0, source);
				}
				self.known = Known::meet(after_body, self.known.take());
				self.statements.push(Statement::Catch {
					body: written,
					error: *error,
					handler,
				});
			}
			_ => {
				self.simple(statement);
				if let Some(known) = &mut self.known {
					known.pass(statement);
				}
				if self.never_completes(statement) {
					self.known = None;
				}
			}
		}
	}

	fn pass_any(&mut self, block: &Block) {
		if let Some(known) = &mut self.known {
			known.pass_any(block);
		}
	}

	fn never_completes(&self, statement: &Statement) -> bool {
		match statement {
			Statement::Return(_)
			| Statement::Throw(_)
			| Statement::Break(_)
			| Statement::Continue(_)
			| Statement::Stop { .. }
			| Statement::AssertionFailed(_) => true,
			Statement::Call(call) => match call.callee {
				Callee::Builtin(_) => false,
				callee => *callee.result(self.sources.program, self.code.function) == Type::Never,
			},
			_ => false,
		}
	}

	/// A statement that holds no block.
	fn simple(&mut self, statement: &Statement) {
		if let Statement::Finalize { .. } = statement {
			self.finalize = Some(statement.clone());
			return;
		}
		if let Some(call) = statement.call() {
			self.collection(call);
		}
		let written = self.with_arguments(statement);
		if let Statement::Declare { local, .. } = statement {
			self.root(*local, statement);
		}
		match written {
			Statement::Assign { place, value } if !matches!(value, Value::Select(_)) => {
				self.assign(&place, value);
			}
			written => self.statements.push(written),
		}
		self.name(statement);
	}

	/// The source of a place starts before the place.
	fn root(&mut self, local: LocalId, statement: &Statement) {
		let declared = self.code.function.local(local);
		if let Some(handle) = self.handles[local.index()]
			&& declared.ownership == Ownership::Owned
			&& self.code.alias(statement).is_none()
			&& import(statement).is_none()
		{
			let is_name = is_selection(&declared.value_type);
			self.declare(handle, if is_name { none() } else { Value::Source(None) });
		}
	}

	/// The source of a name follows the statement that says what it names.
	fn name(&mut self, statement: &Statement) {
		if let Some((local, module)) = import(statement) {
			if let (Some(handle), Some(module)) =
				(self.handles[local.index()], self.modules[module.index()])
			{
				self.declare(handle, Value::Module(module));
			}
			return;
		}
		match statement {
			Statement::Expose { local, module } => {
				if let (Some(local), Some(module)) =
					(self.handles[local.index()], self.modules[module.index()])
				{
					self.statements.push(Statement::Expose { local, module });
				}
			}
			Statement::ClearReference(local)
			| Statement::Assign {
				place: Place { local, .. },
				value: Value::Select(None),
			} => {
				if let Some(handle) = self.handles[local.index()] {
					self.store(handle, none());
				}
			}
			_ => {
				let Some((local, part)) = self.code.alias(statement) else {
					return;
				};
				if let Some(selection) = self.code.returned(statement)
					&& let Some(handle) = self.handles[selection.index()]
					&& let Some(source) = self.source_of(&part)
				{
					self.store(handle, source);
				}
				if let Some(handle) = self.handles[local.index()] {
					self.alias(handle, &part, statement);
				}
			}
		}
	}

	fn alias(&mut self, handle: LocalId, part: &Part, statement: &Statement) {
		let (is_new, guard) = match statement {
			Statement::Borrow { guard, .. } => (true, guard.as_ref()),
			Statement::Reborrow { guard, .. } => (false, guard.as_ref()),
			Statement::Resolve { rebind, .. } => (!rebind, None),
			Statement::Declare {
				value: Some(Value::Select(Some(selected))),
				..
			} => (true, selected.guard.as_ref()),
			Statement::Assign {
				value: Value::Select(Some(selected)),
				..
			} => (false, selected.guard.as_ref()),
			_ => (true, None),
		};
		// The function makes the source of the owner when its caller gives none.
		let owner = self.code.selected(statement);
		let own = owner.filter(|owner| self.sources.owns_source(self.id, owner.root));
		let source = match (guard, own) {
			(Some(_), _) => None,
			(None, Some(owner)) => self.among(&[part.clone(), owner]),
			(None, None) => self.source_of(part),
		};
		let source = source.unwrap_or_else(none);
		match is_new {
			true => self.declare(handle, source),
			false => self.store(handle, source),
		}
		if let Some(guard) = guard {
			let select = |writer: &mut Self| {
				if let Some(source) = writer.source_of(part) {
					writer.store(handle, source);
				}
			};
			self.when(guard.clone(), select, |_| {});
		}
	}

	fn store(&mut self, local: LocalId, value: Value) {
		let place = local.into();
		self.statements.push(Statement::Assign { place, value });
	}

	/// The source of a part, or what stands for the part when nothing says which one it is.
	fn source_of(&mut self, part: &Part) -> Option<Value> {
		match part.is_exact {
			true => self.path(part).map(|path| Value::Source(Some(path))),
			false => self.among(std::slice::from_ref(part)),
		}
	}

	fn among(&mut self, parts: &[Part]) -> Option<Value> {
		let paths: Vec<_> = parts.iter().filter_map(|part| self.path(part)).collect();
		let places = paths.into_iter().map(|path| match path.steps.is_empty() {
			true => path.source,
			false => (self.temporary(optional_source(), Value::Source(Some(path)))).into(),
		});
		let places: Vec<Place> = places.collect();
		(!places.is_empty()).then_some(Value::SourceAmong(places))
	}

	fn path(&self, part: &Part) -> Option<SourcePath> {
		let handle = self.handles[part.root.index()]?;
		self.sources.follows(self.id, part).then(|| SourcePath {
			source: handle.into(),
			steps: part.steps.clone(),
		})
	}

	fn read(&mut self, part: Part) {
		if !self.code.is_observed {
			return;
		}
		let Some(path) = self.path(&part) else { return };
		let Some(known) = &mut self.known else { return };
		if known.has_read(&part) {
			return;
		}
		if self.code.is_lasting(&part) {
			known.read(part);
		}
		self.statements.push(Statement::Read(path));
	}

	fn change(&mut self, part: &Part) {
		if let Some(path) = self.path(part) {
			let change = Statement::Change(path);
			if self.statements.last() != Some(&change) {
				self.statements.push(change);
			}
		}
	}

	/// The statement with a source before each argument that needs one.
	fn with_arguments(&mut self, statement: &Statement) -> Statement {
		let mut written = statement.clone();
		match &mut written {
			Statement::Declare {
				value: Some(value), ..
			}
			| Statement::Assign { value, .. } => match value {
				Value::Is(_, ty) => *ty = self.signatures.written(ty.clone()),
				Value::Closure(function, captures) => {
					let callee = Callee::Function(*function);
					*captures = self.arguments(callee, captures, Taking::Closure);
				}
				Value::Call(call) => self.call(call),
				Value::Start(start) => {
					let callee = Callee::Function(start.function);
					start.arguments = self.arguments(callee, &start.arguments, Taking::Start);
				}
				_ => {}
			},
			Statement::Call(call) => self.call(call),
			Statement::Start(start) => {
				let callee = Callee::Function(start.function);
				start.arguments = self.arguments(callee, &start.arguments, Taking::Detached);
			}
			_ => {}
		}
		written
	}

	fn call(&mut self, call: &mut Call) {
		if !matches!(call.callee, Callee::Builtin(_)) {
			call.arguments = self.arguments(call.callee, &call.arguments, Taking::Call);
		}
	}

	fn arguments(&mut self, callee: Callee, arguments: &[Operand], taking: Taking) -> Vec<Operand> {
		let mut written = Vec::with_capacity(arguments.len());
		for (position, argument) in arguments.iter().enumerate() {
			let (ownership, seen) = self.code.parameter(callee, position);
			let has_source = match callee {
				Callee::Function(function) => {
					let parameter = LocalId(position as u32);
					is_name(ownership, seen) && self.sources.has_source(function, parameter)
				}
				Callee::Indirect(local) => {
					let signature = self.code.function.signature(local);
					self.sources.of_signature(signature, position).0
				}
				Callee::Builtin(_) => false,
			};
			if has_source {
				let source = self.source(self.code.argument(argument, taking, seen), taking);
				written.push(source);
			}
			written.push(argument.clone());
		}
		written
	}

	/// The source to give with an argument: none for a value, which nothing else can change.
	fn source(&mut self, argument: Argument, taking: Taking) -> Operand {
		let source = match argument {
			Argument::Value => None,
			Argument::Part(part) => self.source_of(&part),
			Argument::Gathered(parts) => self.among(&parts),
		};
		let handle = match source {
			None => return Operand::Constant(Constant::None),
			Some(Value::Source(Some(path)))
				if path.steps.is_empty() && taking != Taking::Closure =>
			{
				path.source
			}
			Some(source) => self.temporary(optional_source(), source).into(),
		};
		match taking {
			Taking::Call => Operand::Place(handle),
			Taking::Closure => Operand::Move(handle),
			// The task can outlive the block that starts it.
			Taking::Start | Taking::Detached => Operand::Copy(handle),
		}
	}

	/// Stores the value, then tells it. A scalar equal to the one before changes nothing.
	fn assign(&mut self, place: &Place, value: Value) {
		let part = self.code.part(place);
		let ty = place.value_type(self.code.function).expect("a valid place");
		let is_empty = place.path.is_empty()
			&& (self.known.as_ref()).is_some_and(|known| known.is_empty(place.local));
		if self.path(&part).is_none() || is_empty || !ty.is_scalar() {
			self.statements.extend(self.finalize.take());
			let place = place.clone();
			self.statements.push(Statement::Assign { place, value });
			return self.change(&part);
		}
		self.statements.extend(self.finalize.take());
		let value = match value {
			Value::Use(operand) if self.compares(ty, &operand) => operand,
			value => {
				let new = self.temporary(ty.clone(), value).into();
				match ty.is_immediate() {
					true => Operand::Place(new),
					false => Operand::Move(new),
				}
			}
		};
		let is_different = self.differ(place.clone(), value.clone());
		let place = place.clone();
		let store = |writer: &mut Self| {
			let value = Value::Use(value);
			writer.statements.push(Statement::Assign { place, value });
			writer.change(&part);
		};
		self.when(is_different, store, |_| {});
	}

	/// Whether an equality accepts the operand beside a place of this type.
	fn compares(&self, ty: &Type, operand: &Operand) -> bool {
		match operand {
			Operand::Constant(constant) => ty.accepts_for_equality(&constant.value_type()),
			operand => (operand.place())
				.and_then(|place| place.value_type(self.code.function))
				.is_some_and(|other| other == ty),
		}
	}

	fn differ(&mut self, place: Place, value: Operand) -> Operand {
		let value = match value {
			Operand::Constant(constant) => Operand::Constant(constant),
			value => Operand::Place(value.place().expect("a scalar").clone()),
		};
		self.compute(
			Type::Boolean,
			BinaryOperator::NotEqual,
			Operand::Place(place),
			value,
		)
	}

	fn length(&mut self, place: &Place) -> Operand {
		let length = Value::Unary {
			operator: UnaryOperator::Length(LengthUse::Value),
			operand: Operand::Place(place.clone()),
			overflow: Overflow::Impossible,
		};
		let length = self.temporary(Type::Integer(Range::INT53), length);
		Operand::Place(length.into())
	}

	/// Tells what a built-in is about to change in a collection.
	fn collection(&mut self, call: &Call) {
		let Some(change) = call.array_change() else {
			return;
		};
		let code = self.code;
		let collection = code.part(change.place);
		let length = collection.with([SourceStep::Length]);
		let items = collection.with([SourceStep::Items]);
		if self.path(&items).is_none() {
			return;
		}
		match change.method {
			Builtin::ArraySort | Builtin::ArrayReverse => self.change(&items),
			Builtin::ArraySwap => {
				for index in change.indices {
					self.change(&collection.item(Some(index.clone())));
				}
			}
			Builtin::ArrayPush => {
				let next = self.length(change.place);
				self.change(&length);
				self.change(&collection.item(Some(next)));
			}
			Builtin::ArrayPop => {
				let count = self.length(change.place);
				let is_filled = self.compute(
					Type::Boolean,
					BinaryOperator::Greater,
					count.clone(),
					integer(0),
				);
				let pop = |writer: &mut Self| {
					let ty = Type::Integer(Range::INT53);
					let last = writer.compute(ty, BinaryOperator::Subtract, count, integer(1));
					writer.change(&length);
					writer.change(&collection.item(Some(last)));
				};
				self.when(is_filled, pop, |_| {});
			}
			Builtin::TablePut => self.put(change.place, change.value.expect("the entry to put")),
			Builtin::TableTake => {
				self.change(&length);
				self.change(&code.taken(change.place, &change.indices[0]));
			}
			_ => {
				self.change(&length);
				self.change(&items);
			}
		}
	}

	/// A new entry changes the length. One that replaces another changes its value only.
	fn put(&mut self, table: &Place, entry: &Operand) {
		let code = self.code;
		let item = code.entry(table, entry);
		let ty = Type::Integer(Range::INT53);
		let key = code.key(table, entry);
		let found = self.compute(
			ty,
			BinaryOperator::KeyIndex,
			Operand::Place(table.clone()),
			key,
		);
		let is_new = self.compute(
			Type::Boolean,
			BinaryOperator::Less,
			found.clone(),
			integer(0),
		);
		let add = |writer: &mut Self| {
			writer.change(&code.part(table).with([SourceStep::Length]));
			writer.change(&item);
		};
		let replace = |writer: &mut Self| {
			let Some((old, new)) = code.values(table, &found, entry) else {
				return;
			};
			let value = item.with([SourceStep::Field("1".into())]);
			let ty = new.value_type(code.function).expect("a valid entry");
			if !ty.is_scalar() {
				return writer.change(&value);
			}
			let is_different = writer.differ(old, Operand::Place(new));
			writer.when(is_different, |writer| writer.change(&value), |_| {});
		};
		self.when(is_new, add, replace);
	}
}

fn none() -> Value {
	Value::Use(Operand::Constant(Constant::None))
}

fn integer(value: i128) -> Operand {
	Operand::Constant(Constant::Integer(value.into()))
}
