//! What a worker shows to the others: `design/threads.md`.
//!
//! The runtime keeps the values that the last action left, in an environment that nothing changes.
//! It asks the functions of this file for them, and which ones differ from those before.

use std::sync::Arc;

use fa_ir::{Cell, Constant, Field, Operand, Type};

use crate::closures::{CAPTURED, after_contents};
use crate::comparison::Equality;
use crate::function::Body;
use crate::layout::{Layout, field_offset};
use crate::llvm::{Machine, Word};
use crate::module::Writer;
use crate::runtime::{self, WORD};
use crate::type_functions::{Transfer, TypeFunction};
use crate::unsupported::Result;

/// The part that an observer follows, and the bit of [`Writer::compare_parts`], for each field that a
/// worker shows. The last one stands for all the fields that have none of their own.
fn part(position: usize) -> usize {
	position.min(63)
}

/// The fields that a worker shows, side by side as those of a record.
fn shown_fields(worker: &Cell) -> Vec<Field> {
	worker.shown().map(|(_, field)| field.clone()).collect()
}

impl Body<'_, '_> {
	/// `worker.read`. The observer that runs depends on the field.
	pub fn read_worker(
		&mut self,
		[worker, name]: [&Operand; 2],
		(to, target): (&Type, &Word),
	) -> Result<()> {
		let value_type = self.operand_type(worker);
		let (Type::Cell(cell), Operand::Constant(Constant::String(name))) =
			(value_type.unfold(), name)
		else {
			unreachable!("validated read of a worker")
		};
		let handle = self.read(worker, &value_type)?;
		let place = (self.writer).after_contents(&handle, &cell.contents.value_type);
		let fields = shown_fields(cell);
		let position = fields.iter().position(|field| field.name == *name);
		let position = position.expect("a field that the worker shows");
		let inputs = [place, Word::new(WORD, part(position))];
		let values = self.writer.compute(&runtime::WORKER_READ, &inputs);
		let offset = CAPTURED + field_offset(&fields, position);
		let value = self.writer.offset(&values, offset);
		(self.writer).transfer(
			Transfer::Copy,
			&fields[position].value_type,
			&value,
			to,
			target,
		)?;
		self.writer.call(&runtime::ENVIRONMENT_RELEASE, &[values]);
		Ok(())
	}
}

impl Writer<'_, '_> {
	/// Prepares the worker whose handle stands at an address, once its contents are there.
	pub fn open_worker(&mut self, cell: &Arc<Cell>, address: &Word) -> Result<()> {
		let handle = self.load(Machine::Pointer, address);
		let place = self.after_contents(&handle, &cell.contents.value_type);
		let [collect, compare] = match cell.shown().next() {
			Some(_) => [
				self.type_function(TypeFunction::Collect(cell.clone()))?,
				self.type_function(TypeFunction::Compare(cell.clone()))?,
			],
			None => [Word::null(), Word::null()],
		};
		self.call(&runtime::WORKER_OPEN, &[handle, place, collect, compare]);
		Ok(())
	}

	/// The body of `TypeFunction::Close`.
	pub fn close_parts(&mut self, worker: &Cell, contents: &Word) -> Result<()> {
		let value_type = &worker.contents.value_type;
		self.release(value_type, contents)?;
		let place = self.offset(contents, after_contents(value_type));
		self.call(&runtime::WORKER_CLOSE, &[place]);
		Ok(())
	}

	/// The body of `TypeFunction::Collect`. Gives the environment.
	pub fn collect_parts(&mut self, worker: &Cell, handle: &Word) -> Result<Word> {
		let contents = self.offset(handle, CAPTURED);
		let (contents_type, contents) = self.open(&worker.contents.value_type, &contents);
		let all = contents_type.fields().expect("the fields of a worker");
		let fields = shown_fields(worker);
		let record = Type::Record(fields.clone().into());
		let values = self.create_environment(Layout::of(&record).size, &record)?;
		for (index, (position, field)) in worker.shown().enumerate() {
			let source = self.offset(&contents, field_offset(all, position));
			let target = self.offset(&values, CAPTURED + field_offset(&fields, index));
			let value_type = &field.value_type;
			self.transfer(Transfer::Copy, value_type, &source, value_type, &target)?;
		}
		Ok(values)
	}

	/// The body of `TypeFunction::Compare`. Gives the bits of the values that differ.
	pub fn compare_parts(&mut self, worker: &Cell, sides: [&Word; 2]) -> Result<Word> {
		let fields = shown_fields(worker);
		let mut changes = Word::new(WORD, 0);
		for (index, field) in fields.iter().enumerate() {
			let offset = CAPTURED + field_offset(&fields, index);
			let [one, other] = sides.map(|side| self.offset(side, offset));
			let value_type = &field.value_type;
			let same = self.equal(Equality::Values, (value_type, &one), (value_type, &other))?;
			let bit = 1i64 << part(index);
			let change = self.result(WORD, format_args!("select {same}, {WORD} 0, {WORD} {bit}"));
			changes = self.combine("or", &changes, &change);
		}
		Ok(changes)
	}
}
