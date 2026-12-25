//! How functions call each other: `design/native-code.md`, section 4.

use std::fmt::{self, Display, Formatter};

use fa_ir::{Function, Ownership, Type};

use crate::layout::Layout;
use crate::llvm::{Machine, Word, list, quoted};

pub struct Convention {
	pub symbol: String,
	pub result: Return,
	/// Whether the function gives the status of the call. Its result then goes to a slot.
	pub fails: bool,
	parameters: Vec<Machine>,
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
		let fails = function.errors.is_some();
		let parameters = function.parameters().iter();
		Self {
			symbol: quoted("@", &format!("fa.{}", function.name)),
			result: Return::of(&function.result, fails),
			fails,
			parameters: parameters
				.map(|local| parameter(local.ownership, &local.value_type))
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

/// A scalar that the callee only reads or takes comes by value, everything else by address.
fn parameter(ownership: Ownership, value_type: &Type) -> Machine {
	match ownership {
		Ownership::Mutable => Machine::Pointer,
		_ => Layout::of(value_type).scalar.unwrap_or(Machine::Pointer),
	}
}

/// The function as its definition starts.
impl Display for Convention {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		let slots = [
			(self.fails || self.result == Return::Slot).then(Self::result_slot),
			self.fails.then(Self::error_slot),
		];
		let parameters = (self.parameters.iter().enumerate())
			.map(|(position, machine)| Word::new(*machine, Self::argument(position)));
		let parameters: Vec<_> = slots.into_iter().flatten().chain(parameters).collect();
		let answer = self.answer();
		write!(
			output,
			"internal {answer} {}({})",
			self.symbol,
			list(&parameters)
		)
	}
}
