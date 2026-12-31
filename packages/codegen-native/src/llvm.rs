//! Writing LLVM IR: values, the blocks of a function, and nothing about Fa.

use std::collections::HashSet;
use std::fmt::{self, Display, Formatter, Write};
use std::ops::Range;

/// The type of a value that one register holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Machine {
	Integer(u32),
	Float,
	Double,
	Pointer,
	/// The address of an item whose fields stand in columns: `columnars.rs`.
	Row,
	/// What a function receives for an optional parameter whose place can't hold `none`: the address
	/// of this place, or null. That of a row when it is true.
	Present(bool),
}

pub const BOOLEAN: Machine = Machine::Integer(1);

impl Display for Machine {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		match self {
			Self::Integer(bits) => write!(output, "i{bits}"),
			Self::Float => output.write_str("float"),
			Self::Double => output.write_str("double"),
			Self::Pointer | Self::Row | Self::Present(_) => output.write_str("ptr"),
		}
	}
}

/// A register, a constant or an address of the module. It is written with its type, as an
/// argument: `i64 %.3`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
	pub machine: Machine,
	/// The value without its type: `%.3`, `42`.
	pub name: String,
}

impl Word {
	pub fn new(machine: Machine, name: impl Display) -> Self {
		Self {
			machine,
			name: name.to_string(),
		}
	}

	pub fn boolean(value: bool) -> Self {
		Self::new(BOOLEAN, value)
	}

	pub fn pointer(name: impl Display) -> Self {
		Self::new(Machine::Pointer, name)
	}

	pub fn is_row(&self) -> bool {
		self.machine == Machine::Row
	}

	pub fn as_row(&self) -> Self {
		Self::new(Machine::Row, &self.name)
	}

	pub fn null() -> Self {
		Self::pointer("null")
	}

	/// LLVM reads the bits of a `double`, also for a `float` that holds the same value.
	pub fn float(machine: Machine, value: f64) -> Self {
		Self::new(machine, format_args!("0x{:016X}", value.to_bits()))
	}
}

impl Display for Word {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		write!(output, "{} {}", self.machine, self.name)
	}
}

/// A block of instructions that a jump can reach.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label(String);

impl Label {
	/// The label of a block that a function has once.
	pub fn named(name: &str) -> Self {
		Self(name.into())
	}
}

/// The instructions of one function, in order.
///
/// An instruction after a jump, a return or a stop is not written: nothing reaches it. Placing a
/// label opens the next block.
#[derive(Default)]
pub struct Code {
	/// The slots of the frame. They all stand in the first block, so that a loop reuses them.
	slots: String,
	instructions: String,
	/// The instructions that only empty a slot, with the name of this slot.
	clears: Vec<(Range<usize>, String)>,
	/// The slots that an instruction reads without knowing whether they are empty.
	doubtful: HashSet<String>,
	closed: bool,
	names: usize,
	pub is_coroutine: bool,
}

impl Code {
	/// Another function, which can use the names of this one for the same things.
	pub fn beside(&self) -> Self {
		Self {
			names: self.names,
			..Self::default()
		}
	}

	/// A name that no local of the source can have.
	fn fresh(&mut self) -> usize {
		self.names += 1;
		self.names
	}

	pub fn emit(&mut self, instruction: impl Display) {
		if !self.closed {
			writeln!(self.instructions, "\t{instruction}").expect("text grows");
		}
	}

	/// An instruction with a result: `%.4 = add i64 %.2, 1`.
	pub fn result(&mut self, machine: Machine, instruction: impl Display) -> Word {
		let result = Word::new(machine, format_args!("%.{}", self.fresh()));
		self.emit(format_args!("{} = {instruction}", result.name));
		result
	}

	pub fn not(&mut self, condition: &Word) -> Word {
		self.result(BOOLEAN, format_args!("xor {condition}, true"))
	}

	/// A slot of the frame, which holds anything until the first write.
	pub fn slot(&mut self, name: &str, value_type: &str, alignment: u64) -> Word {
		let slot = Word::pointer(quoted("%", name));
		self.reserve(&slot, value_type, alignment);
		slot
	}

