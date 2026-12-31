//! The operations that walk a value by its type: `design/native-code.md`, section 5.
//!
//! An operation on a scalar is written in place. On an aggregate it is a call of a function that
//! the module writes once for the type.

use std::fmt::{self, Display, Formatter};
use std::ptr;
use std::sync::Arc;

use fa_ir::{Cell, FunctionId, FunctionType, Kind, Type};

use crate::closures::Capture;
use crate::comparison::Equality;
use crate::function;
use crate::integers::Bounded;
use crate::layout::{
	Layout, Number, VIEW_OFFSET, field_offset, integers, nullable, payload_offset, tag_type,
};
use crate::llvm::{BOOLEAN, Machine, Word, list, shortened, symbol};
use crate::module::{Module, SHARED, Writer};
use crate::printing::Context;
use crate::runtime;
use crate::unsupported::{Result, unsupported};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TypeFunction {
	/// Writes a value of the first type as a value of the second one, in a place that owns
	/// nothing. `void (ptr source, ptr target)`.
	Transfer(Transfer, Type, Type),
	/// Gives back the blocks of a value. The place still holds the bits. `void (ptr value)`.
	Release(Type),
	/// Gives back the blocks that a value of the first type needed when it was lent as the second
	/// one. `void (ptr lent)`.
	ReleaseLent(Type, Type),
	/// Copies the bytes of a row to an ordinary place. `void (ptr row, ptr target)`.
	Gather(Type),
	/// Copies the bytes of an ordinary place to a row. `void (ptr source, ptr row)`.
	Scatter(Type),
	/// Negative, zero or positive, as an item comes before, with or after another one in a sorted
	/// array. `i32 (ptr left, ptr right)`.
	Order(Type),
	/// Whether two values are equal. `i1 (ptr left, ptr right)`.
	Equal(Equality, Type, Type),
	/// The hash of a key. `i64 (ptr key)`.
	Hash(Type),
	/// Gives an entry to a set or a map. Whether its key is new. `i1 (ptr table, ptr entry)`.
	Put(Type),
	/// Adds the text of a value to the text under construction. `void (ptr value)`.
	Print(Context, Type),
	/// The entry of a function value that captured the first parameters of a function: the
	/// convention of a [`FunctionType`] with the others.
	Closure(FunctionId, Vec<Capture>),
	/// The version of a function that receives another kind of address for these parameters.
	Version(FunctionId, Vec<(usize, Machine)>),
	/// Calls a destructor for the value at an address, which can be a row. `void (ptr value)`.
	Destroy(FunctionId, Machine),
	/// The entry of a forwarded callback, which has this type.
	Forward(FunctionType),
	/// The coroutine of the task that calls a function with these arguments. It answers its frame
	/// before the call.
	Start(FunctionId, Vec<Capture>),
	/// Gives back the blocks of the contents of a worker that shows some of them. `void (ptr
	/// contents)`.
	Close(Arc<Cell>),
	/// A new environment with the values that a worker shows. `ptr (ptr handle)`.
	Collect(Arc<Cell>),
	/// Which values differ in two of these environments. `i64 (ptr left, ptr right)`.
	Compare(Arc<Cell>),
	/// Ends the program after an operation on two integers with these registers.
	/// `void (i32 operator, left, right, ptr type name, ptr location)`.
	StopOverflow([Number; 2]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Transfer {
	/// The source keeps its value and the target has an independent one.
	Copy,
	/// The target takes what it needs from the source, where zeros replace it.
	Move,
	/// The target shares the blocks of the source, which keeps them. `ReleaseLent` ends the loan.
	Lend,
	/// The source replaces the value that it was lent, and `ReleaseLent` still ends its loan. The
	/// target keeps the fields that the source does not have.
	Return,
}

/// What stands for a type in the name of a function.
pub fn name(value_type: &Type) -> String {
	shortened(&value_type.to_string())
}

/// The name of the function in the module.
impl Display for TypeFunction {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		let name = match self {
			Self::Transfer(Transfer::Copy, from, to) => {
				format!("copy {} to {}", name(from), name(to))
			}
			Self::Transfer(Transfer::Move, from, to) => {
				format!("move {} to {}", name(from), name(to))
			}
			Self::Transfer(Transfer::Lend, from, to) => {
				format!("lend {} as {}", name(from), name(to))
			}
			Self::Transfer(Transfer::Return, from, to) => {
				format!("return {} as {}", name(from), name(to))
			}
			Self::Release(value_type) => format!("release {}", name(value_type)),
			Self::ReleaseLent(from, to) => format!("release {} lent as {}", name(from), name(to)),
			Self::Gather(value_type) => format!("gather {}", name(value_type)),
			Self::Scatter(value_type) => format!("scatter {}", name(value_type)),
			Self::Order(value_type) => format!("order {}", name(value_type)),
			Self::Equal(Equality::Values, left, right) => {
				format!("equal {} and {}", name(left), name(right))
			}
			Self::Equal(Equality::Keys, left, right) => {
				format!("same key {} and {}", name(left), name(right))
			}
			Self::Hash(value_type) => format!("hash {}", name(value_type)),
			Self::Put(value_type) => format!("put {}", name(value_type)),
			Self::Print(Context::Alone, value_type) => format!("print {}", name(value_type)),
			Self::Print(Context::Inside, value_type) => {
				format!("print inside {}", name(value_type))
			}
			Self::Version(function, places) => {
				let places = places.iter().map(|(position, machine)| match machine {
					Machine::Row => format!("row {position}"),
					Machine::Present(false) => format!("present {position}"),
					_ => format!("present row {position}"),
				});
				let places: Vec<_> = places.collect();
				format!("function {} for ({})", function.0, list(&places))
			}
			Self::Destroy(destructor, Machine::Row) => {
				format!("destroy the row of {}", destructor.index())
			}
			Self::Destroy(destructor, _) => format!("destroy {}", destructor.index()),
			Self::Closure(function, captures) => {
				format!("closure {} of ({})", function.0, list(captures))
			}
			Self::Forward(signature) => {
				format!(
					"forward {}",
					name(&Type::Function(Box::new(signature.clone())))
				)
			}
			Self::Start(function, captures) => {
				format!("start {} with ({})", function.0, list(captures))
			}
			Self::Close(worker) => format!("close {}", name(&Type::Cell(worker.clone()))),
			Self::Collect(worker) => format!("collect {}", name(&Type::Cell(worker.clone()))),
			Self::Compare(worker) => format!("compare {}", name(&Type::Cell(worker.clone()))),
			Self::StopOverflow([left, right]) => format!("stop overflow {left} {right}"),
		};
		output.write_str(&symbol(&name))
	}
}

impl TypeFunction {
	pub fn write(&self, module: &mut Module<'_>, symbol: &str) -> Result<()> {
		if let Self::Version(function, places) = self {
			return function::write_version(module, *function, symbol, places);
		}
		let mut writer = module.writer();
		let [first, second] = ["%.first", "%.second"].map(Word::pointer);
		let (result, parameters) = match self {
			Self::Transfer(transfer, from, to) => {
				writer.transfer_parts(*transfer, from, &first, to, &second)?;
				writer.close("ret void");
				("void", format!("{first}, {second}"))
			}
			Self::Release(value_type) => {
				writer.release_parts(value_type, &first)?;
				writer.close("ret void");
				("void", first.to_string())
			}
			Self::ReleaseLent(from, to) => {
				writer.release_lent_parts(from, to, &first)?;
				writer.close("ret void");
				("void", first.to_string())
			}
			Self::Gather(value_type) => {
				writer.copy_fields(value_type, &first.as_row(), &second);
				writer.close("ret void");
				("void", format!("{first}, {second}"))
			}
			Self::Scatter(value_type) => {
				writer.copy_fields(value_type, &first, &second.as_row());
				writer.close("ret void");
				("void", format!("{first}, {second}"))
			}
			Self::Order(value_type) => {
				let order = writer.order(value_type, &first, &second)?;
				writer.close(format_args!("ret {order}"));
				("i32", format!("{first}, {second}"))
			}
			Self::Equal(equality, left, right) => {
				writer.return_equal(*equality, (left, &first), (right, &second))?;
				("zeroext i1", format!("{first}, {second}"))
			}
			Self::Hash(value_type) => {
				let hash = writer.hash_parts(value_type, &first)?;
				writer.close(format_args!("ret {hash}"));
				("i64", first.to_string())
			}
			Self::Put(value_type) => {
				let is_new = writer.put_entry(value_type, &first, &second)?;
				writer.close(format_args!("ret {is_new}"));
				("zeroext i1", format!("{first}, {second}"))
			}
			Self::Print(context, value_type) => {
				writer.print_parts(*context, value_type, &first)?;
				writer.close("ret void");
				("void", first.to_string())
			}
			Self::Destroy(destructor, machine) => {
				writer.destroy_parts(*destructor, &Word::new(*machine, &first.name))?;
				writer.close("ret void");
				("void", first.to_string())
			}
			Self::Closure(function, captured) => {
				("ptr", writer.enter_closure(symbol, *function, captured)?)
			}
			Self::Forward(signature) => ("ptr", writer.enter_forward(symbol, signature)),
			Self::Start(function, captures) => ("ptr", writer.enter_task(*function, captures)?),
			Self::Close(worker) => {
				writer.close_parts(worker, &first)?;
				writer.close("ret void");
				("void", first.to_string())
			}
			Self::Collect(worker) => {
				let values = writer.collect_parts(worker, &first)?;
				writer.close(format_args!("ret {values}"));
				("ptr", first.to_string())
			}
			Self::Compare(worker) => {
				let changes = writer.compare_parts(worker, [&first, &second])?;
				writer.close(format_args!("ret {changes}"));
				("i64", format!("{first}, {second}"))
			}
			Self::StopOverflow(sides) => ("void", writer.stop_overflow_parts(*sides)),
			Self::Version(..) => unreachable!("written as a function"),
		};
		writer.finish(format_args!("{SHARED} {result} {symbol}({parameters})"));
		Ok(())
	}
}

impl Writer<'_, '_> {
	/// Another owner of a scalar.
	pub fn copy(&mut self, value: Word, value_type: &Type) -> Result<Word> {
		match value_type {
			Type::String => Ok(self.compute(&runtime::TEXT_COPY, &[value])),
			Type::BigInt => Ok(self.compute(&runtime::BIG_COPY, &[value])),
			Type::Task(_) => Ok(self.compute(&runtime::TASK_COPY, &[value])),
			Type::Observer => Ok(self.compute(&runtime::OBSERVER_COPY, &[value])),
			Type::Cell(_) => Ok(self.compute(&runtime::ENVIRONMENT_COPY, &[value])),
			_ if Layout::of(value_type).managed => {
				unsupported(format_args!("a copy of {value_type}"))
			}
			_ => Ok(value),
		}
	}

	/// Gives back the blocks of the value at an address.
	pub fn release(&mut self, value_type: &Type, address: &Word) -> Result<()> {
		let layout = Layout::of(value_type);
		match layout.scalar {
			_ if !layout.managed => Ok(()),
			_ if address.is_row() => {
				let whole = self.whole(value_type, address)?;
				self.release(value_type, &whole)
			}
			Some(machine) => {
				let value = self.load(machine, address);
				self.release_scalar(value, value_type)
			}
			None => self.call_type_function(TypeFunction::Release(value_type.clone()), &[address]),
		}
	}

	pub fn release_scalar(&mut self, value: Word, value_type: &Type) -> Result<()> {
		match value_type {
			Type::String => self.call(&runtime::TEXT_RELEASE, &[value]),
			Type::BigInt => self.call(&runtime::BIG_RELEASE, &[value]),
			Type::Task(_) => self.call(&runtime::TASK_RELEASE, &[value]),
			Type::Observer => self.call(&runtime::OBSERVER_RELEASE, &[value]),
			Type::Cell(_) => self.call(&runtime::ENVIRONMENT_RELEASE, &[value]),
			_ if Layout::of(value_type).managed => {
				return unsupported(format_args!("the release of {value_type}"));
			}
			_ => {}
		}
		Ok(())
	}

	fn release_parts(&mut self, value_type: &Type, address: &Word) -> Result<()> {
		match value_type {
			Type::Union(_) => {
				self.each_alternative(value_type, address, |writer, part, payload| {
					writer.release(part, payload)
				})
			}
			Type::Record(fields) => (fields.iter().enumerate()).try_for_each(|(index, field)| {
				let part = self.offset(address, field_offset(fields, index));
				self.release(&field.value_type, &part)
			}),
			Type::Tagged(member) => {
				(member.data().into_iter()).try_for_each(|data| self.release(data, address))
			}
			Type::Array(..) | Type::Bytes | Type::Set(_) | Type::Map(_) => {
				self.release_items(value_type, address)
			}
			Type::Function(_) => {
				self.release_function(address);
				Ok(())
			}
			Type::Source => {
				let node = self.load(Machine::Pointer, address);
				self.call(&runtime::SOURCE_RELEASE, &[node]);
				Ok(())
			}
			Type::Recursive(_) => {
				let (contents, block) = self.open(value_type, address);
				self.release_block(&block, TypeFunction::Release(contents.clone()))
			}
			Type::Selection(selection) => {
				let view = self.offset(address, VIEW_OFFSET);
				self.release(&selection.item, &view)
			}
			_ => match Layout::of(value_type).scalar {
				Some(machine) => {
					let value = self.load(machine, address);
					self.release_scalar(value, value_type)
				}
				None => unsupported(format_args!("the release of {value_type}")),
			},
		}
	}

	/// Ends the loan of a value of `from`, which the place at `address` holds as a value of `to`.
	pub fn release_lent(&mut self, from: &Type, to: &Type, address: &Word) -> Result<()> {
		if !lends_in_new_blocks(from, to) {
			return Ok(());
		}
		let address = &self.whole(to, address)?;
		let function = TypeFunction::ReleaseLent(from.clone(), to.clone());
		self.call_type_function(function, &[address])
	}

	fn release_lent_parts(&mut self, from: &Type, to: &Type, address: &Word) -> Result<()> {
		match (from, to) {
			(_, Type::Union(_)) => {
				let shared: Vec<_> = from.shared(to).collect();
				self.each_alternative(to, address, |writer, part, payload| {
					let given = shared.iter().find(|(_, paired)| ptr::eq(*paired, part));
					given.map_or(Ok(()), |(given, _)| {
						writer.release_lent(given, part, payload)
					})
				})
			}
			(Type::Union(_), _) => (from.shared(to))
				.try_for_each(|(given, part)| self.release_lent(given, part, address)),
			(Type::Record(given), Type::Record(fields)) => (fields.iter().enumerate())
				.try_for_each(|(index, field)| {
					let position = field.position_in(given, index).expect("validated loan");
					let part = self.offset(address, field_offset(fields, index));
					let given = &given[position].value_type;
					self.release_lent(given, &field.value_type, &part)
				}),
			(Type::Tagged(given), Type::Tagged(member)) => (given.data().into_iter())
				.zip(member.data())
				.try_for_each(|(given, data)| self.release_lent(given, data, address)),
			(_, Type::Recursive(_)) => self.release_lent_block(from, to, address),
			(Type::Recursive(_), _) => self.release_lent(from.unfold(), to, address),
			_ => self.release_lent_items(from, to, address),
		}
	}

	/// Writes the value at `source` as a value of `to` at `target`, which owns nothing yet.
	pub fn transfer(
		&mut self,
		transfer: Transfer,
		from: &Type,
		source: &Word,
		to: &Type,
		target: &Word,
	) -> Result<()> {
		if source.is_row() || target.is_row() {
			return self.transfer_row(transfer, from, source, to, target);
		}
		let before = Layout::of(from);
		if let Some(machine) = before.scalar {
			let mut value = self.load(machine, source);
			match transfer {
				Transfer::Copy => value = self.copy(value, from)?,
				Transfer::Move if before.managed => self.clear(source, before.size),
				Transfer::Move | Transfer::Lend | Transfer::Return => {}
			}
			return self.store_as(value, from, to, target);
		}
		let shares_source = transfer == Transfer::Lend && from.alternative(Kind::Source).is_some();
		if from == to && (transfer != Transfer::Copy || !before.managed) && !shares_source {
			self.copy_bytes(source, target, before.size);
			if before.managed && transfer == Transfer::Move {
				self.clear(source, before.size);
			}
			return Ok(());
		}
		let function = TypeFunction::Transfer(transfer, from.clone(), to.clone());
		self.call_type_function(function, &[source, target])
	}

	/// Moves a value out of a place that nothing reads again, and releases what stays there.
	pub fn hand_over(
		&mut self,
		from: &Type,
		source: &Word,
		to: &Type,
		target: &Word,
	) -> Result<()> {
		if from == to {
			return self.move_bytes(from, source, target);
		}
		self.transfer(Transfer::Move, from, source, to, target)?;
		match moves_whole(from, to) {
			true => Ok(()),
			false => self.release(from, source),
		}
	}

	fn transfer_parts(
		&mut self,
		transfer: Transfer,
		from: &Type,
		source: &Word,
		to: &Type,
		target: &Word,
	) -> Result<()> {
		match (from, to) {
			(Type::Union(_), _) => self.each_alternative(from, source, |writer, part, payload| {
				// The checker proved that the value does not hold an alternative without a pair.
				match pair(transfer, from, part, to) {
					Some(_) => writer.transfer(transfer, part, payload, to, target),
					// A reference to nothing lent it.
					None if transfer == Transfer::Return && *part == Type::None => Ok(()),
					None => {
						writer.close("unreachable");
						Ok(())
					}
				}
			}),
			(_, Type::Union(alternatives)) => {
				let Some(tag) = pair(transfer, from, from, to) else {
					return unsupported(format_args!("storing {from} in {to}"));
				};
				self.store_tag(to, tag, target);
				let payload = self.offset(target, payload_offset(to));
				self.transfer(transfer, from, source, &alternatives[tag], &payload)
			}
			(Type::Record(given), Type::Record(fields)) => (fields.iter().enumerate())
				.try_for_each(|(index, field)| {
					let position = match field.position_in(given, index) {
						Some(position) => position,
						None if transfer == Transfer::Return => return Ok(()),
						None => unreachable!("validated store"),
					};
					let source = self.offset(source, field_offset(given, position));
					let target = self.offset(target, field_offset(fields, index));
					let given = &given[position].value_type;
					self.transfer(transfer, given, &source, &field.value_type, &target)
				}),
			(Type::Tagged(given), Type::Tagged(member)) => match (given.data(), member.data()) {
				(Some(given), Some(data)) => self.transfer(transfer, given, source, data, target),
				_ => Ok(()),
			},
			(Type::Array(..) | Type::Bytes, Type::Array(..) | Type::Bytes) => {
				self.transfer_items(transfer, from, source, to, target)
			}
			(Type::Function(_), _) if from == to => {
				self.copy_function(source, target);
				Ok(())
			}
			(Type::Source, Type::Source) => {
				self.transfer_source(transfer, source, target);
				Ok(())
			}
			(_, Type::Recursive(_)) => self.transfer_block(transfer, from, source, to, target),
			(Type::Recursive(_), _) => {
				let (contents, block) = self.open(from, source);
				self.transfer(transfer, contents, &block, to, target)
			}
			(Type::Selection(selection), Type::Selection(_)) => {
				self.copy_bytes(source, target, VIEW_OFFSET);
				let [source, target] = [source, target].map(|side| self.offset(side, VIEW_OFFSET));
				let item = selection.item.unfold();
				self.transfer(transfer, item, &source, item, &target)
			}
			(Type::Set(_) | Type::Map(_), _) if from == to => self.copy_table(from, source, target),
			(Type::Set(_) | Type::Map(_), _) => unreachable!("validated table store"),
			_ => unsupported(format_args!("storing {from} in {to}")),
		}
	}

	/// Prepares the place of a new value: the tag of its alternative, when the type is a union, and
	/// its block, when the alternative is recursive. Gives the place of what stays to write.
	pub fn select(&mut self, to: &Type, kind: Kind<'_>, target: &Word) -> Word {
		if let Type::Union(_) = to {
			self.store_tag(to, tag_of(to, kind), target);
		}
		let place = self.payload(to, target);
		match part(to, kind) {
			recursive @ Type::Recursive(_) => self.create_block(recursive, &place),
			_ => place,
		}
	}

	/// Writes the position of the alternative that a union holds, before its payload.
	fn store_tag(&mut self, union: &Type, tag: usize, target: &Word) {
		let alternatives = union.alternatives();
		match nullable(alternatives) {
			// The payload is the address.
			Some(_) if alternatives[tag] != Type::None => {}
			Some(_) => self.store(&Word::null(), target),
			None => self.store(&Word::new(tag_type(alternatives), tag), target),
		}
	}

	/// The position of the alternative that a union holds.
	pub fn load_tag(&mut self, union: &Type, address: &Word) -> Word {
		let alternatives = union.alternatives();
		let machine = tag_type(alternatives);
		if nullable(alternatives).is_none() {
			return self.load(machine, address);
		}
		let start = self.load(Machine::Pointer, address);
		let is_none = self.result(BOOLEAN, format_args!("icmp eq {start}, null"));
		self.result(machine, format_args!("zext {is_none} to {machine}"))
	}

	/// Writes a value without bytes, such as `none`, as a value of `to`.
	pub fn store_empty(&mut self, part: &Type, to: &Type, target: &Word) -> Result<()> {
		if let Type::Union(_) = to {
			self.store_tag(to, tag_of(to, part.kind().expect("a value")), target);
		}
		Ok(())
	}

	/// Writes a scalar, which the target then owns, as a value of `to`.
	pub fn store_as(&mut self, value: Word, from: &Type, to: &Type, target: &Word) -> Result<()> {
		let Type::Union(alternatives) = to else {
			let value = self.convert(value, from, to)?;
			self.store(&value, target);
			return Ok(());
		};
		let Some(tag) = pair(Transfer::Copy, from, from, to) else {
			return unsupported(format_args!("storing {from} in {to}"));
		};
		// The value decides between two integer alternatives.
		if to.both_integer_kinds()
			&& let (Type::Integer(given), Type::Integer(range)) = (from, &alternatives[tag])
			&& !range.includes(*given)
		{
			let other = (alternatives.iter().enumerate())
				.position(|(other, part)| other != tag && matches!(part, Type::Integer(_)));
			let bounded = Bounded {
				word: value.clone(),
				range: *given,
			};
			let fits = self.is_in(&bounded, *range);
			return self.choose(fits, |writer, fits| {
				let tag = if fits { tag } else { other.expect("two kinds") };
				writer.store_alternative(value.clone(), from, to, tag, target)
			});
		}
		self.store_alternative(value, from, to, tag, target)
	}

	fn store_alternative(
		&mut self,
		value: Word,
		from: &Type,
		to: &Type,
		tag: usize,
		target: &Word,
	) -> Result<()> {
		let alternatives = to.alternatives();
		self.store_tag(to, tag, target);
		let payload = self.offset(target, payload_offset(to));
		self.store_as(value, from, &alternatives[tag], &payload)
	}

	/// Runs `write` for a condition that holds and for one that does not.
	pub fn choose(
		&mut self,
		condition: Word,
		mut write: impl FnMut(&mut Self, bool) -> Result<()>,
	) -> Result<()> {
		let [holds, fails, end] = [(); 3].map(|()| self.label());
		self.branch(&condition, &holds, &fails);
		for (label, answer) in [(holds, true), (fails, false)] {
			self.place(&label);
			write(self, answer)?;
			self.jump(&end);
		}
		self.place(&end);
		Ok(())
	}

	/// The same value in the scalar layout of another type, which the checker proved to hold it.
	pub fn convert(&mut self, value: Word, from: &Type, to: &Type) -> Result<Word> {
		match (from, to) {
			_ if from == to => Ok(value),
			(Type::Float32, Type::Float64) => Ok(self.widen(value)),
			_ => match [from, to].map(|side| integers(side).map(Number::of)) {
				[Some(from), Some(to)] => Ok(self.resize(&value, from, to)),
				_ => unsupported(format_args!("storing {from} in {to}")),
			},
		}
	}

	/// Runs `write` for the alternative that a union holds, with the address of its payload.
	pub fn each_alternative(
		&mut self,
		union: &Type,
		address: &Word,
		mut write: impl FnMut(&mut Self, &Type, &Word) -> Result<()>,
	) -> Result<()> {
		let tag = self.load_tag(union, address);
		let payload = self.offset(address, payload_offset(union));
		let end = self.label();
		let cases: Vec<_> = (0..union.alternatives().len())
			.map(|tag| (tag, self.label()))
			.collect();
		let broken = self.label();
		self.switch(&tag, &cases, &broken);
		self.place(&broken);
		self.close("unreachable");
		for ((_, label), alternative) in cases.iter().zip(union.alternatives()) {
			self.place(label);
			write(self, alternative, &payload)?;
			self.jump(&end);
		}
		self.place(&end);
		Ok(())
	}

	/// Whether a union holds the alternative of a kind.
	pub fn holds(&mut self, union: &Type, address: &Word, kind: Kind<'_>) -> Word {
		let tag = self.load_tag(union, address);
		let expected = tag_of(union, kind);
		self.result(BOOLEAN, format_args!("icmp eq {tag}, {expected}"))
	}

	/// Whether a value is one of the alternatives of its type. A type that is not a union is its
	/// own alternative.
	pub fn holds_alternative(&mut self, value_type: &Type, address: &Word, part: &Type) -> Word {
		match value_type {
			Type::Union(_) => self.holds(value_type, address, part.kind().expect("a value")),
			_ => Word::boolean(true),
		}
	}

	/// The address of a value as one of the alternatives of its type, which it holds.
	pub fn alternative(&mut self, address: &Word, stored: &Type, part: &Type) -> Option<Word> {
		match stored {
			_ if stored == part => Some(address.clone()),
			Type::Union(alternatives) if alternatives.contains(part) => {
				Some(self.payload(stored, address))
			}
			_ => None,
		}
	}

	/// The address of the alternative that a value holds.
	pub fn payload(&mut self, value_type: &Type, address: &Word) -> Word {
		match value_type {
			Type::Union(_) => self.offset(address, payload_offset(value_type)),
			_ => address.clone(),
		}
	}

	/// The address of the contents of the alternative of a kind.
	pub fn contents(&mut self, value_type: &Type, kind: Kind<'_>, address: &Word) -> Word {
		let payload = self.payload(value_type, address);
		self.open(part(value_type, kind), &payload).1
	}
}

/// The tag of the alternative of a kind.
fn tag_of(union: &Type, kind: Kind<'_>) -> usize {
	(union.alternatives().iter())
		.position(|alternative| alternative.kind() == Some(kind))
		.expect("validated alternative")
}

/// The alternative of a kind, as the place holds it.
pub fn part<'t>(value_type: &'t Type, kind: Kind<'_>) -> &'t Type {
	&value_type.alternatives()[tag_of(value_type, kind)]
}

/// The tag in `to` of what an alternative of `from` becomes.
fn pair(transfer: Transfer, from: &Type, alternative: &Type, to: &Type) -> Option<usize> {
	let paired = from.counterpart(alternative, to)?;
	// A value that returns was lent by the type that accepts it.
	let accepted = match transfer {
		Transfer::Return => alternative.accepts(paired),
		_ => paired.accepts(alternative),
	};
	let tag = || (to.alternatives().iter()).position(|candidate| ptr::eq(candidate, paired));
	accepted.then(tag)?
}

/// Whether a value that moves to another type leaves nothing to its first owner.
pub fn moves_whole(from: &Type, to: &Type) -> bool {
	(from.shared(to)).all(|(given, part)| given == part || Layout::of(given).scalar.is_some())
}

/// Whether a loan in another type needs blocks of its own: those of an array whose items change.
fn lends_in_new_blocks(from: &Type, to: &Type) -> bool {
	if from == to {
		return false;
	}
	(from.shared(to)).any(|(given, part)| match (given, part) {
		(Type::Array(..) | Type::Bytes, _) | (_, Type::Recursive(_)) => given != part,
		(Type::Recursive(_), _) => lends_in_new_blocks(given.unfold(), part),
		(Type::Record(given), Type::Record(fields)) => {
			(fields.iter().enumerate()).any(|(index, field)| {
				(field.position_in(given, index)).is_some_and(|position| {
					lends_in_new_blocks(&given[position].value_type, &field.value_type)
				})
			})
		}
		(Type::Tagged(given), Type::Tagged(member)) => (given.data().into_iter())
			.zip(member.data())
			.any(|(given, data)| lends_in_new_blocks(given, data)),
		_ => false,
	})
}
