//! How functions call each other: `design/native-code.md`, section 4.

use std::fmt::{self, Display, Formatter};

use fa_ir::{Function, FunctionType, Ownership, Type};

use crate::layout::Layout;
use crate::llvm::{Machine, Word, list, quoted};

pub struct Convention {
	/// The symbol of the function, or the register that holds its address.
	pub symbol: String,
	/// Whether the function comes from a function value, with its environment.
	has_environment: bool,
	pub result: Return,
	/// Whether the function gives the status of the call. Its result then goes to a slot.
	pub fails: bool,
	/// Whether a failure of another call can cross this one: the function can receive a callback
	/// that brings it.
	pub is_crossed: bool,
	/// Whether the function can answer that it waits, instead of its status.
	pub waits: bool,
	parameters: Vec<Machine>,
}

/// The addresses that a function receives before its arguments, when it needs them.
pub struct Slots {
	pub environment: Word,
	pub result: Word,
	pub error: Word,
}

/// Where the result of a call goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Return {
	Nothing,
	Register(Machine),
	/// To the slot whose address the caller gives.
	Slot,
}

impl Convention {
	pub fn of(function: &Function) -> Self {
		let parameters = function.parameters().iter();
		let is_crossed = (parameters.clone()).any(|local| holds_function(&local.value_type));
		let fails = is_crossed || function.errors.is_some() || function.is_async;
		Self {
			symbol: quoted("@", &format!("fa.{}", function.name)),
			has_environment: false,
			result: Return::of(&function.result, fails),
			fails,
			is_crossed,
			waits: function.is_async,
			parameters: parameters
				.map(|local| {
					let ownership = passing(local.ownership, local.is_followed, &local.value_type);
					parameter(ownership, &local.value_type)
				})
				.collect(),
		}
	}

	/// The version of the function that receives other kinds of addresses at these positions.
	pub fn version(mut self, symbol: impl Display, places: &[(usize, Machine)]) -> Self {
		self.symbol = symbol.to_string();
		for &(position, machine) in places {
			self.parameters[position] = machine;
		}
		self
	}

	/// Whether an argument is a row.
	pub fn receives_row(&self, position: usize) -> bool {
		self.parameters.get(position) == Some(&Machine::Row)
	}

	/// The function that runs some rounds of a loop. It can fail and gives nothing.
	pub fn rounds(symbol: String) -> Self {
		Self {
			symbol,
			has_environment: false,
			result: Return::Nothing,
			fails: true,
			is_crossed: false,
			waits: false,
			parameters: Vec::new(),
		}
	}

	/// The function that destroys the arguments of a call that never runs.
	pub fn discard(function: &Function) -> Self {
		Self {
			symbol: quoted("@", &format!("discard {}", function.name)),
			result: Return::Nothing,
			fails: false,
			is_crossed: false,
			waits: false,
			..Self::of(function)
		}
	}

	/// How to call a function value, whose code is at this address.
	pub fn of_value(code: impl Display, signature: &FunctionType) -> Self {
		let parameters = signature.parameters.iter();
		Self {
			symbol: code.to_string(),
			has_environment: true,
			result: Return::of(&signature.result, true),
			fails: true,
			is_crossed: true,
			waits: signature.is_async,
			parameters: parameters
				.map(|given| {
					let ownership = passing(given.ownership, given.is_followed, &given.value_type);
					parameter(ownership, &given.value_type)
				})
				.collect(),
		}
	}

	/// The register that brings an argument.
	pub fn argument(position: usize) -> String {
		format!("%.argument{position}")
	}

	/// The address where the function writes its result.
	pub fn result_slot() -> Word {
		Word::pointer("%.result")
	}

	/// The address where the function writes the error that leaves it.
	pub fn error_slot() -> Word {
		Word::pointer("%.error")
	}

	/// The address of what a function value captured.
	pub fn environment() -> Word {
		Word::pointer("%.environment")
	}

	/// The slots as the function receives them.
	pub fn own_slots() -> Slots {
		Slots {
			environment: Self::environment(),
			result: Self::result_slot(),
			error: Self::error_slot(),
		}
	}

	/// The arguments as the function receives them.
	pub fn own_arguments(&self) -> impl Iterator<Item = Word> {
		(self.parameters.iter().enumerate())
			.map(|(position, machine)| Word::new(*machine, Self::argument(position)))
	}

	/// What the function receives, as its definition names it.
	pub fn parameters(&self) -> String {
		let inputs = self.inputs(Self::own_slots(), self.own_arguments());
		list(&inputs).to_string()
	}

	/// Everything that the function receives, in order.
	fn inputs(&self, slots: Slots, arguments: impl IntoIterator<Item = Word>) -> Vec<Word> {
		let slots = [
			self.has_environment.then_some(slots.environment),
			(self.fails || self.result == Return::Slot).then_some(slots.result),
			self.fails.then_some(slots.error),
		];
		slots.into_iter().flatten().chain(arguments).collect()
	}

	/// A call of the function.
	pub fn call(&self, slots: Slots, arguments: impl IntoIterator<Item = Word>) -> String {
		let inputs = self.inputs(slots, arguments);
		format!("call {} {}({})", self.answer(), self.symbol, list(&inputs))
	}

	/// What LLVM calls the result.
	pub fn answer(&self) -> String {
		match self.result {
			_ if self.fails => Machine::Pointer.to_string(),
			Return::Register(machine) => machine.to_string(),
			Return::Nothing | Return::Slot => "void".into(),
		}
	}
}

impl Return {
	fn of(value_type: &Type, fails: bool) -> Self {
		if !value_type.has_values() {
			return Self::Nothing;
		}
		match Layout::of(value_type).scalar {
			Some(machine) if !fails => Self::Register(machine),
			_ => Self::Slot,
		}
	}
}

/// How a function receives a parameter. A value of one word, like a number, a text or a task, that an
/// observer reads after the call stays where the caller has it, as if the function changed it.
pub fn passing(ownership: Ownership, is_followed: bool, value_type: &Type) -> Ownership {
	match is_followed && Layout::of(value_type).scalar.is_some() {
		true => Ownership::Mutable,
		false => ownership,
	}
}

/// A scalar that the callee only reads or takes comes by value, everything else by address.
fn parameter(ownership: Ownership, value_type: &Type) -> Machine {
	match ownership {
		Ownership::Mutable => Machine::Pointer,
		_ => Layout::of(value_type).scalar.unwrap_or(Machine::Pointer),
	}
}

/// Whether a value can hold a function, in the parts that it owns.
fn holds_function(value_type: &Type) -> bool {
	fn search(value_type: &Type, entered: &mut Vec<u64>) -> bool {
		match value_type {
			Type::Function(_) => true,
			Type::Recursive(entry) if entered.contains(&entry.key()) => false,
			Type::Recursive(entry) => {
				entered.push(entry.key());
				search(value_type.unfold(), entered)
			}
			Type::Record(fields) => (fields.iter()).any(|field| search(&field.value_type, entered)),
			Type::Tagged(member) => member.data().is_some_and(|data| search(data, entered)),
			Type::Union(parts) => parts.iter().any(|part| search(part, entered)),
			Type::Array(item, _) | Type::Set(item) | Type::Map(item) => search(item, entered),
			_ => false,
		}
	}
	search(value_type, &mut Vec::new())
}

/// The function as its definition starts, after its linkage.
impl Display for Convention {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		let (answer, parameters) = (self.answer(), self.parameters());
		write!(output, "{answer} {}({parameters})", self.symbol)
	}
}