	/// Makes a slot under a name that the function does not have yet.
	pub fn reserve(&mut self, slot: &Word, value_type: &str, alignment: u64) {
		let slot = format!("{} = alloca {value_type}, align {alignment}", slot.name);
		writeln!(self.slots, "\t{slot}").expect("text grows");
	}

	/// A slot for an address, which stays out of the frame of a coroutine.
	pub fn slot_outside_frame(&mut self, slot: &Word) {
		let slot = format!("{} = alloca ptr, align 8", slot.name);
		writeln!(self.slots, "\t{slot}, !coro.outside.frame !0").expect("text grows");
	}

	/// A slot for a value that the source does not name.
	pub fn temporary(&mut self, value_type: &str, alignment: u64) -> Word {
		let name = format!(".{}", self.fresh());
		self.slot(&name, value_type, alignment)
	}

	pub fn load(&mut self, machine: Machine, address: &Word) -> Word {
		debug_assert!(!address.is_row());
		self.result(machine, format_args!("load {machine}, {address}"))
	}

	pub fn store(&mut self, value: &Word, address: &Word) {
		debug_assert!(!address.is_row());
		self.emit(format_args!("store {value}, {address}"));
	}

	/// The address `bytes` after another one, in the same value.
	pub fn offset(&mut self, address: &Word, bytes: u64) -> Word {
		debug_assert!(!address.is_row());
		if bytes == 0 {
			return address.clone();
		}
		let place = format!("getelementptr inbounds i8, {address}, i64 {bytes}");
		self.result(Machine::Pointer, place)
	}

	/// Copies the bytes of a value to a place that does not overlap it.
	pub fn copy_bytes(&mut self, source: &Word, target: &Word, bytes: u64) {
		debug_assert!(!source.is_row() && !target.is_row());
		if bytes > 0 {
			self.emit(format_args!(
				"call void @llvm.memcpy.p0.p0.i64({target}, {source}, i64 {bytes}, i1 false)"
			));
		}
	}

	/// Fills a place with zeros, which own nothing.
	pub fn clear(&mut self, target: &Word, bytes: u64) {
		debug_assert!(!target.is_row());
		if bytes > 0 {
			self.emit(format_args!(
				"call void @llvm.memset.p0.i64({target}, i8 0, i64 {bytes}, i1 false)"
			));
		}
	}

	/// Empties a whole slot, unless [`Self::doubt`] never names it: nothing then reads the zeros.
	pub fn clear_slot(&mut self, slot: &Word, bytes: u64) {
		let start = self.instructions.len();
		self.clear(slot, bytes);
		let clear = start..self.instructions.len();
		self.clears.push((clear, slot.name.clone()));
	}

	/// Says that an instruction reads a slot that can be empty.
	pub fn doubt(&mut self, slot: &Word) {
		if !self.doubtful.contains(&slot.name) {
			self.doubtful.insert(slot.name.clone());
		}
	}

	pub fn label(&mut self) -> Label {
		Label(format!(".{}", self.fresh()))
	}

	/// Opens the block of a label. A block that was open goes on into it.
	pub fn place(&mut self, label: &Label) {
		self.jump(label);
		writeln!(self.instructions, "{}:", label.0).expect("text grows");
		self.closed = false;
	}

	pub fn jump(&mut self, label: &Label) {
		self.close(format_args!("br label %{}", label.0));
	}

	pub fn branch(&mut self, condition: &Word, then: &Label, otherwise: &Label) {
		self.close(format_args!(
			"br {condition}, label %{}, label %{}",
			then.0, otherwise.0
		));
	}

	/// Goes on when a condition holds. Otherwise jumps.
	pub fn go_on_if(&mut self, condition: &Word, otherwise: &Label) {
		let next = self.label();
		self.branch(condition, &next, otherwise);
		self.place(&next);
	}

