//! One function of the program: its frame, its blocks and what each exit releases.

use fa_ir::{
	Assertion, Block, Function, FunctionId, Label as LoopLabel, LocalId, Operand, Ownership,
	Statement, Type, Value,
};

use crate::convention::{Convention, Return};
use crate::layout::Layout;
use crate::llvm::{BOOLEAN, Label, Machine, Word};
use crate::module::{Module, Writer};
use crate::printing::Context;
use crate::runtime;
use crate::type_functions::Transfer;
use crate::unsupported::{Result, unsupported};

pub struct Body<'module, 'a> {
	pub writer: Writer<'module, 'a>,
	pub function: &'a Function,
	convention: Convention,
	/// The address of each local declared so far.
	slots: Vec<Option<Word>>,
	/// The blocks that hold the current statement, from the body of the function.
	scopes: Vec<Scope>,
}

/// What an exit of a block has to do, and what a jump finds around it.
#[derive(Default)]
struct Scope {
	/// The owned locals to release, in the order of their declarations.
	owned: Vec<LocalId>,
	target: Option<Target>,
}

/// Where a statement inside a block can jump.
enum Target {
	Loop {
		label: LoopLabel,
		next_round: Label,
		end: Label,
	},
	/// The block that receives the errors of this one.
	Handler { error: LocalId, start: Label },
}

/// Writes a function of the program.
pub fn write(module: &mut Module<'_>, id: FunctionId) -> Result<()> {
	let function = module.program.function(id);
	let mut body = Body {
		writer: module.writer(),
		function,
		convention: Convention::of(function),
		slots: vec![None; function.locals.len()],
		scopes: vec![Scope::default()],
	};
	body.receive_parameters()?;
	body.statements(&function.body)?;
	body.leave(0)?;
	if body.convention.result == Return::Nothing {
		body.close_success();
	}
	let header = body.convention.to_string();
	body.writer.finish(header);
	Ok(())
}

/// Writes the function that the runtime calls, which gives the status of the program.
pub fn write_entry(module: &mut Module<'_>) -> Result<()> {
	let entry = module.program.function(module.program.entry);
	let convention = Convention::of(entry);
	let symbol = &convention.symbol;
	let mut writer = module.writer();
	let status = match (&entry.errors, convention.result) {
		(Some(errors), result) => {
			let error = writer.temporary(errors);
			let slot = writer.temporary(&entry.result);
			let call = format!("call ptr {symbol}({slot}, {error})");
			let failure = writer.result(Machine::Pointer, call);
			let [success, failed] = [(); 2].map(|()| writer.label());
			let succeeded = writer.result(BOOLEAN, format_args!("icmp eq {failure}, null"));
			writer.branch(&succeeded, &success, &failed);
			writer.place(&failed);
			writer.print_literal("error: ");
			writer.print(Context::Alone, errors, &error)?;
			writer.call(&runtime::WRITE_LINE, &[Word::boolean(true)]);
			writer.close("ret i32 1");
			writer.place(&success);
			(result == Return::Slot).then(|| writer.load(Machine::Integer(64), &slot))
		}
		(None, Return::Register(machine)) => {
			Some(writer.result(machine, format_args!("call {machine} {symbol}()")))
		}
		(None, _) => {
			writer.emit(format_args!("call void {symbol}()"));
			None
		}
	};
	let status = match status {
		Some(status) => writer.result(Machine::Integer(32), format_args!("trunc {status} to i32")),
		None => Word::new(Machine::Integer(32), 0),
	};
	writer.close(format_args!("ret {status}"));
	writer.finish("i32 @fa_entry()");
	Ok(())
}

