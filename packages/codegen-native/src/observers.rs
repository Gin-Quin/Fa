//! Sources and observers: `design/native-code.md`, section 4.
//!
//! The place of a source holds the address of its node, or null while nobody needs one. The runtime
//! makes the node there, so a source always comes by its place.

use fa_ir::{Builtin, Kind, Operand, Place, SourcePath, SourceStep, Type};
use fa_operations::observers::StepKind;

use crate::function::Body;
use crate::layout::Layout;
use crate::llvm::{BOOLEAN, Code, Machine, Word};
use crate::module::Writer;
use crate::runtime::{self, WORD};
use crate::type_functions::Transfer;
use crate::unsupported::Result;

/// The size of a step: its kind, then the address of its value.
const STEP: u64 = 16;

impl Body<'_, '_> {
	/// The statement `read`.
	pub fn read_source(&mut self, path: &SourcePath) -> Result<()> {
		self.find_source(&path.source, |body, source| {
			let Some(source) = source else { return Ok(()) };
			let [steps, count] = body.steps(path)?;
			(body.writer).call(&runtime::SOURCE_READ, &[source.clone(), steps, count]);
			Ok(())
		})
	}

	/// The statement `change`. Nobody depends on a source without a node.
	pub fn change_source(&mut self, path: &SourcePath) -> Result<()> {
		self.find_source(&path.source, |body, source| {
			let Some(source) = source else { return Ok(()) };
			let node = body.writer.load(Machine::Pointer, source);
			let exists = (body.writer).result(BOOLEAN, format_args!("icmp ne {node}, null"));
			body.choose(&exists, |body, exists| {
				if exists {
					let [steps, count] = body.steps(path)?;
					(body.writer).call(&runtime::SOURCE_CHANGE, &[node.clone(), steps, count]);
				}
				Ok(())
			})
		})
	}

	/// Writes a new source, or another handle on the one at the end of a path.
	pub fn source(&mut self, path: Option<&SourcePath>, to: &Type, target: &Word) -> Result<()> {
		let Some(path) = path else {
			let place = self.writer.select(to, Kind::Source, target);
			self.writer.store(&Word::null(), &place);
			return Ok(());
		};
		self.find_source(&path.source, |body, source| {
			let Some(source) = source else {
				return body.writer.store_empty(&Type::None, to, target);
			};
			let [steps, count] = body.steps(path)?;
			let part =
				(body.writer).compute(&runtime::SOURCE_PART, &[source.clone(), steps, count]);
			let place = body.writer.select(to, Kind::Source, target);
			body.writer.store(&part, &place);
			Ok(())
		})
	}

	/// Writes what stands for a part of one of the places. A place that holds `none` gives a null
	/// address.
	pub fn source_among(&mut self, places: &[Place], to: &Type, target: &Word) -> Result<()> {
		let count = places.len();
		let sources = Code::temporary(&mut self.writer, &format!("[{count} x ptr]"), 8);
		for (place, offset) in places.iter().zip((0..).step_by(8)) {
			self.find_source(place, |body, source| {
				let entry = body.writer.offset(&sources, offset);
				body.writer.store(source.unwrap_or(&Word::null()), &entry);
				Ok(())
			})?;
		}
		let count = Word::new(WORD, count);
		let among = (self.writer).compute(&runtime::SOURCE_AMONG, &[sources, count]);
		let place = self.writer.select(to, Kind::Source, target);
		self.writer.store(&among, &place);
		Ok(())
	}

	/// Runs `write` with the address of a source, or without any when its place holds `none`.
	fn find_source(
		&mut self,
		place: &Place,
		mut write: impl FnMut(&mut Self, Option<&Word>) -> Result<()>,
	) -> Result<()> {
		let (address, stored) = self.locate(place)?;
		if *stored == Type::Source {
			return write(self, Some(&address));
		}
		let present = self.writer.holds(stored, &address, Kind::Source);
		self.choose(&present, |body, present| {
			let source = present.then(|| body.writer.payload(stored, &address));
			write(body, source.as_ref())
		})
	}

	/// The address of the steps of a path and their number.
	fn steps(&mut self, path: &SourcePath) -> Result<[Word; 2]> {
		let count = path.steps.len();
		let storage = format!("[{count} x {{ {WORD}, ptr }}]");
		let steps = Code::temporary(&mut self.writer, &storage, 8);
		for (step, offset) in path.steps.iter().zip((0..).step_by(STEP as usize)) {
			let (kind, value) = self.step(step)?;
			for (part, offset) in [(Word::new(WORD, kind as u64), offset), (value, offset + 8)] {
				let place = self.writer.offset(&steps, offset);
				self.writer.store(&part, &place);
			}
		}
		Ok([steps, Word::new(WORD, count)])
	}

	fn step(&mut self, step: &SourceStep) -> Result<(StepKind, Word)> {
		Ok(match step {
			SourceStep::Field(name) => (StepKind::Name, self.writer.module.text(name)),
			SourceStep::Length => (StepKind::Length, Word::null()),
			SourceStep::Items => (StepKind::Items, Word::null()),
			SourceStep::Present => (StepKind::Present, Word::null()),
			SourceStep::Item(key) if self.operand_type(key) == Type::String => {
				(StepKind::Name, self.read(key, &Type::String)?)
			}
			SourceStep::Item(key) => {
				let key = self.integer(key)?;
				(StepKind::Position, self.writer.lend(&key))
			}
		})
	}

	/// An operation on an observer. The runtime takes the function that it receives.
	pub fn observer_call(&mut self, operation: Builtin, arguments: &[Operand]) -> Result<()> {
		let [observer, code @ ..] = arguments else {
			unreachable!("validated call")
		};
		let mut inputs = vec![self.read(observer, &Type::Observer)?];
		for code in code {
			let value_type = self.operand_type(code);
			let function = self.writer.temporary(&value_type);
			self.store_operand(code, &value_type, &function)?;
			inputs.extend(self.writer.load_function(&function));
		}
		let function = match operation {
			Builtin::ObserverWatch => &runtime::OBSERVER_WATCH,
			Builtin::ObserverDerive => &runtime::OBSERVER_DERIVE,
			Builtin::ObserverRefresh => &runtime::OBSERVER_REFRESH,
			_ => &runtime::OBSERVER_END,
		};
		self.writer.call(function, &inputs);
		Ok(())
	}
}

impl Writer<'_, '_> {
	/// Both places share the node, and a copy is a handle that has its own end.
	pub fn transfer_source(&mut self, transfer: Transfer, source: &Word, target: &Word) {
		if transfer == Transfer::Copy {
			// A path without a step: any address does for the array of its steps.
			let path = [source.clone(), source.clone(), Word::new(WORD, 0)];
			let copy = self.compute(&runtime::SOURCE_PART, &path);
			return self.store(&copy, target);
		}
		self.call(&runtime::SOURCE_OPEN, std::slice::from_ref(source));
		self.copy_bytes(source, target, Layout::of(&Type::Source).size);
	}
}
