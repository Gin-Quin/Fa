//! The functions that cross the boundary with C: `design/foreign-code.md`. Each one follows the
//! usual convention, and LLVM copies it where it is called.

use fa_ir::{Foreign, ForeignCode, Function, FunctionId, Ownership, Passing, Type};

use crate::convention::{Convention, Return, Slots};
use crate::layout::{Layout, Number, integers};
use crate::llvm::{Machine, Word, list, quoted};
use crate::module::{HIDDEN, Module, SHARED, Writer};
use crate::runtime::{self, WORD, extension};
use crate::unsupported::Result;

/// Writes the body of a foreign function.
pub fn write(
	module: &mut Module<'_>,
	convention: Convention,
	function: &Function,
	foreign: &Foreign,
) -> Result<()> {
	let received: Vec<_> = convention.own_arguments().collect();
	let mut writer = module.writer();
	let holds_function = |ty: &Type| matches!(ty, Type::Function(_));
	let mut types = function.parameters().iter().map(|local| &local.value_type);
	if types.any(holds_function) {
		// A call that gives a function to C calls another instance.
		writer.close("unreachable");
	} else {
		let value = writer.cross(function, foreign, &received)?;
		writer.give(value, convention.result);
	}
	writer.finish(format_args!("{HIDDEN} {convention}"));
	Ok(())
}

