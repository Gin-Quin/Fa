//! One function of the program: its frame, its blocks and what each exit releases.

use std::collections::HashMap;
use std::fmt::Display;
use std::mem::{replace, take};

use fa_ir::{
	Assertion, BinaryOperator, Block, Function, FunctionId, Label as LoopLabel, LocalId, ModuleId,
	Operand, Ownership, Place, Program, Statement, Type, Value,
};

use crate::calls::Ending;
use crate::cleanup::Lives;
use crate::convention::{Convention, Return, passing};
use crate::coroutines;
use crate::foreign;
use crate::held::{Held, Holdings, arrive};
use crate::layout::Layout;
use crate::llvm::{Label, Machine, Word};
use crate::module::{HIDDEN, Module, SHARED, Writer};
use crate::platform;
use crate::printing::Context;
use crate::references::Reference;
use crate::runtime;
use crate::type_functions::{Transfer, TypeFunction};
use crate::unsupported::Result;

pub struct Body<'module, 'a> {
	pub writer: Writer<'module, 'a>,
	pub function: &'a Function,
	pub convention: Convention,
	/// The errors that can leave the function.
	errors: Option<&'a Type>,
	/// The address of each local declared so far.
	slots: Vec<Option<Word>>,
	/// The locals that designate a place of another owner.
	pub references: HashMap<LocalId, Reference<'a>>,
	/// The locals that other functions reach as module values.
	exposed: Vec<(LocalId, ModuleId)>,
	/// Whether only the statements of the function give each local a value and take it back.
	followed: Vec<bool>,
	pub lives: Lives,
	/// What each local holds at the current statement.
	pub holdings: Holdings,
	/// The blocks that hold the current statement, from the body of the function.
	scopes: Vec<Scope<'a>>,
}

/// What an exit of a block has to do, and what a jump finds around it.
#[derive(Default)]
struct Scope<'a> {
	/// What each exit does, in the order of the declarations.
	endings: Vec<Ending<'a>>,
	target: Option<Target>,
}

/// Where a statement inside a block can jump.
enum Target {
	Loop {
		label: LoopLabel,
		next_round: Label,
		end: Label,
		at_breaks: Option<Holdings>,
	},
	/// The block that receives the errors of this one.
	Handler {
		error: LocalId,
		start: Label,
		at_failures: Option<Holdings>,
	},
}

/// Writes a function of the program.
pub fn write(module: &mut Module<'_>, id: FunctionId) -> Result<()> {
	let function = module.program.function(id);
	if let Some(foreign) = function.foreign() {
		return foreign::write(module, function, foreign);
	}
	if let Some(given) = function.platform() {
		platform::write(module, function, given);
		return Ok(());
	}
	write_body(
		module,
		id,
		Convention::of(function),
		HIDDEN,
		&function.body.statements,
	)
}

/// Writes the version of a function that receives these kinds of addresses.
pub fn write_version(
	module: &mut Module<'_>,
	id: FunctionId,
	symbol: impl Display,
	places: &[(usize, Machine)],
) -> Result<()> {
	let function = module.program.function(id);
	let convention = Convention::of(function).version(symbol, places);
	write_body(module, id, convention, SHARED, &function.body.statements)
}

/// Writes a function that receives the parameters of a function of the program and runs these
/// statements.
pub fn write_body<'a>(
	module: &mut Module<'a>,
	id: FunctionId,
	convention: Convention,
	linkage: &str,
	statements: &'a [Statement],
) -> Result<()> {
	let program = module.program;
	let function = program.function(id);
	let mut body = Body {
		writer: module.writer(),
		function,
		convention,
		errors: function.errors.as_ref(),
		slots: vec![None; function.locals.len()],
		references: HashMap::new(),
		exposed: exposed(&function.body),
		followed: followed(program, function),
		lives: Lives::default(),
		holdings: Holdings::new(function.locals.len()),
		scopes: vec![Scope::default()],
	};
	if body.convention.waits {
		body.writer.open_coroutine(&coroutines::waits());
	}
	body.prepare_destructors(id)?;
	body.receive_parameters()?;
	if body.writer.module.overview.has_threads && !body.convention.waits {
		body.hold_contents()?;
	}
	(statements.iter()).try_for_each(|statement| body.statement(statement))?;
	body.leave(0)?;
	if body.convention.result == Return::Nothing {
		body.close_success();
	}
	if body.convention.waits {
		body.writer.close_coroutine();
	}
	let header = format!("{linkage} {}", body.convention);
	body.writer.finish(header);
	Ok(())
}

