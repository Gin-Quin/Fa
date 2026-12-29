//! Recursive values: a `Rec<n>` is the address of a block that holds the entry of the layout table.
//!
//! The runtime runs the operations that walk from block to block, without the stack:
//! `design/native-code.md`, section 5.

use std::slice;

use fa_ir::Type;

use crate::comparison::Equality;
use crate::layout::Layout;
use crate::llvm::{Machine, Word};
use crate::module::Writer;
use crate::printing::Context;
use crate::runtime::{self, WORD};
use crate::type_functions::{Transfer, TypeFunction};
use crate::unsupported::Result;

impl Writer<'_, '_> {
	/// The contents of a value: those of its block when it is recursive, itself otherwise.
	pub fn open<'t>(&mut self, value_type: &'t Type, address: &Word) -> (&'t Type, Word) {
		let contents = match value_type {
			Type::Recursive(_) => self.load(Machine::Pointer, address),
			_ => address.clone(),
		};
		(value_type.unfold(), contents)
	}

	/// The address of a value whose contents stand in the frame, which is then its block.
	pub fn enclose(&mut self, value_type: &Type, contents: Word) -> Word {
		let Type::Recursive(_) = value_type else {
			return contents;
		};
		let block = self.pointer_temporary();
		self.store(&contents, &block);
		block
	}

	/// Gives a new block to a place. It holds anything.
	pub fn create_block(&mut self, value_type: &Type, target: &Word) -> Word {
		let size = Word::new(WORD, Layout::of(value_type.unfold()).size);
		let block = self.compute(&runtime::ALLOCATE, &[size]);
		self.store(&block, target);
		block
	}

	/// Writes the contents of a value in a new block. What returns has a block already.
	pub fn transfer_block(
		&mut self,
		transfer: Transfer,
		from: &Type,
		source: &Word,
		to: &Type,
		target: &Word,
	) -> Result<()> {
		let (given, source) = self.open(from, source);
		let (contents, block) = match transfer {
			Transfer::Return => self.open(to, target),
			_ => (to.unfold(), self.create_block(to, target)),
		};
		let function = TypeFunction::Transfer(transfer, given.clone(), contents.clone());
		let function = self.type_function(function)?;
		self.call(&runtime::RECURSIVE_TRANSFER, &[source, block, function]);
		Ok(())
	}

	/// Gives a block back after `release` has given back what it holds.
	pub fn release_block(&mut self, block: &Word, release: TypeFunction) -> Result<()> {
		let release = self.type_function(release)?;
		self.call(&runtime::RECURSIVE_RELEASE, &[block.clone(), release]);
		Ok(())
	}

	/// Ends the loan of a value that needed a block of its own.
	pub fn release_lent_block(&mut self, from: &Type, to: &Type, address: &Word) -> Result<()> {
		let (contents, block) = self.open(to, address);
		let given = from.unfold();
		if given == contents {
			self.call(&runtime::RELEASE, slice::from_ref(&block));
			return Ok(());
		}
		self.release_block(
			&block,
			TypeFunction::ReleaseLent(given.clone(), contents.clone()),
		)
	}

	pub fn hash_block(&mut self, value_type: &Type, address: &Word) -> Result<Word> {
		let (contents, block) = self.open(value_type, address);
		let hash = self.type_function(TypeFunction::Hash(contents.clone()))?;
		Ok(self.compute(&runtime::RECURSIVE_HASH, &[block, hash]))
	}

	pub fn print_block(
		&mut self,
		context: Context,
		value_type: &Type,
		address: &Word,
	) -> Result<()> {
		let (contents, block) = self.open(value_type, address);
		let print = self.type_function(TypeFunction::Print(context, contents.clone()))?;
		self.call(&runtime::RECURSIVE_PRINT, &[block, print]);
		Ok(())
	}

	/// Returns whether the contents of two values are equal.
	pub fn return_equal_blocks(
		&mut self,
		equality: Equality,
		(left, first): (&Type, &Word),
		(right, second): (&Type, &Word),
	) -> Result<()> {
		let (left, first) = self.open(left, first);
		let (right, second) = self.open(right, second);
		let compare = TypeFunction::Equal(equality, left.clone(), right.clone());
		let compare = self.type_function(compare)?;
		let same = self.compute(&runtime::RECURSIVE_EQUAL, &[first, second, compare]);
		self.close(format_args!("ret {same}"));
		Ok(())
	}
}
