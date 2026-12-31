//! The loops whose rounds several threads share: `design/native-code.md`, section 4.

use std::slice;

use fa_ir::{Block, Label, LocalId, Parallel, PathStep, Place, Statement, Type};

use crate::calls::Ending;
use crate::closures::after_contents;
use crate::convention::Convention;
use crate::function::Body;
use crate::layout::{Layout, stored};
use crate::llvm::{BOOLEAN, Code, Machine, Word};
use crate::runtime::{self, WORD};
use crate::unsupported::Result;

/// A slot of the function that the rounds use, under the same name.
struct Shared<'a> {
	slot: Word,
	kind: Kind<'a>,
}

enum Kind<'a> {
	/// The rounds change nothing here, only in the blocks that the value leads to. So they have
	/// their own copy of its bytes, which LLVM keeps in registers.
	Value(&'a Type),
	/// The address of a place: they have their own copy too.
	Address,
	/// They use the slot itself: a reference finds its view there, and the place of a source keeps
	/// the node that a reader gives it. A row is not a slot.
	Same,
}

impl<'a> Body<'_, 'a> {
	/// Keeps the other threads out of the shared values that the function opens. Such a method never
	/// waits, and its callers see it as a single step. The turns of a worker already do this.
	pub fn hold_contents(&mut self) -> Result<()> {
		for (local, parameter) in (0..).map(LocalId).zip(self.function.parameters()) {
			let Type::Cell(cell) = parameter.value_type.unfold() else {
				continue;
			};
			if cell.worker.is_some() {
				continue;
			}
			let contents_place = Place {
				local,
				path: vec![PathStep::Contents],
			};
			let mut statements = self.function.body.all_statements();
			let opens = |statement: &Statement| match statement {
				Statement::Borrow { place, .. } => *place == contents_place,
				_ => false,
			};
			if statements.any(opens) {
				let (address, _) = self.designate(&contents_place)?;
				let hold = after_contents(&cell.contents.value_type);
				let hold = self.writer.offset(&address, hold);
				self.writer
					.call(&runtime::HOLD_CONTENTS, slice::from_ref(&hold));
				self.at_exit(Ending::LeaveContents(hold));
			}
		}
		Ok(())
	}

	/// Gives the rounds to the runtime, with a function that runs some of them in a row.
	pub fn share_rounds(&mut self, label: Label, parallel: &Parallel, body: &Block) -> Result<()> {
		let shared = self.shared_slots(parallel, body);
		let receiver = self.possible_receiver();
		let code = self.write_rounds(label, parallel, body, &shared)?;

		let frame = self.table(shared.into_iter().map(|shared| shared.slot));
		let threads = match parallel.threads {
			Some(threads) => self.count(threads),
			None => Word::new(WORD, 0),
		};
		let (error, size, release) = match &receiver {
			// The status of a failure is the address of its error, even of one without data.
			Some((errors, slot)) => (slot.clone(), Layout::of(errors).size.max(1), Some(*errors)),
			None => (Word::null(), 0, None),
		};
		let rounds = [
			self.count(parallel.counter),
			self.count(parallel.end),
			Word::new(WORD, u8::from(parallel.is_inclusive)),
			threads,
			code,
			frame,
			error,
			Word::new(WORD, size),
			self.writer.release_of(release)?,
		];
		let rounds = self.table(rounds);
		let status = self.writer.compute(&runtime::RUN_ROUNDS, &[rounds]);
		if receiver.is_none() {
			return Ok(());
		}
		let failed = (self.writer).result(BOOLEAN, format_args!("icmp ne {status}, null"));
		self.choose(&failed, |body, failed| match failed {
			true => body.fail(),
			false => Ok(()),
		})
	}

	/// The value of a counter, which takes a word.
	fn count(&mut self, local: LocalId) -> Word {
		let address = self.address(local);
		self.writer.load(WORD, &address)
	}

	/// Words of 64 bits side by side in the frame.
	fn table(&mut self, words: impl IntoIterator<Item = Word>) -> Word {
		let words: Vec<_> = words.into_iter().collect();
		let table = Code::temporary(&mut self.writer, &format!("[{} x i64]", words.len()), 8);
		for (word, offset) in words.iter().zip((0..).step_by(8)) {
			let place = self.writer.offset(&table, offset);
			self.writer.store(word, &place);
		}
		table
	}

	fn shared_slots(&self, parallel: &Parallel, body: &Block) -> Vec<Shared<'a>> {
		let mut shared = Vec::new();
		for local in body.locals() {
			if local == parallel.counter || local == parallel.end {
				continue;
			}
			if let Some((address, view)) = self.reference_slots(local) {
				let kind = Kind::Address;
				shared.push(Shared {
					slot: address,
					kind,
				});
				shared.extend(view.map(|slot| Shared {
					slot,
					kind: Kind::Same,
				}));
			} else if let Some(slot) = self.declared_address(local) {
				let ty = &self.function.local(local).value_type;
				let kind = match holds_source(ty) || slot.is_row() {
					true => Kind::Same,
					false => Kind::Value(ty),
				};
				shared.push(Shared { slot, kind });
			}
		}
		// Every function of the unit reaches the module values.
		shared.retain(|shared| shared.slot.name.starts_with('%'));
		shared
	}

	/// Writes the function that runs the loop between two values of its counter.
	fn write_rounds(
		&mut self,
		label: Label,
		parallel: &Parallel,
		body: &Block,
		shared: &[Shared<'a>],
	) -> Result<Word> {
		let symbol = self.writer.module.rounds();
		let [frame, error] = [Word::pointer("%.frame"), Convention::error_slot()];
		let [first, end] = ["%.first", "%.end"].map(|name| Word::new(WORD, name));
		let name = symbol.name.clone();
		let header = format!("internal ptr {name}({frame}, {first}, {end}, {error})");
		self.write_apart(Convention::rounds(name), header, |rounds| {
			for (shared, offset) in shared.iter().zip((0..).step_by(8)) {
				let place = rounds.writer.offset(&frame, offset);
				rounds.receive_slot(shared, &place);
			}
			for (local, value) in [(parallel.counter, &first), (parallel.end, &end)] {
				let slot = rounds.address(local);
				rounds.writer.reserve(&slot, "i64", 8);
				rounds.writer.store(value, &slot);
			}
			rounds.prepare_lives(body);
			for local in body.locals() {
				if rounds.declared_address(local).is_some() {
					rounds.filled(&local.into());
				}
			}
			rounds.repeat(label, body)
		})?;
		Ok(symbol)
	}

	/// Gives a slot of the outer function to this one, from its address in the frame.
	fn receive_slot(&mut self, shared: &Shared, place: &Word) {
		let slot = &shared.slot;
		if let Kind::Same = shared.kind {
			let load = format!("{} = load ptr, {place}", slot.name);
			return self.writer.emit(load);
		}
		let outer = self.writer.load(Machine::Pointer, place);
		let (value_type, size, alignment) = match shared.kind {
			Kind::Value(value_type) => {
				let layout = Layout::of(value_type);
				(stored(value_type), layout.size, layout.alignment)
			}
			_ => ("ptr".into(), 8, 8),
		};
		self.writer.reserve(slot, &value_type, alignment);
		self.writer.copy_bytes(&outer, slot, size);
	}
}

/// Whether the value has a source among its own bytes.
fn holds_source(ty: &Type) -> bool {
	match ty {
		Type::Source => true,
		Type::Record(fields) => fields.iter().any(|field| holds_source(&field.value_type)),
		Type::Union(types) => types.iter().any(holds_source),
		Type::Tagged(member) => member.data().is_some_and(holds_source),
		_ => false,
	}
}