impl<'a> Body<'_, 'a> {
	/// Every parameter gets a slot, as a local has. An address is already one.
	fn receive_parameters(&mut self) -> Result<()> {
		let arguments: Vec<_> = self.convention.own_arguments().collect();
		for ((index, argument), parameter) in arguments
			.into_iter()
			.enumerate()
			.zip(self.function.parameters())
		{
			let local = LocalId(index as u32);
			let value_type = &parameter.value_type;
			if let Machine::Present(is_row) = argument.machine {
				self.receive_present(local, &argument, is_row);
				continue;
			}
			let layout = Layout::of(value_type);
			let mut slot = argument.clone();
			let ownership = passing(parameter.ownership, parameter.is_followed, value_type);
			if layout.scalar.is_some() && ownership != Ownership::Mutable {
				slot = self.reserve(local);
				self.writer.store(&argument, &slot);
			}
			let lent = layout.managed || layout.scalar.is_none();
			let rebound =
				ownership == Ownership::Borrowed && lent && rebinds(&self.function.body, local);
			if rebound {
				let copy = self.writer.temporary(value_type);
				(self.writer).transfer(Transfer::Copy, value_type, &slot, value_type, &copy)?;
				slot = copy;
			}
			self.slots[local.index()] = Some(slot);
			if rebound || parameter.ownership == Ownership::Owned {
				self.own(local);
				self.filled(&local.into());
			}
		}
		Ok(())
	}

	/// Registers a local that starts to exist, when an exit has to release it.
	fn own(&mut self, local: LocalId) {
		let value_type = &self.function.local(local).value_type;
		if !Layout::of(value_type).managed {
			return;
		}
		if self.is_followed(local) {
			return self.at_exit(Ending::Local(local));
		}
		let release = Ending::Release(value_type, self.address(local));
		if self.exposed.iter().any(|(owner, _)| *owner == local) {
			// The detached tasks, which end after every other statement, can read a module value.
			let outer = self.scopes.last_mut().expect("a statement is in a block");
			outer.endings.insert(0, release);
		} else {
			self.at_exit(release);
		}
	}

	/// Whether `holdings` tell what the local has.
	pub fn is_followed(&self, local: LocalId) -> bool {
		self.followed[local.index()]
	}

	/// Adds what each later exit of the current block does.
	pub fn at_exit(&mut self, ending: Ending<'a>) {
		let scope = self.scopes.last_mut().expect("a statement is in a block");
		scope.endings.push(ending);
	}

	/// The place of a local. That of an exposed one is the module value itself.
	fn reserve(&mut self, local: LocalId) -> Word {
		let declared = self.function.local(local);
		let exposed = self.exposed.iter().find(|(owner, _)| *owner == local);
		let slot = match exposed {
			Some((_, module)) => self.writer.module.module_value(*module),
			None => (self.writer).slot(&declared.name, &declared.value_type),
		};
		self.slots[local.index()] = Some(slot.clone());
		slot
	}

	/// The address of a declared local.
	pub fn address(&self, local: LocalId) -> Word {
		self.declared_address(local).expect("validated use")
	}

	/// The same, unless the local is declared further.
	pub fn declared_address(&self, local: LocalId) -> Option<Word> {
		self.slots[local.index()].clone()
	}

	fn block(&mut self, block: &Block, scope: Scope<'a>) -> Result<Scope<'a>> {
		self.within(scope, |body| body.statements(block))
	}

	/// Runs `write` in a block, which then releases what it owns. Gives the closed block.
	fn within(
		&mut self,
		scope: Scope<'a>,
		write: impl FnOnce(&mut Self) -> Result<()>,
	) -> Result<Scope<'a>> {
		self.scopes.push(scope);
		write(self)?;
		self.leave(self.scopes.len() - 1)?;
		Ok(self.scopes.pop().expect("the block of this call"))
	}

	fn statements(&mut self, block: &Block) -> Result<()> {
		(block.statements.iter()).try_for_each(|statement| self.statement(statement))
	}

	/// Releases what the blocks from `depth` own, without closing them: another path stays inside.
	pub fn leave(&mut self, depth: usize) -> Result<()> {
		if self.writer.is_closed() {
			return Ok(());
		}
		let endings: Vec<_> = (self.scopes[depth..].iter())
			.flat_map(|scope| scope.endings.iter().cloned())
			.collect();
		(endings.iter().rev()).try_for_each(|ending| self.end(ending))
	}

	fn statement(&mut self, statement: &Statement) -> Result<()> {
		match statement {
			Statement::Read(path) => self.read_source(path),
			Statement::Change(path) => self.change_source(path),
			Statement::Start(start) => self.start(start, true).map(|_| ()),
			Statement::DeferDrain => {
				self.at_exit(Ending::Drain);
				Ok(())
			}
			Statement::Declare { local, value } => self.declare(*local, value.as_ref()),
			Statement::Assign {
				place,
				value:
					Value::Binary {
						operator: BinaryOperator::Concatenate,
						left: Operand::Place(left),
						right,
						..
					},
			} if left == place && *self.stored_type(place) == Type::String => {
				let right = self.read(right, &Type::String)?;
				let (address, _) = self.designate(place)?;
				self.writer.call(&runtime::TEXT_APPEND, &[address, right]);
				Ok(())
			}
			Statement::Assign { place, value } => self.assign(place, value),
			Statement::Call(call) => self.call(call, None).map(|_| ()),
			Statement::If {
				condition,
				then_block,
				else_block,
			} => self.branch(condition, then_block, else_block),
			Statement::Loop {
				label,
				parallel: Some(parallel),
				body,
			} => self.share_rounds(*label, parallel, body),
			Statement::Loop { label, body, .. } => self.repeat(*label, body),
			Statement::Break(label) => {
				let (depth, [_, end]) = self.find_loop(*label);
				self.arrive(depth);
				self.jump(depth, &end)
			}
			Statement::Continue(label) => {
				let (depth, [next_round, _]) = self.find_loop(*label);
				self.jump(depth, &next_round)
			}
			Statement::Return(value) => self.give_back(value.as_ref()),
			Statement::Throw(error) => {
				let (value_type, slot) = self.receiver();
				self.store_operand(error, value_type, &slot)?;
				self.fail()
			}
			Statement::Catch {
				body,
				error,
				handler,
			} => self.catch(body, *error, handler),
			Statement::Stop { reason, location } => {
				let reason = self.writer.module.literal(reason);
				let location = self.writer.module.location(location, &self.function.file);
				self.writer.call(&runtime::STOP, &[reason, location]);
				self.writer.close("unreachable");
				Ok(())
			}
			Statement::AssertionFailed(assertion) => self.assertion_failed(assertion),
			Statement::Borrow {
				local,
				place,
				guard,
			} => {
				self.declare_alias(*local, place);
				self.point(*local, place, guard.as_ref())
			}
			Statement::Reborrow {
				local,
				place,
				guard,
			} => self.point(*local, place, guard.as_ref()),
			Statement::ClearReference(local) => {
				self.point_nowhere(*local);
				Ok(())
			}
			Statement::Resolve {
				local,
				owner,
				selection,
				rebind,
			} => {
				if !rebind {
					self.declare_selected(*local, selection);
				}
				self.resolve(*local, owner, selection)
			}
			// The local has had the place of the module value since its declaration.
			Statement::Expose { .. } => Ok(()),
			Statement::Defer { local, destructor } => {
				self.at_exit(Ending::Destroy(*local, *destructor));
				Ok(())
			}
			Statement::Drop {
				local, destructor, ..
			} => self.drop_local(*local, *destructor),
			Statement::Finalize { place, destructor } => self.finalize(place, *destructor),
			Statement::DeferChild { place, destructor } => self.defer_child(place, *destructor),
		}
	}

	fn assertion_failed(&mut self, assertion: &Assertion) -> Result<()> {
		let reason = format!("stop: assertion failed: {}", assertion.text);
		self.writer.print_literal(&reason);
		for (label, operand) in assertion.values() {
			self.writer.print_literal(&format!("\n  {label}: "));
			self.print(Context::Inside, operand)?;
		}
		let file = &self.function.file;
		let location = self.writer.module.location(&assertion.location, file);
		let testing = !self.writer.module.program.tests.is_empty();
		let failed_test = Word::boolean(testing);
		(self.writer).call(&runtime::ASSERTION_FAILED, &[location, failed_test]);
		self.writer.close("unreachable");
		Ok(())
	}

	fn declare(&mut self, local: LocalId, value: Option<&Value>) -> Result<()> {
		let declared = self.function.local(local);
		if let (Ownership::Mutable, Some(Value::Module(module))) = (declared.ownership, value) {
			self.slots[local.index()] = Some(self.writer.module.module_value(*module));
			return Ok(());
		}
		if let (true, Some(Value::Closure(id, _))) = (declared.is_static, value) {
			let code = (self.writer).type_function(TypeFunction::Closure(*id, Vec::new()))?;
			self.slots[local.index()] = Some(self.writer.module.function_value(&code));
			return Ok(());
		}
		let slot = self.reserve(local);
		if let (Ownership::View, Some(Value::Use(operand))) = (declared.ownership, value) {
			let place = operand.place().expect("a view of a place");
			let (address, stored) = self.locate(place)?;
			let to = &declared.value_type;
			(self.writer).transfer(Transfer::Lend, stored, &address, to, &slot)?;
			self.at_exit(Ending::ReleaseLent(stored, to, slot));
			return Ok(());
		}
		match value {
			Some(value) => self.evaluate(&declared.value_type, value, &slot)?,
			// An assignment releases the previous value: there is none yet.
			None => self.clear_local(local),
		}
		self.own(local);
		self.filled(&local.into());
		if value.is_none() {
			self.set_live(local, false);
			self.vacate(local);
		}
		Ok(())
	}

	fn assign(&mut self, place: &Place, value: &Value) -> Result<()> {
		let value_type = self.stored_type(place);
		if self.is_vacant(place) {
			// Neither the value nor a failure reads a local without a value.
			let slot = self.address(place.local);
			self.evaluate(value_type, value, &slot)?;
			self.filled(place);
			return Ok(());
		}
		let result = self.writer.temporary(value_type);
		self.evaluate(value_type, value, &result)?;
		let (address, _) = self.designate(place)?;
		if place.path.is_empty() && self.is_followed(place.local) {
			self.release_local(place.local)?;
		} else {
			self.writer.release(value_type, &address)?;
		}
		self.writer.move_bytes(value_type, &result, &address)?;
		self.filled(place);
		Ok(())
	}

	/// Whether a place is a local that certainly holds nothing.
	fn is_vacant(&self, place: &Place) -> bool {
		place.path.is_empty() && self.holdings.of(place.local) == Held::Nothing
	}

	fn branch(&mut self, condition: &Operand, then: &Block, otherwise: &Block) -> Result<()> {
		let condition = self.read(condition, &Type::Boolean)?;
		self.choose(&condition, |body, holds| {
			body.statements(if holds { then } else { otherwise })
		})
	}

	/// Runs `write` for a condition that holds and for one that does not, each in its own block.
	pub fn choose(
		&mut self,
		condition: &Word,
		mut write: impl FnMut(&mut Self, bool) -> Result<()>,
	) -> Result<()> {
		let [holds, fails, end] = [(); 3].map(|()| self.writer.label());
		self.writer.branch(condition, &holds, &fails);
		let before = self.holdings.clone();
		let mut after = None;
		for (label, answer) in [(holds, true), (fails, false)] {
			self.holdings.clone_from(&before);
			self.writer.place(&label);
			self.within(Scope::default(), |body| write(body, answer))?;
			self.meet(&mut after);
			self.writer.jump(&end);
		}
		self.writer.place(&end);
		self.holdings = after.unwrap_or(before);
		Ok(())
	}

	pub fn repeat(&mut self, label: LoopLabel, body: &Block) -> Result<()> {
		let [next_round, end] = [(); 2].map(|()| self.writer.label());
		self.writer.place(&next_round);
		let target = Target::Loop {
			label,
			next_round: next_round.clone(),
			end: end.clone(),
			at_breaks: None,
		};
		self.holdings.enter_loop(body);
		let around = self.block(body, Scope::around(target))?;
		self.writer.jump(&next_round);
		self.writer.place(&end);
		if let Some(Target::Loop {
			at_breaks: Some(holdings),
			..
		}) = around.target
		{
			self.holdings = holdings;
		}
		Ok(())
	}

	/// The depth of the body of a loop, with the starts of its next round and of what follows it.
	fn find_loop(&self, label: LoopLabel) -> (usize, [Label; 2]) {
		(self.scopes.iter().enumerate().rev())
			.find_map(|(depth, scope)| match scope.target.as_ref()? {
				Target::Loop {
					label: around,
					next_round,
					end,
					..
				} if *around == label => Some((depth, [next_round.clone(), end.clone()])),
				_ => None,
			})
			.expect("validated label")
	}

	/// Adds the current path to those that meet at a point, if something reaches it.
	fn meet(&self, point: &mut Option<Holdings>) {
		if !self.writer.is_closed() {
			arrive(point, &self.holdings);
		}
	}

	/// Adds the current path to the breaks of the loop at `depth`, or to the failures of its block.
	fn arrive(&mut self, depth: usize) {
		if self.writer.is_closed() {
			return;
		}
		let target = self.scopes[depth].target.as_mut().expect("a target");
		let (Target::Loop {
			at_breaks: point, ..
		}
		| Target::Handler {
			at_failures: point, ..
		}) = target;
		arrive(point, &self.holdings);
	}

	/// Leaves the blocks from `depth`.
	fn jump(&mut self, depth: usize, target: &Label) -> Result<()> {
		self.leave(depth)?;
		self.writer.jump(target);
		Ok(())
	}

	fn give_back(&mut self, value: Option<&Operand>) -> Result<()> {
		let result = &self.function.result;
		match (value, self.convention.result) {
			(Some(value), Return::Register(_)) => {
				let value = self.take(value, result)?;
				self.leave(0)?;
				self.writer.close(format_args!("ret {value}"));
			}
			(Some(value), _) => {
				self.store_operand(value, result, &Convention::result_slot())?;
				self.leave(0)?;
				self.close_success();
			}
			(None, _) => {
				self.leave(0)?;
				self.close_success();
			}
		}
		Ok(())
	}

	/// Returns without a register for the result.
	fn close_success(&mut self) {
		if self.convention.fails {
			self.give_status(&Word::null());
		} else {
			self.writer.close("ret void");
		}
	}

	/// Returns the status of the call.
	pub fn give_status(&mut self, status: &Word) {
		if self.convention.waits {
			self.writer.return_status(status);
		} else {
			self.writer.close(format_args!("ret {status}"));
		}
	}

	fn catch(&mut self, body: &Block, error: LocalId, handler: &Block) -> Result<()> {
		let [start, end] = [(); 2].map(|()| self.writer.label());
		self.reserve(error);
		let target = Target::Handler {
			error,
			start: start.clone(),
			at_failures: None,
		};
		let around = self.block(body, Scope::around(target))?;
		let mut after = None;
		self.meet(&mut after);
		self.writer.jump(&end);
		self.writer.place(&start);
		if let Some(Target::Handler {
			at_failures: Some(holdings),
			..
		}) = around.target
		{
			self.holdings = holdings;
		}
		self.filled(&error.into());
		self.within(Scope::default(), |body| {
			body.own(error);
			body.statements(handler)
		})?;
		self.meet(&mut after);
		self.writer.place(&end);
		self.holdings = after.unwrap_or_else(|| self.holdings.clone());
		Ok(())
	}

	/// The innermost handler around the current statement, with the depth of its block.
	fn handler(&self) -> Option<(usize, LocalId, &Label)> {
		(self.scopes.iter().enumerate().rev()).find_map(|(depth, scope)| {
			match scope.target.as_ref()? {
				Target::Handler { error, start, .. } => Some((depth, *error, start)),
				Target::Loop { .. } => None,
			}
		})
	}

	/// The place that receives an error thrown here, with its type.
	pub fn receiver(&self) -> (&'a Type, Word) {
		self.possible_receiver().expect("validated failure")
	}

	/// The same, unless nothing can fail here.
	pub fn possible_receiver(&self) -> Option<(&'a Type, Word)> {
		match self.handler() {
			Some((_, error, _)) => {
				let errors = &self.function.local(error).value_type;
				Some((errors, self.address(error)))
			}
			None => Some((self.errors?, Convention::error_slot())),
		}
	}

	/// Writes a function apart, with the locals of this one. Its errors go where those of the
	/// current statement would go.
	pub fn write_apart(
		&mut self,
		convention: Convention,
		header: impl Display,
		write: impl FnOnce(&mut Self) -> Result<()>,
	) -> Result<()> {
		let errors = self.possible_receiver().map(|(errors, _)| errors);
		let code = self.writer.beside();
		let code = replace(&mut *self.writer, code);
		let convention = replace(&mut self.convention, convention);
		let errors = replace(&mut self.errors, errors);
		let lives = take(&mut self.lives);
		let holdings = self.holdings.clone();
		let scopes = replace(&mut self.scopes, vec![Scope::default()]);
		write(self)?;
		self.leave(0)?;
		self.close_success();
		let code = replace(&mut *self.writer, code);
		self.writer.module.add_function(header, &code);
		self.convention = convention;
		(self.errors, self.lives, self.scopes) = (errors, lives, scopes);
		self.holdings = holdings;
		Ok(())
	}

	/// Leaves for the handler, or leaves the function, once the error is in its place.
	pub fn fail(&mut self) -> Result<()> {
		match self.handler() {
			Some((depth, _, start)) => {
				let start = start.clone();
				self.arrive(depth);
				self.jump(depth, &start)?;
			}
			None => {
				self.leave(0)?;
				self.give_status(&Convention::error_slot());
			}
		}
		Ok(())
	}
}