	/// Jumps to the label of a value, or to `otherwise`.
	pub fn switch(&mut self, value: &Word, cases: &[(usize, Label)], otherwise: &Label) {
		let machine = value.machine;
		let cases: String = (cases.iter())
			.map(|(case, label)| format!(" {machine} {case}, label %{}", label.0))
			.collect();
		self.close(format_args!(
			"switch {value}, label %{} [{cases} ]",
			otherwise.0
		));
	}

	/// The last instruction of a block.
	pub fn close(&mut self, instruction: impl Display) {
		self.emit(instruction);
		self.closed = true;
	}

	/// Whether nothing reaches the next instruction.
	pub fn is_closed(&self) -> bool {
		self.closed
	}
}

impl Display for Code {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		output.write_str(&self.slots)?;
		let mut written = 0;
		for (clear, slot) in &self.clears {
			if !self.doubtful.contains(slot) {
				output.write_str(&self.instructions[written..clear.start])?;
				written = clear.end;
			}
		}
		output.write_str(&self.instructions[written..])?;
		if self.closed {
			Ok(())
		} else {
			output.write_str("\tunreachable\n")
		}
	}
}

/// A name of any characters, after the sign of its scope: `%"%0"`, `@"fa.fib"`.
pub fn quoted(scope: &str, name: &str) -> String {
	format!("{scope}\"{}\"", escaped(name.as_bytes()))
}

/// The symbol of what stands for a function of the IR, whose name ends with a number when others
/// have the same one, as in `run.1`. LLVM gives such a name to the copy of a function while it links
/// two units, and would take one for the other: another sign comes before the number.
pub fn function_symbol(role: &str, name: &str) -> String {
	quoted("@", &format!("{role}{}", name.replace('.', "#")))
}

/// The symbol of a name that can hold several types or values. Every call of the function repeats it.
pub fn symbol(name: &str) -> String {
	quoted("@", &shortened(name))
}

/// A text without a limit, such as that of a type. A digest of the whole replaces the end of a long
/// one.
pub fn shortened(text: &str) -> String {
	const LONGEST: usize = 100;
	if text.len() <= LONGEST {
		return text.into();
	}
	let start: String = text.chars().take(LONGEST / 2).collect();
	// FNV-1a, for the same symbol in every unit and in every build.
	let digest = text.bytes().fold(0xcbf29ce484222325_u64, |digest, byte| {
		(digest ^ u64::from(byte)).wrapping_mul(0x100000001b3)
	});
	format!("{start}..%{digest}")
}

/// The text between the quotes of a constant or a name.
pub fn escaped(bytes: &[u8]) -> impl Display + '_ {
	fmt::from_fn(move |output| {
		for &byte in bytes {
			match byte {
				b' '..=b'~' if !matches!(byte, b'"' | b'\\') => output.write_char(byte.into())?,
				_ => write!(output, "\\{byte:02X}")?,
			}
		}
		Ok(())
	})
}

/// Values separated by commas.
pub fn list<T: Display>(values: impl IntoIterator<Item = T> + Clone) -> impl Display {
	fmt::from_fn(move |output| {
		for (index, value) in values.clone().into_iter().enumerate() {
			let separator = if index == 0 { "" } else { ", " };
			write!(output, "{separator}{value}")?;
		}
		Ok(())
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn nothing_is_written_after_the_end_of_a_block() {
		let mut code = Code::default();
		let end = code.label();
		code.jump(&end);
		code.emit("ret void");
		code.jump(&end);
		assert_eq!(code.to_string(), "\tbr label %.1\n");
		code.place(&end);
		assert_eq!(code.to_string(), "\tbr label %.1\n.1:\n\tunreachable\n");
	}

	#[test]
	fn a_name_can_hold_any_character() {
		assert_eq!(quoted("%", "%0"), "%\"%0\"");
		assert_eq!(function_symbol("fa.", "run.1"), "@\"fa.run#1\"");
		assert_eq!(quoted("@", "a\"b\\é"), "@\"a\\22b\\5C\\C3\\A9\"");
	}
}
