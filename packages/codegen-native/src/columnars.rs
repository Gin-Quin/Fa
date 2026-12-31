//! Columnars: pools that keep the values of each field together, in pages of a fixed number of
//! slots: `design/native-code.md`, section 3.
//!
//! The address of a page is a multiple of its number of slots, a power of two. An item then has an
//! address of its own, the one of its page plus its slot, and each of its fields is found from it.
//! A `Word` that holds such an address is a row. Only the code that knows rows can read one.

use std::ops::RangeInclusive;

use fa_ir::{ArrayStorage, Field, FunctionId, Ownership, Program, Selection, Type};

use crate::arrays::item_type;
use crate::convention::Convention;
use crate::layout::{Layout, field_offset, stored};
use crate::llvm::{Machine, Word};
use crate::module::{Module, Writer};
use crate::runtime::{self, WORD};
use crate::type_functions::{Transfer, TypeFunction};
use crate::unsupported::{Result, unsupported};

/// The number of bytes that a page takes at most, and its number of slots.
const PAGE_SIZE: u64 = 1 << 16;
const SLOTS: RangeInclusive<u64> = 64..=4096;

/// How a page stores its items: a column for each field, then the number of the page.
#[derive(Clone, Copy)]
pub struct Page {
	slots: u64,
	/// The size of an item in all the columns.
	item_size: u64,
}

impl Page {
	fn of(fields: &[Field]) -> Self {
		let item_size = column(fields, fields.len()).max(1);
		let slots = 1 << (PAGE_SIZE / item_size).max(1).ilog2();
		Self {
			slots: slots.clamp(*SLOTS.start(), *SLOTS.end()),
			item_size,
		}
	}

	fn arguments(self) -> [Word; 2] {
		[self.slots, self.item_size].map(|size| Word::new(WORD, size))
	}
}

/// What the fields before this one take for one item. A column has enough slots to end on the
/// alignment of the next one.
fn column(fields: &[Field], index: usize) -> u64 {
	let sizes = (fields[..index].iter()).map(|field| Layout::of(&field.value_type).size);
	sizes.sum()
}

/// The objects that no columnar takes apart. A function value finds its arguments at ordinary
/// addresses. One that reads an object after the call, or while it waits, needs the place itself.
pub fn whole_objects(program: &Program) -> impl Iterator<Item = &Type> {
	let locals = program.functions.iter().flat_map(|f| &f.locals);
	let signatures = locals.filter_map(|local| match &local.value_type {
		Type::Function(signature) => Some(signature),
		_ => None,
	});
	let parameters = signatures.flat_map(|signature| {
		let is_kept = signature.is_async || signature.result.holds_task();
		(signature.parameters.iter()).filter(move |parameter| {
			parameter.is_followed || is_kept && parameter.ownership != Ownership::Owned
		})
	});
	let types = parameters.map(|parameter| &parameter.value_type);
	types.filter(|ty| matches!(ty, Type::Record(_)))
}

impl Module<'_> {
	/// The pages of a collection that has columns.
	pub fn page(&self, collection: &Type) -> Option<Page> {
		match collection {
			Type::Array(item, ArrayStorage::Columnar) => match &**item {
				Type::Record(_) if self.overview.whole_objects.contains(&**item) => None,
				Type::Record(fields) => Some(Page::of(fields)),
				_ => None,
			},
			_ => None,
		}
	}

	/// How to hold the address that a selection gives.
	pub fn selected_machine(&self, selection: &Selection) -> Machine {
		match self.page(&selection.owner) {
			Some(_) if *item_type(&selection.owner) == selection.item => Machine::Row,
			_ => Machine::Pointer,
		}
	}

	/// Whether a function can have a version for the places that it receives.
	pub fn has_versions(&self, function: FunctionId) -> bool {
		let function = self.program.function(function);
		function.foreign().is_none() && function.platform().is_none()
	}
}

impl Writer<'_, '_> {
	/// The place of the item in a slot of a page.
	pub fn row(&mut self, page: Page, columnar: &Word, slot: &Word) -> Word {
		let Page { slots, .. } = page;
		let pages = self.load(Machine::Pointer, columnar);
		let number = self.result(WORD, format_args!("lshr {slot}, {}", slots.ilog2()));
		let start = format!("getelementptr inbounds ptr, {pages}, {number}");
		let start = self.result(Machine::Pointer, start);
		// LLVM reads the slot again from the address when it knows the bits that the page leaves.
		let start = format!("load ptr, {start}, !align !{{i64 {slots}}}");
		let start = self.result(Machine::Pointer, start);
		let start = self.result(WORD, format_args!("ptrtoint {start} to {WORD}"));
		let inside = self.result(WORD, format_args!("and {slot}, {}", slots - 1));
		let row = self.result(WORD, format_args!("or disjoint {start}, {}", inside.name));
		self.result(Machine::Row, format_args!("inttoptr {row} to ptr"))
	}

	/// The start of the page of a row, and its slot there.
	fn open_row(&mut self, page: Page, row: &Word) -> [Word; 2] {
		let mask = page.slots - 1;
		let row = self.result(WORD, format_args!("ptrtoint {row} to {WORD}"));
		let slot = self.result(WORD, format_args!("and {row}, {mask}"));
		let start = self.result(WORD, format_args!("and {row}, {}", !(mask as i64)));
		let start = self.result(Machine::Pointer, format_args!("inttoptr {start} to ptr"));
		[start, slot]
	}

