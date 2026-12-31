//! Variadic arguments: separate places lent as the items of one array.
//!
//! The array lives for one call. Its items share the blocks of the places, which take back what
//! the callee changed.

use fa_ir::{Ownership, Type, VariadicItem};

use crate::arrays::{POSITION, item_type};
use crate::calls::Ending;
use crate::function::Body;
use crate::llvm::Word;
use crate::module::Writer;
use crate::runtime::WORD;
use crate::type_functions::Transfer;
use crate::unsupported::Result;

/// An array that holds the items for a call.
#[derive(Clone)]
pub struct Gathered<'a> {
	array: Word,
	array_type: &'a Type,
	lenders: Vec<Lender<'a>>,
	/// Whether the callee can change the items.
	is_mutable: bool,
}

/// A place that lends its value, or each of its items when it is spread.
#[derive(Clone)]
struct Lender<'a> {
	address: Word,
	stored: &'a Type,
	is_spread: bool,
}

impl<'a> Body<'_, 'a> {
	/// The array that a parameter receives.
	pub fn gather(
		&mut self,
		parts: &[VariadicItem],
		(ownership, value_type): (Ownership, &'a Type),
		endings: &mut Vec<Ending<'a>>,
	) -> Result<Word> {
		let lenders: Vec<_> = (parts.iter())
			.map(|part| self.lender(part))
			.collect::<Result<_>>()?;
		let writer = &mut self.writer;
		let length = (lenders.iter()).fold(Word::new(WORD, 0), |length, lender| {
			let count = match lender.is_spread {
				true => writer.count(lender.stored, &lender.address),
				false => Word::new(WORD, 1),
			};
			writer.result(WORD, format_args!("add {length}, {}", count.name))
		});
		let (array, item) = value_type.array().expect("validated gather");
		let slot = writer.temporary(value_type);
		let gathered = Gathered {
			array: writer.select(value_type, array.kind(), &slot),
			array_type: array.value_type,
			lenders,
			is_mutable: ownership == Ownership::Mutable,
		};
		writer.create_items(array.value_type, &length, &gathered.array);
		writer.each_gathered(&gathered, |writer, stored, place, target| {
			writer.lend_value(stored, place, item, target)
		})?;
		endings.push(Ending::Gathered(gathered));
		Ok(slot)
	}

	fn lender(&mut self, part: &VariadicItem) -> Result<Lender<'a>> {
		let (mut address, mut stored) = self.designate(&part.place)?;
		if part.spread {
			let (collection, _) = stored.sequence().expect("validated spread");
			address = (self.writer).contents(stored, collection.kind(), &address);
			stored = collection.value_type;
		}
		Ok(Lender {
			address,
			stored,
			is_spread: part.spread,
		})
	}
}

impl Writer<'_, '_> {
	/// Ends the loan of the items.
	pub fn end_gathered(&mut self, gathered: &Gathered) -> Result<()> {
		let item = item_type(gathered.array_type);
		self.each_gathered(gathered, |writer, stored, place, target| {
			if gathered.is_mutable {
				writer.transfer(Transfer::Return, item, target, stored, place)?;
			}
			writer.release_lent(stored, item, target)
		})?;
		self.release_items_block(gathered.array_type, &gathered.array);
		Ok(())
	}

	/// Runs `write` for each value lent, with its type, its place and that of the item.
	fn each_gathered(
		&mut self,
		gathered: &Gathered,
		mut write: impl FnMut(&mut Self, &Type, &Word, &Word) -> Result<()>,
	) -> Result<()> {
		let counter = self.temporary(&POSITION);
		self.store(&Word::new(WORD, 0), &counter);
		let mut write_next = |writer: &mut Self, stored: &Type, place: &Word| {
			let position = writer.load(WORD, &counter);
			let item = writer.item(gathered.array_type, &gathered.array, &position);
			write(writer, stored, place, &item)?;
			let next = writer.result(WORD, format_args!("add {position}, 1"));
			writer.store(&next, &counter);
			Ok(())
		};
		for lender in &gathered.lenders {
			let (stored, address) = (lender.stored, &lender.address);
			match lender.is_spread {
				true => self.each_item(stored, address, |writer, _, place| {
					write_next(writer, item_type(stored), place)
				})?,
				false => write_next(self, stored, address)?,
			}
		}
		Ok(())
	}
}