impl<'a> Body<'_, 'a> {
	/// Every parameter gets a slot, as a local has. An address is already one.
	fn receive_parameters(&mut self) -> Result<()> {
		for (index, parameter) in self.function.parameters().iter().enumerate() {
			let local = LocalId(index as u32);
			let value_type = &parameter.value_type;
			let layout = Layout::of(value_type);
			let argument = Convention::argument(index);
			let mut slot = Word::pointer(&argument);
			if let (Some(machine), true) =
				(layout.scalar, parameter.ownership != Ownership::Mutable)
			{
				slot = self.reserve(local);
				self.writer.store(&Word::new(machine, argument), &slot);
			}
			let rebound = parameter.ownership == Ownership::Borrowed
				&& layout.managed
				&& rebinds(&self.function.body, local);
			if rebound {
				let copy = self.writer.temporary(value_type);
				(self.writer).transfer(Transfer::Copy, value_type, &slot, value_type, &copy)?;
				slot = copy;
			}
			self.slots[local.index()] = Some(slot);
			if rebound || parameter.ownership == Ownership::Owned {
				self.own(local);
			}
		}
		Ok(())
	}

	/// Registers a local that starts to exist, when an exit has to release it.
	fn own(&mut self, local: LocalId) {
		if Layout::of(&self.function.local(local).value_type).managed {
			let scope = self.scopes.last_mut().expect("a statement is in a block");
			scope.owned.push(local);
		}
	}

	fn reserve(&mut self, local: LocalId) -> Word {
		let declared = self.function.local(local);
		let slot = self.writer.slot(&declared.name, &declared.value_type);
		self.slots[local.index()] = Some(slot.clone());
		slot
	}

	/// The address of a declared local.
	pub fn address(&self, local: LocalId) -> Word {
		self.slots[local.index()].clone().expect("validated use")
	}

	fn block(&mut self, block: &Block, scope: Scope) -> Result<()> {
		self.scopes.push(scope);
		self.statements(block)?;
		self.leave(self.scopes.len() - 1)?;
		self.scopes.pop();
		Ok(())
	}

	fn statements(&mut self, block: &Block) -> Result<()> {
		(block.statements.iter()).try_for_each(|statement| self.statement(statement))
	}

	/// Releases what the blocks from `depth` own, without closing them: another path stays inside.
	fn leave(&mut self, depth: usize) -> Result<()> {
		if self.writer.is_closed() {
			return Ok(());
		}
		let owned: Vec<_> = (self.scopes[depth..].iter())
			.flat_map(|scope| scope.owned.iter().copied())
			.collect();
		for local in owned.into_iter().rev() {
			let slot = self.address(local);
			let value_type = &self.function.local(local).value_type;
			self.writer.release(value_type, &slot)?;
		}
		Ok(())
	}

	fn statement(&mut self, statement: &Statement) -> Result<()> {
		match statement {
			Statement::Declare { local, value } => self.declare(*local, value.as_ref()),
			Statement::Assign { place, value } => {
				let value_type = place.value_type(self.function).expect("validated place");
				let result = self.writer.temporary(value_type);
				self.evaluate(value_type, value, &result)?;
				let (address, _) = self.locate(place)?;
				self.writer.release(value_type, &address)?;
				let size = Layout::of(value_type).size;
				self.writer.copy_bytes(&result, &address, size);
				Ok(())
			}
			Statement::Call(call) => self.call(call, None).map(|_| ()),
			Statement::If {
				condition,
				then_block,
				else_block,
			} => self.branch(condition, then_block, else_block),
			Statement::Loop { label, body } => self.repeat(*label, body),
			Statement::Break(label) => {
				let (depth, [_, end]) = self.find_loop(*label);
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
			_ => unsupported(format_args!("the statement {statement:?}")),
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
		self.writer.call(&runtime::STOP_PRINTED, &[location]);
		self.writer.close("unreachable");
		Ok(())
	}

	fn declare(&mut self, local: LocalId, value: Option<&Value>) -> Result<()> {
		let declared = self.function.local(local);
		if declared.ownership != Ownership::Owned {
			return unsupported("a local that borrows");
		}
		let slot = self.reserve(local);
		match value {
			Some(value) => self.evaluate(&declared.value_type, value, &slot)?,
			// An assignment releases the previous value: there is none yet.
			None => {
				let layout = Layout::of(&declared.value_type);
				if layout.managed {
					self.writer.clear(&slot, layout.size);
				}
			}
		}
		self.own(local);
		Ok(())
	}

	fn branch(&mut self, condition: &Operand, then: &Block, otherwise: &Block) -> Result<()> {
		let condition = self.read(condition, &Type::Boolean)?;
		let [first, second, end] = [(); 3].map(|()| self.writer.label());
		self.writer.branch(&condition, &first, &second);
		for (label, block) in [(first, then), (second, otherwise)] {
			self.writer.place(&label);
			self.block(block, Scope::default())?;
			self.writer.jump(&end);
		}
		self.writer.place(&end);
		Ok(())
	}

	fn repeat(&mut self, label: LoopLabel, body: &Block) -> Result<()> {
		let [next_round, end] = [(); 2].map(|()| self.writer.label());
		self.writer.place(&next_round);
		let target = Target::Loop {
			label,
			next_round: next_round.clone(),
			end: end.clone(),
		};
		self.block(body, Scope::around(target))?;
		self.writer.jump(&next_round);
		self.writer.place(&end);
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
				} if *around == label => Some((depth, [next_round.clone(), end.clone()])),
				_ => None,
			})
			.expect("validated label")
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
		let instruction = if self.convention.fails {
			"ret ptr null"
		} else {
			"ret void"
		};
		self.writer.close(instruction);
	}

	fn catch(&mut self, body: &Block, error: LocalId, handler: &Block) -> Result<()> {
		let [start, end] = [(); 2].map(|()| self.writer.label());
		self.reserve(error);
		let target = Target::Handler {
			error,
			start: start.clone(),
		};
		self.block(body, Scope::around(target))?;
		self.writer.jump(&end);
		self.writer.place(&start);
		let mut scope = Scope::default();
		if Layout::of(&self.function.local(error).value_type).managed {
			scope.owned.push(error);
		}
		self.block(handler, scope)?;
		self.writer.place(&end);
		Ok(())
	}

	/// The innermost handler around the current statement, with the depth of its block.
	fn handler(&self) -> Option<(usize, LocalId, &Label)> {
		(self.scopes.iter().enumerate().rev()).find_map(|(depth, scope)| {
			match scope.target.as_ref()? {
				Target::Handler { error, start } => Some((depth, *error, start)),
				Target::Loop { .. } => None,
			}
		})
	}

	/// The place that receives an error thrown here, with its type.
	pub fn receiver(&self) -> (&'a Type, Word) {
		let function = self.function;
		match self.handler() {
			Some((_, error, _)) => (&function.local(error).value_type, self.address(error)),
			None => {
				let errors = function.errors.as_ref().expect("validated failure");
				(errors, Convention::error_slot())
			}
		}
	}

	/// Leaves for the handler, or leaves the function, once the error is in its place.
	pub fn fail(&mut self) -> Result<()> {
		match self.handler() {
			Some((depth, _, start)) => {
				let start = start.clone();
				self.jump(depth, &start)?;
			}
			None => {
				self.leave(0)?;
				self.writer
					.close(format_args!("ret {}", Convention::error_slot()));
			}
		}
		Ok(())
	}
}

impl Scope {
	fn around(target: Target) -> Self {
		Self {
			target: Some(target),
			..Self::default()
		}
	}
}

/// Whether a block gives a whole local another value.
fn rebinds(block: &Block, local: LocalId) -> bool {
	let inside = |block| rebinds(block, local);
	(block.statements.iter()).any(|statement| match statement {
		Statement::Assign { place, .. } => place.local == local && place.path.is_empty(),
		Statement::If {
			then_block,
			else_block,
			..
		} => inside(then_block) || inside(else_block),
		Statement::Loop { body, .. } => inside(body),
		Statement::Catch { body, handler, .. } => inside(body) || inside(handler),
		_ => false,
	})
}
