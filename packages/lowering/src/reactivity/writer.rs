//! Writes a function again, with its sources, its reads and its changes.

mod changes;
mod handles;

use fa_ir::{
	BinaryOperator, Block, Callee, Constant, Function, FunctionId, Local, LocalId, ModuleId,
	Operand, Overflow, Ownership, Place, SourcePath, Statement, Type, Value,
};
use rustc_hash::FxHashSet as HashSet;

use super::code::{Access, Code, is_name, is_selection};
use super::known::Known;
use super::parts::Part;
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
	/// The loops that the writer adds.
	added_loops: u32,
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
			added_loops: 0,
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
				self.locals[local.index()].is_followed |= self.sources.is_followed(self.id, local);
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
			outside: function.outside.clone(),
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
		if declared.is_temporary() || !self.names.insert(name.clone()) {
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
			match access {
				Access::Read(part) => self.read(part),
				Access::ReadFromEnd(part, index) => self.read_from_end(&part, index),
				Access::Store(_) | Access::Lend(..) => {}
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
			Statement::Loop {
				label,
				parallel,
				body,
			} => {
				self.pass_any(body);
				let known = self.known.clone();
				let (label, parallel) = (*label, *parallel);
				let body = self.block(body);
				self.known = known;
				self.statements.push(Statement::Loop {
					label,
					parallel,
					body,
				});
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
		if let Some(call) = statement.call() {
			let code = self.code;
			code.changed_by_c(call).for_each(|part| self.change(&part));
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

	/// The statement that looks at the part, unless one before it always does.
	fn reading(&self, part: &Part) -> Option<Statement> {
		let is_new = self.code.is_observed && !self.known.as_ref()?.has_read(part);
		self.path(part).filter(|_| is_new).map(Statement::Read)
	}

	fn read(&mut self, part: Part) {
		let Some(read) = self.reading(&part) else {
			return;
		};
		self.statements.push(read);
		if let Some(known) = &mut self.known
			&& self.code.is_lasting(&part)
		{
			known.read(part);
		}
	}

	fn read_from_end(&mut self, part: &Part, index: Operand) {
		let Some(read) = self.reading(part) else {
			return;
		};
		let zero = Operand::Constant(Constant::Integer(0.into()));
		let is_from_end = self.compute(Type::Boolean, BinaryOperator::Less, index, zero);
		self.when(is_from_end, |writer| writer.statements.push(read), |_| {});
	}

	fn change(&mut self, part: &Part) {
		if let Some(path) = self.path(part) {
			let change = Statement::Change(path);
			if self.statements.last() != Some(&change) {
				self.statements.push(change);
			}
		}
	}
}

fn none() -> Value {
	Value::Use(Operand::Constant(Constant::None))
}
