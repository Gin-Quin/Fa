//! The code that writes a type as JSON, with the methods of `std.json.Writer`.

use super::{Code, quoted};
use crate::check::Checker;
use crate::checked::{ArrayStorage, Type};

impl Checker<'_> {
	/// The statement that writes this value.
	fn write(&self, code: &mut Code, ty: Type, value: &str) -> String {
		(self.simple_write(ty, value))
			.unwrap_or_else(|| format!("@derivedWrite<{}>(writer, {value})", code.called(ty)))
	}

	/// The same for a type whose code is a call of the writer.
	fn simple_write(&self, ty: Type, value: &str) -> Option<String> {
		Some(match ty {
			Type::None => "writer.text += \"null\"".into(),
			Type::Integer(_) | Type::BigInt | Type::Boolean | Type::BooleanLiteral(_) => {
				format!("writer.text += {value}.toString()")
			}
			Type::Float | Type::FloatLiteral(_) => format!("writer.number({value})"),
			Type::Float32 => format!("writer.single({value})"),
			Type::String | Type::Literal(_) => format!("writer.string({value})"),
			Type::Enumeration(_) => format!("writer.string({value}.toString())"),
			_ => return None,
		})
	}

	/// The body of the function that writes this type, or why none can.
	pub(super) fn writing(&self, code: &mut Code, ty: Type) -> Result<(), String> {
		if let Some(write) = self.simple_write(ty, "value") {
			code.line(&write);
			return Ok(());
		}
		match ty {
			Type::Union(id) => {
				let members = self.types.alternatives(id);
				code.line("when value is {");
				for (position, &member) in members.iter().enumerate() {
					let (pattern, write) = self.write_member(code, member);
					let pattern = match position + 1 == members.len() && !pattern.contains(" as ") {
						true => "else".to_owned(),
						false => pattern,
					};
					code.line(&format!("{pattern} => {{\n{write}\n}}"));
				}
				code.line("}");
			}
			Type::Tagged(_) => {
				let (pattern, write) = self.write_member(code, ty);
				code.line(&format!(
					"when value is {{\n{pattern} => {{\n{write}\n}}\n}}"
				));
			}
			Type::Fields(_) => {
				code.line("writer.open(\"[\")");
				code.line(
					"for name in value.toStringArray() {\nwriter.item()\nwriter.string(name)\n}",
				);
				code.line("writer.close(\"]\")");
			}
			Type::Object(id) if self.types.is_tuple(id) => {
				code.line("writer.open(\"[\")");
				let types: Vec<_> = self.types.fields(id).iter().map(|f| f.value_type).collect();
				for (position, ty) in types.into_iter().enumerate() {
					let write = self.write(code, ty, &format!("value[{position}]"));
					code.line(&format!("writer.item()\n{write}"));
				}
				code.line("writer.close(\"]\")");
			}
			Type::Object(id) => {
				code.line("writer.open(\"{{\")");
				for field in self.types.fields(id).to_vec() {
					let name = &field.name;
					// Private fields have no name outside their type, and a missing field is `none`.
					if name.starts_with('#') || field.value_type == Type::None {
						continue;
					}
					let line = match field.value_type.may_be_none() {
						true => {
							let part = code.called(field.value_type);
							format!(
								"if value.{name} is not none {{\nwriter.named(\"\\\"{name}\\\":\")\n@derivedWrite<{part}>(writer, value.{name})\n}}"
							)
						}
						false => {
							let write =
								self.write(code, field.value_type, &format!("value.{name}"));
							format!("writer.named(\"\\\"{name}\\\":\")\n{write}")
						}
					};
					code.line(&line);
				}
				code.line("writer.close(\"}}\")");
			}
			Type::Array(id) => {
				let item = self.types.array_item(ty).unwrap_or(Type::Never);
				let write = match id.storage {
					ArrayStorage::Bytes => "writer.text += item.toString()".to_owned(),
					_ => self.write(code, item, "item"),
				};
				self.write_items(code, &write);
			}
			Type::Table(id) if let Some((key, item)) = self.types.map_pair(id) => {
				self.check_key(key)?;
				let write = self.write(code, item, "item");
				code.line("writer.open(\"{{\")");
				code.line(&format!(
					"for (key, item) in value {{\nwriter.field(\"{{key}}\")\n{write}\n}}"
				));
				code.line("writer.close(\"}}\")");
			}
			Type::Table(id) => {
				let write = self.write(code, self.types.table_key(id), "item");
				self.write_items(code, &write);
			}
			_ => return Err(format!("JSON has no form for {}", self.describe(ty))),
		}
		Ok(())
	}

	fn write_items(&self, code: &mut Code, write: &str) {
		code.line("writer.open(\"[\")");
		code.line(&format!("for item in value {{\nwriter.item()\n{write}\n}}"));
		code.line("writer.close(\"]\")");
	}

	/// The pattern of a member of a union, and the statement of its branch.
	fn write_member(&self, code: &mut Code, member: Type) -> (String, String) {
		let Type::Tagged(id) = member else {
			let write = self.write(code, member, "value");
			return (code.part(member), write);
		};
		let name = self.tagged_name(code, id);
		let tagged = self.types.tagged(id);
		if let Some(literal) = tagged.literal() {
			let write = match literal.value_type {
				Type::Literal(id) => format!("writer.string({})", quoted(self.types.literal(id))),
				_ => format!("writer.text += {name}.toString()"),
			};
			return (name, write);
		}
		let tag = quoted(&tagged.name);
		let Some(data) = tagged.data() else {
			return (
				name,
				format!("writer.tag = {tag}\nwriter.open(\"{{{{\")\nwriter.close(\"}}}}\")"),
			);
		};
		let write = self.write(code, data, "data");
		let write = match self.is_beside_tag(data) {
			true => format!("writer.tag = {tag}\n{write}"),
			false => format!(
				"writer.tag = {tag}\nwriter.open(\"{{{{\")\nwriter.field(\"value\")\n{write}\nwriter.close(\"}}}}\")"
			),
		};
		(format!("{name} as data"), write)
	}
}