	/// The address of a field of a record.
	pub fn field(&mut self, record: &Word, fields: &[Field], index: usize) -> Word {
		if !record.is_row() {
			return self.offset(record, field_offset(fields, index));
		}
		let page = Page::of(fields);
		let [start, slot] = self.open_row(page, record);
		let start = self.offset(&start, page.slots * column(fields, index));
		let item = stored(&fields[index].value_type);
		let place = format!("getelementptr inbounds {item}, {start}, {slot}");
		self.result(Machine::Pointer, place)
	}

	/// The slot of a row in its columnar.
	pub fn slot_of_row(&mut self, page: Page, row: &Word) -> Word {
		let [start, slot] = self.open_row(page, row);
		let number = self.offset(&start, page.slots * page.item_size);
		let number = self.load(WORD, &number);
		let first = self.result(WORD, format_args!("mul {number}, {}", page.slots));
		self.result(WORD, format_args!("add {first}, {}", slot.name))
	}

	/// The place of a value whose parts stand together: that of its bytes when it is a row.
	pub fn whole(&mut self, value_type: &Type, address: &Word) -> Result<Word> {
		if !address.is_row() {
			return Ok(address.clone());
		}
		let whole = self.temporary(value_type);
		let gather = TypeFunction::Gather(value_type.clone());
		self.call_type_function(gather, &[address, &whole])?;
		Ok(whole)
	}

	/// Gives the bytes of a value to a place that owns nothing.
	pub fn move_bytes(&mut self, value_type: &Type, source: &Word, target: &Word) -> Result<()> {
		if target.is_row() {
			let scatter = TypeFunction::Scatter(value_type.clone());
			return self.call_type_function(scatter, &[source, target]);
		}
		self.copy_bytes(source, target, Layout::of(value_type).size);
		Ok(())
	}

	/// Copies the bytes of each field between a row and an ordinary place.
	pub fn copy_fields(&mut self, value_type: &Type, source: &Word, target: &Word) {
		let fields = value_type.fields().expect("an object");
		for (index, field) in fields.iter().enumerate() {
			let [source, target] = [source, target].map(|side| self.field(side, fields, index));
			self.copy_bytes(&source, &target, Layout::of(&field.value_type).size);
		}
	}

	/// A transfer from a row or to a row, by ordinary places.
	pub fn transfer_row(
		&mut self,
		transfer: Transfer,
		from: &Type,
		source: &Word,
		to: &Type,
		target: &Word,
	) -> Result<()> {
		let given = self.whole(from, source)?;
		let received = match transfer {
			_ if !target.is_row() => target.clone(),
			Transfer::Return => self.whole(to, target)?,
			_ => self.temporary(to),
		};
		self.transfer(transfer, from, &given, to, &received)?;
		// The move emptied the copy.
		if source.is_row() && transfer == Transfer::Move && Layout::of(from).managed {
			self.move_bytes(from, &given, source)?;
		}
		if target.is_row() {
			self.move_bytes(to, &received, target)?;
		}
		Ok(())
	}

	/// How to call a function with these arguments. A row and a present place go to another version
	/// of the function, which each unit writes when it needs it.
	pub fn callee(&mut self, id: FunctionId, arguments: &[Word]) -> Result<Convention> {
		let convention = self.module.convention(id);
		let places: Vec<_> = (arguments.iter().enumerate())
			.map(|(position, argument)| (position, argument.machine))
			.filter(|(_, machine)| matches!(machine, Machine::Row | Machine::Present(_)))
			.collect();
		if places.is_empty() {
			return Ok(convention);
		}
		if !self.module.has_versions(id) {
			return unsupported("a part of a columnar given to a function without a body");
		}
		let symbol = self.type_function(TypeFunction::Version(id, places.clone()))?;
		Ok(convention.version(symbol.name, &places))
	}

	/// Makes room for more items after the last slot, which hold anything.
	pub fn extend_pages(&mut self, page: Page, columnar: &Word, count: &Word) {
		let [slots, item_size] = page.arguments();
		let arguments = [columnar.clone(), count.clone(), slots, item_size];
		self.call(&runtime::COLUMNAR_EXTEND, &arguments);
	}

	/// Gives the slot of a new item of a pool, which holds anything.
	pub fn open_slot(&mut self, pool_type: &Type, pool: &Word) -> Word {
		let Some(page) = self.module.page(pool_type) else {
			let size = Word::new(WORD, Layout::of(item_type(pool_type)).size);
			return self.compute(&runtime::POOL_OPEN, &[pool.clone(), size]);
		};
		let [slots, item_size] = page.arguments();
		self.compute(&runtime::COLUMNAR_OPEN, &[pool.clone(), slots, item_size])
	}

	pub fn release_pages(&mut self, page: Page, columnar: &Word) {
		let [slots, _] = page.arguments();
		self.call(&runtime::COLUMNAR_RELEASE, &[columnar.clone(), slots]);
	}

	/// A pool of the items of a columnar, which shares what they own.
	pub fn lend_as_pool(&mut self, collection: &Type, columnar: &Word) -> Result<Option<Word>> {
		if self.module.page(collection).is_none() {
			return Ok(None);
		}
		let item = Box::new(item_type(collection).clone());
		let pool = Type::Array(item, ArrayStorage::Pool);
		let lent = self.temporary(&pool);
		self.transfer(Transfer::Lend, collection, columnar, &pool, &lent)?;
		Ok(Some(lent))
	}
}