impl Scope<'_> {
	fn around(target: Target) -> Self {
		Self {
			target: Some(target),
			..Self::default()
		}
	}
}

/// The locals that an entry exposes, all at its outer level.
fn exposed(body: &Block) -> Vec<(LocalId, ModuleId)> {
	(body.statements.iter())
		.filter_map(|statement| match statement {
			Statement::Expose { local, module } => Some((*local, *module)),
			_ => None,
		})
		.collect()
}

/// The locals that the function owns alone. A closure or a task can give its value back to a place
/// that it changes, whenever it runs, and so can every function to a module value.
fn followed(program: &Program, function: &Function) -> Vec<bool> {
	let locals = function.locals.iter();
	let mut followed: Vec<_> = locals
		.map(|local| local.ownership == Ownership::Owned)
		.collect();
	for statement in function.body.all_statements() {
		let (callee, arguments) = match statement {
			Statement::Expose { local, .. } => {
				followed[local.index()] = false;
				continue;
			}
			Statement::Declare {
				value: Some(Value::Closure(callee, captures)),
				..
			}
			| Statement::Assign {
				value: Value::Closure(callee, captures),
				..
			} => (*callee, captures),
			_ => match statement.start() {
				Some(start) => (start.function, &start.arguments),
				None => continue,
			},
		};
		let parameters = program.function(callee).parameters();
		for (argument, parameter) in arguments.iter().zip(parameters) {
			if let Operand::Borrow(place) = argument
				&& parameter.ownership == Ownership::Mutable
			{
				followed[place.local.index()] = false;
			}
		}
	}
	followed
}

/// Whether a block gives a whole local another value.
fn rebinds(block: &Block, local: LocalId) -> bool {
	(block.all_statements()).any(
		|statement| matches!(statement, Statement::Assign { place, .. } if *place == local.into()),
	)
}