impl<'a> Writer<'_, 'a> {
	/// Runs the foreign code. Gives its result, unless it is in its place already.
	fn cross(
		&mut self,
		function: &Function,
		foreign: &Foreign,
		received: &[Word],
	) -> Result<Option<Word>> {
		let result = &function.result;
		Ok(match &foreign.code {
			ForeignCode::Symbol(name) => {
				let mut texts = Vec::new();
				let arguments = self.arguments(function, foreign, received, &mut texts)?;
				self.call(&runtime::FLUSH, &[]);
				let value = self.call_symbol(name, result, &arguments);
				for text in texts {
					self.call(&runtime::RELEASE, &[text]);
				}
				value
			}
			ForeignCode::Text => Some(self.compute(&runtime::TEXT_FROM_C, received)),
			ForeignCode::Offset(item) => {
				let size = Layout::of(item).size;
				let [pointer, count] = received else {
					unreachable!("validated parameters")
				};
				let place = format!("getelementptr [{size} x i8], {pointer}, {count}");
				Some(self.result(Machine::Pointer, place))
			}
			ForeignCode::Read => {
				let pointer = &received[0];
				let layout = Layout::of(result);
				if layout.scalar.is_none() {
					self.copy_bytes(pointer, &Convention::result_slot(), layout.size);
				}
				layout.scalar.map(|machine| self.load(machine, pointer))
			}
			ForeignCode::Write => {
				let layout = Layout::of(&function.parameters()[1].value_type);
				match layout.scalar {
					Some(_) => self.store(&received[1], &received[0]),
					None => self.copy_bytes(&received[1], &received[0], layout.size),
				}
				None
			}
			ForeignCode::Copy => {
				self.copy_from_c(result, received);
				None
			}
		})
	}

	/// Gives a result, unless it is in its place already.
	fn give(&mut self, value: Option<Word>, result: Return) {
		match (value, result) {
			(Some(value), Return::Register(_)) => self.close(format_args!("ret {value}")),
			(Some(value), Return::Slot) => {
				self.store(&value, &Convention::result_slot());
				self.close("ret void");
			}
			_ => self.close("ret void"),
		}
	}

	/// A new array of the values behind a pointer.
	fn copy_from_c(&mut self, array: &Type, received: &[Word]) {
		let [pointer, count] = received else {
			unreachable!("validated parameters")
		};
		let size = Layout::of(array.sequence_item().expect("an array")).size;
		let items = [count.clone(), Word::new(WORD, size)];
		let items = self.compute(&runtime::ALLOCATE_ITEMS, &items);
		let bytes = self.result(WORD, format_args!("mul {count}, {size}"));
		self.emit(format_args!(
			"call void @llvm.memcpy.p0.p0.i64({items}, {pointer}, {bytes}, i1 false)"
		));
		let header = Convention::result_slot();
		for (index, part) in [&items, count, count].into_iter().enumerate() {
			let place = self.offset(&header, 8 * index as u64);
			self.store(part, &place);
		}
	}

	/// What C receives, and the strings to release after the call.
	fn arguments(
		&mut self,
		function: &Function,
		foreign: &Foreign,
		received: &[Word],
		texts: &mut Vec<Word>,
	) -> Result<Vec<Argument>> {
		let mut parameters = function.parameters().iter().zip(received);
		let mut arguments = Vec::with_capacity(foreign.arguments.len());
		for passing in &foreign.arguments {
			if let Passing::Code(callback) = passing {
				arguments.push(Argument::address(self.callback(*callback)?));
				continue;
			}
			let (local, word) = parameters.next().expect("validated parameters");
			let layout = Layout::of(&local.value_type);
			arguments.push(match passing {
				Passing::Value => {
					let machine = c_machine(&local.value_type);
					let word = match layout.scalar {
						Some(_) => word.clone(),
						None => self.load(machine, word),
					};
					Argument::new(word, &local.value_type)
				}
				Passing::Address
					if layout.scalar.is_some() && local.ownership != Ownership::Mutable =>
				{
					let slot = self.temporary(&local.value_type);
					self.store(word, &slot);
					Argument::address(slot)
				}
				Passing::Address => Argument::address(word.clone()),
				Passing::Items => Argument::address(self.load(Machine::Pointer, word)),
				_ => {
					let text = self.compute(&runtime::TEXT_TO_C, std::slice::from_ref(word));
					texts.push(text.clone());
					Argument::address(text)
				}
			});
		}
		Ok(arguments)
	}

	fn call_symbol(&mut self, name: &str, result: &Type, arguments: &[Argument]) -> Option<Word> {
		let symbol = quoted("@", name);
		let answer = c_answer(result);
		let types = arguments.iter().map(|argument| argument.word.machine);
		let types = list(types.collect::<Vec<_>>()).to_string();
		self.module
			.declare_symbol(&symbol, format!("declare {answer} {symbol}({types})"));
		let values = arguments.iter().map(|Argument { word, extension }| {
			format!("{} {extension}{}", word.machine, word.name)
		});
		let values = list(values.collect::<Vec<_>>()).to_string();
		let call = format!("call {answer} {symbol}({values})");
		if !result.has_values() {
			self.emit(call);
			return None;
		}
		Some(self.result(c_machine(result), call))
	}

	/// The function that C calls to reach a function of the program.
	fn callback(&mut self, id: FunctionId) -> Result<Word> {
		let program = self.module.program;
		let function: &'a Function = program.function(id);
		let name = &self.module.overview.names[id.index()];
		let symbol = quoted("@", &format!("callback {name}"));
		if !self.module.adds_callback(id) {
			return Ok(Word::pointer(symbol));
		}
		let convention = self.module.convention(id);
		let mut writer = self.module.writer();
		let mut parameters = Vec::new();
		let mut arguments = Vec::new();
		for (index, local) in function.parameters().iter().enumerate() {
			let word = Word::new(c_machine(&local.value_type), Convention::argument(index));
			let extension = c_extension(&local.value_type);
			parameters.push(format!("{} {extension}{}", word.machine, word.name));
			arguments.push(match Layout::of(&local.value_type).scalar {
				Some(_) => word,
				None => {
					let slot = writer.temporary(&local.value_type);
					writer.store(&word, &slot);
					slot
				}
			});
		}
		let result = &function.result;
		let slot = writer.temporary(result);
		let slots = Slots {
			environment: Word::null(),
			result: slot.clone(),
			error: Word::null(),
		};
		let call = convention.call(slots, arguments);
		match convention.result {
			Return::Register(machine) => {
				let value = writer.result(machine, call);
				writer.close(format_args!("ret {value}"));
			}
			Return::Slot => {
				writer.emit(call);
				let value = writer.load(c_machine(result), &slot);
				writer.close(format_args!("ret {value}"));
			}
			Return::Nothing => {
				writer.emit(call);
				writer.close("ret void");
			}
		}
		let answer = c_answer(result);
		writer.finish(format_args!(
			"{SHARED} {answer} {symbol}({})",
			list(&parameters)
		));
		Ok(Word::pointer(symbol))
	}
}

struct Argument {
	word: Word,
	extension: &'static str,
}

impl Argument {
	fn new(word: Word, value_type: &Type) -> Self {
		let extension = c_extension(value_type);
		Self { word, extension }
	}

	fn address(word: Word) -> Self {
		let extension = "";
		Self { word, extension }
	}
}

/// How C holds a scalar. An optional pointer is an address too.
fn c_machine(value_type: &Type) -> Machine {
	Layout::of(value_type).scalar.unwrap_or(Machine::Pointer)
}

fn c_answer(result: &Type) -> String {
	match result.has_values() {
		true => format!("{}{}", c_extension(result), c_machine(result)),
		false => "void".to_owned(),
	}
}

/// The caller extends a small integer to a whole register.
fn c_extension(value_type: &Type) -> &'static str {
	match integers(value_type).map(Number::of) {
		Some(number) if number.bits >= 32 => "",
		Some(number) if number.signed => "signext ",
		Some(_) => "zeroext ",
		None => extension(c_machine(value_type)),
	}
}
