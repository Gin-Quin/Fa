//! Variadic arguments: separate places lent as the items of one array.
//!
//! The array lives for one call. Its items share the blocks of the places, which take back what
//! the callee changed.

use fa_ir::{Ownership, Type, VariadicItem};

use crate::arrays::item_type;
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
			writer.position_after(lender, &length)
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
		let (array, array_type) = (&gathered.array, gathered.array_type);
		let mut start = Word::new(WORD, 0);
		for lender in &gathered.lenders {
			let Lender {
				address, stored, ..
			} = lender;
			if lender.is_spread {
				let length = self.length(address);
				self.each_position(&length, |writer, position| {
					let place = writer.item(stored, address, position);
					let position = format!("add {start}, {}", position.name);
					let position = writer.result(WORD, position);
					let target = writer.item(array_type, array, &position);
					write(writer, item_type(stored), &place, &target)
				})?;
			} else {
				let target = self.item(array_type, array, &start);
				write(self, stored, address, &target)?;
			}
			start = self.position_after(lender, &start);
		}
		Ok(())
	}

	/// The position in the array after the items of a place.
	fn position_after(&mut self, lender: &Lender, start: &Word) -> Word {
		let count = match lender.is_spread {
			true => self.length(&lender.address),
			false => Word::new(WORD, 1),
		};
		self.result(WORD, format_args!("add {start}, {}", count.name))
	}
}
