//! Printing: each value adds its text to the one under construction.

use fa_ir::{Field, Kind, Member, Range, Record, Type, field_names, is_tuple, tag_label};

use crate::integers::Bounded;
use crate::layout::{Layout, Number, field_offset, integers};
use crate::llvm::{BOOLEAN, Machine, Word};
use crate::module::Writer;
use crate::runtime;
use crate::type_functions::TypeFunction;
use crate::unsupported::{Result, unsupported};

/// Where a value prints. Only the text of a string depends on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Context {
	Alone,
	/// Inside another value a string takes quotes.
	Inside,
}

impl Writer<'_, '_> {
	/// Adds the text of the value at an address.
	pub fn print(&mut self, context: Context, value_type: &Type, address: &Word) -> Result<()> {
		if let Some(machine) = Layout::of(value_type).scalar {
			let value = self.load(machine, address);
			return self.print_scalar(context, value_type, value);
		}
		let address = &self.whole(value_type, address)?;
		let function = TypeFunction::Print(context, value_type.clone());
		self.call_type_function(function, &[address])
	}

	pub fn print_scalar(&mut self, context: Context, value_type: &Type, value: Word) -> Result<()> {
		match value_type {
			Type::String if context == Context::Inside => {
				self.call(&runtime::PRINT_QUOTED_TEXT, &[value]);
			}
			Type::String => self.call(&runtime::PRINT_TEXT, &[value]),
			Type::Integer(range) if Range::NATIVE_INTEGER.includes(*range) => {
				let word = Number::of(Range::NATIVE_INTEGER);
				let value = self.resize(&value, Number::of(*range), word);
				self.call(&runtime::PRINT_INTEGER, &[value]);
			}
			Type::Integer(range) => {
				let range = *range;
				let value = self.lend(&Bounded { word: value, range });
				self.call(&runtime::PRINT_WIDE_INTEGER, &[value]);
			}
			Type::BigInt => self.call(&runtime::PRINT_BIG, &[value]),
			Type::Float64 => self.call(&runtime::PRINT_FLOAT, &[value]),
			Type::Float32 => {
				let value = self.widen(value);
				self.call(&runtime::PRINT_SINGLE, &[value]);
			}
			Type::Percentage => self.call(&runtime::PRINT_PERCENTAGE, &[value]),
			Type::Boolean => self.print_choice(&value, "true", "false"),
			Type::Task(_) => self.print_literal("<Task>"),
			Type::Observer => self.print_literal("<Subscription>"),
			Type::Cell(_) => self.print_literal("<shared>"),
			Type::Pointer => self.print_literal("<pointer>"),
			Type::Enumeration(members) => self.print_member(members, &value),
			Type::Fields(paths) => {
				let range = integers(value_type).expect("stored as an integer");
				let bits = self.lend(&Bounded { word: value, range });
				let names = self.module.names(paths);
				let count = Word::new(Machine::Integer(64), paths.len());
				self.call(&runtime::PRINT_FIELDS, &[bits, names, count]);
			}
			_ => return unsupported(format_args!("printing {value_type}")),
		}
		Ok(())
	}

	fn print_choice(&mut self, condition: &Word, yes: &str, no: &str) {
		let [yes, no] = [yes, no].map(|text| self.module.text(text));
		let choice = format!("select {condition}, {yes}, {no}");
		let text = self.result(Machine::Pointer, choice);
		self.call(&runtime::PRINT_TEXT, &[text]);
	}

	fn print_member(&mut self, members: &[Member], value: &Word) {
		// The value is one of the members, so the null address never remains.
		let mut text = Word::null();
		for member in members {
			let name = self.module.text(&member.name);
			let is = self.result(BOOLEAN, format_args!("icmp eq {value}, {}", member.value));
			let choice = format!("select {is}, {name}, {text}");
			text = self.result(Machine::Pointer, choice);
		}
		self.call(&runtime::PRINT_TEXT, &[text]);
	}

	pub fn print_literal(&mut self, text: &str) {
		let bytes = self.module.bytes(text);
		let length = Word::new(Machine::Integer(64), text.len());
		self.call(&runtime::PRINT_LITERAL, &[bytes, length]);
	}

	pub fn print_parts(
		&mut self,
		context: Context,
		value_type: &Type,
		address: &Word,
	) -> Result<()> {
		match value_type {
			Type::None => {
				self.print_literal("none");
				Ok(())
			}
			Type::Union(_) => {
				self.each_alternative(value_type, address, |writer, part, payload| {
					writer.print(context, part, payload)
				})
			}
			Type::Record(fields) if value_type.record().is_some_and(Record::is_range) => {
				self.print_range(fields, address)
			}
			Type::Record(fields) => self.print_fields(fields, address),
			Type::Tagged(member) => match member.data() {
				Some(data) if member.is_transparent() => self.print(context, data, address),
				data => {
					self.print_literal(tag_label(&member.tag));
					data.map_or(Ok(()), |data| self.print_data(data, address))
				}
			},
			Type::Function(_) => {
				self.print_literal("<function>");
				Ok(())
			}
			Type::Array(..) | Type::Bytes | Type::Set(_) | Type::Map(_) => {
				self.print_items(value_type, address)
			}
			Type::Recursive(_) => self.print_block(context, value_type, address),
			_ => unsupported(format_args!("printing {value_type}")),
		}
	}

	/// The data of a member. An object has its own braces.
	fn print_data(&mut self, data: &Type, address: &Word) -> Result<()> {
		if let Type::Union(_) = data {
			return self.each_alternative(data, address, Self::print_data);
		}
		if data.kind() == Some(Kind::Object) {
			self.print_literal(" ");
			return self.print(Context::Inside, data, address);
		}
		self.print_literal("(");
		self.print(Context::Inside, data, address)?;
		self.print_literal(")");
		Ok(())
	}

	fn print_fields(&mut self, fields: &[Field], address: &Word) -> Result<()> {
		let tuple = is_tuple(field_names(fields));
		let (open, close) = match tuple {
			true => ("(", ")"),
			false if fields.iter().all(Field::is_private) => ("{", "}"),
			false => ("{ ", " }"),
		};
		// What stands between two values.
		let mut text = String::from(open);
		let mut separator = "";
		for (index, field) in fields.iter().enumerate() {
			if field.is_private() {
				continue;
			}
			text.push_str(separator);
			if !tuple {
				text.push_str(&field.name);
				text.push_str(" = ");
			}
			self.print_literal(&text);
			let part = self.offset(address, field_offset(fields, index));
			self.print(Context::Inside, &field.value_type, &part)?;
			text.clear();
			separator = ", ";
		}
		text.push_str(close);
		self.print_literal(&text);
		Ok(())
	}

	/// `1..=4`: the fields are the start, the end and whether the range includes its end.
	fn print_range(&mut self, fields: &[Field], address: &Word) -> Result<()> {
		let places = [0, 1, 2].map(|index| self.offset(address, field_offset(fields, index)));
		let [start, end, includes_end] = &places;
		let endpoint = &fields[0].value_type;
		self.each_alternative(endpoint, start, |writer, part, payload| match part {
			Type::None => Ok(()),
			_ => writer.print(Context::Inside, part, payload),
		})?;
		self.print_literal("..");
		self.each_alternative(endpoint, end, |writer, part, payload| {
			if *part == Type::None {
				return Ok(());
			}
			let includes_end = writer.load(BOOLEAN, includes_end);
			writer.print_choice(&includes_end, "=", "");
			writer.print(Context::Inside, part, payload)
		})
	}
}
