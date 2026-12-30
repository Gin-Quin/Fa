//! The code that reads a type from JSON, with the methods of `std.json.Reader`.

use super::{Code, listed, quoted};
use crate::check::Checker;
use crate::checked::{
	ArrayStorage, Field, IntegerBase, IntegerType, ObjectId, TableId, TaggedId, Type,
};

/// How many arms a `when` has at most: each one nests in the code of those before it.
const MAXIMUM_ARMS: usize = 100;

/// The literals of a type that accepts nothing else, as Fa writes them.
#[derive(Default)]
struct Literals {
	texts: Vec<String>,
	numbers: Vec<String>,
}

impl Checker<'_> {
	/// The expression that reads a value of this type.
	fn read(&self, code: &mut Code, ty: Type) -> String {
		match self.simple_read(ty) {
			Some(read) => read.to_owned(),
			None => format!("try @derivedRead<{}>(reader)", code.called(ty)),
		}
	}

	/// The same for a type whose code is a call of the reader.
	fn simple_read(&self, ty: Type) -> Option<&'static str> {
		Some(match ty {
			Type::String => "try reader.string()",
			Type::Boolean => "try reader.boolean()",
			Type::Float => "try reader.float()",
			Type::Float32 => "Float32(try reader.float())",
			Type::BigInt => "try reader.bigInteger()",
			Type::Integer(range) if range == IntegerBase::Integer.whole(self.target) => {
				"try reader.integer()"
			}
			_ => return None,
		})
	}

	/// The body of the function that reads this type, or why none can.
	pub(super) fn reading(&self, code: &mut Code, ty: Type) -> Result<(), String> {
		if let Some(read) = self.simple_read(ty) {
			code.line(read);
			return Ok(());
		}
		match ty {
			Type::Integer(range) => self.read_integer(code, range),
			Type::Enumeration(_)
			| Type::Literal(_)
			| Type::BooleanLiteral(_)
			| Type::FloatLiteral(_)
			| Type::None => self.read_union(code, &[ty])?,
			Type::Fields(id) => {
				// A group names all its flags.
				let mut names: Vec<String> = Vec::new();
				for flag in self.types.flags(id) {
					let groups = flag
						.match_indices('.')
						.map(|(end, _)| flag[..end].to_owned());
					for name in groups.chain([flag.clone()]) {
						if !names.contains(&name) {
							names.push(name);
						}
					}
				}
				code.line("mutable flags: Value = {}");
				code.line("try reader.open(91, \"an array\")");
				code.line("while try reader.goesOn(93) {");
				code.line("let start = reader.start()");
				code.line("when try reader.string() is {");
				for name in &names {
					code.line(&format!("{} => {{ flags += Value.{name} }}", quoted(name)));
				}
				let names: Vec<_> = names.iter().map(|name| quoted(name)).collect();
				code.line(&format!("else => {}", refusal(&names)));
				code.line("}\n}\nflags");
			}
			Type::Union(id) => {
				let members = self.types.alternatives(id).to_vec();
				self.read_union(code, &members)?;
			}
			Type::Tagged(_) => self.read_union(code, &[ty])?,
			Type::Object(id) if self.types.is_tuple(id) => {
				let types: Vec<_> = self.types.fields(id).iter().map(|f| f.value_type).collect();
				let count = types.len();
				code.line("try reader.open(91, \"an array\")");
				for (position, ty) in types.into_iter().enumerate() {
					code.line(&format!("try reader.item({count})"));
					let read = self.read(code, ty);
					code.line(&format!("let f{position} = {read}"));
				}
				code.line(&format!("try reader.close({count})"));
				let names: Vec<_> = (0..count).map(|position| format!("f{position}")).collect();
				let end = if count == 1 { "," } else { "" };
				code.line(&format!("({}{end})", names.join(", ")));
			}
			Type::Object(id) => self.read_object(code, id)?,
			Type::Array(id) => {
				if id.storage == ArrayStorage::Bytes {
					let items = Type::Array(id.dynamic());
					let read = self.read(code, items);
					code.line(&format!("Bytes.from({read})"));
					return Ok(());
				}
				code.line("try reader.open(91, \"an array\")");
				if id.capacity() == Some(0) {
					code.line("try reader.close(0)\n[]");
					return Ok(());
				}
				code.line("mutable items: Value = []");
				code.line("while try reader.goesOn(93) {");
				let item = self.types.array_item(ty).unwrap_or(Type::Never);
				let read = self.read(code, item);
				match id.capacity() {
					Some(capacity) => {
						code.line(&format!("let item = {read}"));
						code.line(&format!(
							"items.push(item) catch _ => try reader.fail(\"expected at most {capacity} items\")"
						));
					}
					None => {
						let method = if id.is_pool() { "add" } else { "push" };
						code.line(&format!("items.{method}({read})"));
					}
				}
				code.line("}\nitems");
			}
			Type::Table(id) => self.read_table(code, id)?,
			_ => return Err(format!("JSON has no form for {}", self.describe(ty))),
		}
		Ok(())
	}

	fn read_integer(&self, code: &mut Code, range: IntegerType) {
		let IntegerType {
			minimum, maximum, ..
		} = range;
		let whole = IntegerBase::Integer.whole(self.target);
		code.line("let start = reader.start()");
		let is_wide = minimum < whole.minimum || maximum > whole.maximum;
		let (method, below, above) = match is_wide {
			true => ("bigInteger", true, true),
			false => ("integer", minimum > whole.minimum, maximum < whole.maximum),
		};
		code.line(&format!("let number = try reader.{method}()"));
		let expected = match (below, above) {
			_ if minimum == maximum => minimum.to_string(),
			(true, false) => format!("an integer from {minimum}"),
			(false, _) => format!("an integer up to {maximum}"),
			(true, true) => format!("an integer from {minimum} to {maximum}"),
		};
		let refuse = format!("try reader.outside(start, \"{expected}\")");
		let below = below.then(|| format!("number < {minimum}"));
		let above = above.then(|| format!("number > {maximum}"));
		let tests: Vec<_> = below.into_iter().chain(above).collect();
		if !tests.is_empty() {
			code.line(&format!("if {} {{ {refuse} }}", tests.join(" or ")));
		}
		code.line(&match is_wide {
			true => format!("{}(number)", range.base.name()),
			false => "number".to_owned(),
		});
	}

	fn read_table(&self, code: &mut Code, id: TableId) -> Result<(), String> {
		code.line("mutable items: Value = []");
		if !id.is_map() {
			code.line("try reader.open(91, \"an array\")");
			code.line("while try reader.goesOn(93) {");
			let read = self.read(code, self.types.table_key(id));
			code.line(&format!("items.add({read})\n}}\nitems"));
			return Ok(());
		}
		let Some((key, value)) = self.types.map_pair(id) else {
			return Ok(());
		};
		self.check_key(key)?;
		code.line("try reader.open(123, \"an object\")");
		code.line("while try reader.goesOn(125) {");
		let (read_key, read_value) = (self.read(code, key), self.read(code, value));
		match self.starts(key).starts_with('n') {
			true => code.line(&format!(
				"try reader.numberKey()\nlet key = {read_key}\ntry reader.sign(34, \"`\\\"`\")"
			)),
			false => code.line(&format!("let key = {read_key}")),
		}
		code.line(&format!(
			"try reader.sign(58, \"`:`\")\nitems[key] = {read_value}\n}}\nitems"
		));
		Ok(())
	}

	fn read_object(&self, code: &mut Code, id: ObjectId) -> Result<(), String> {
		let mut fields = self.types.fields(id).to_vec();
		let is_private = |field: &Field| field.name.starts_with('#');
		let is_missing = |field: &Field| field.default.is_none() && !field.value_type.may_be_none();
		let is_unknown = |field: &&Field| is_private(field) && is_missing(field);
		if let Some(field) = fields.iter().find(is_unknown) {
			let name = &field.name;
			return Err(format!("its private field `{name}` has no default"));
		}
		fields.retain(|field| !is_private(field));
		if fields.iter().any(is_missing) {
			code.line("let start = reader.start()");
		}
		for (position, field) in fields.iter().enumerate() {
			let part = code.part(field.value_type);
			let mark = if field.value_type.may_be_none() {
				""
			} else {
				"?"
			};
			code.line(&format!("mutable f{position}: {part}{mark} = none"));
			if field.default.is_some() && field.value_type.may_be_none() {
				code.line(&format!("mutable isGiven{position} = false"));
			}
		}
		code.line("try reader.open(123, \"an object\")");
		code.line("while try reader.goesOn(125) {");
		code.line("let key = try reader.key()");
		let count = fields.len();
		for (position, field) in fields.iter().enumerate() {
			if position % MAXIMUM_ARMS == 0 {
				code.line("when key is {");
			}
			let read = self.read(code, field.value_type);
			let mut arm = format!("f{position} = {read}");
			if field.default.is_some() && field.value_type.may_be_none() {
				arm += &format!("\nisGiven{position} = true");
			}
			let is_last = position / MAXIMUM_ARMS == (count - 1) / MAXIMUM_ARMS;
			let end = if is_last { "" } else { "\ncontinue" };
			code.line(&format!("{} => {{\n{arm}{end}\n}}", quoted(&field.name)));
			if !is_last && (position + 1) % MAXIMUM_ARMS == 0 {
				code.line("else => {}\n}");
			}
		}
		code.line(match count {
			0 => "try reader.skip()\n}",
			_ => "else => { try reader.skip() }\n}\n}",
		});
		code.line("Value {");
		for (position, field) in fields.iter().enumerate() {
			let name = &field.name;
			let default = format!("@derivedDefault<Value>({name})");
			code.line(
				&match (field.default.is_some(), field.value_type.may_be_none()) {
					(true, true) => {
						format!(
							"{name} = if isGiven{position} {{ f{position} }} else {{ {default} }}"
						)
					}
					(true, false) => format!("{name} = f{position} ?? {default}"),
					(false, true) => format!("{name} = f{position}"),
					(false, false) => {
						format!(
							"{name} = f{position} ?? try reader.missing(start, {})",
							quoted(name)
						)
					}
				},
			);
		}
		code.line("}");
		Ok(())
	}

	/// How the values of this member of a union start: `s` for a string, `n` for a number, `t` and
	/// `f` for a boolean, `a` for an array, `o` for an object, `0` for `null`.
	fn start(&self, member: Type) -> &'static str {
		match member {
			Type::None => "0",
			Type::Boolean => "tf",
			Type::BooleanLiteral(true) => "t",
			Type::BooleanLiteral(false) => "f",
			Type::String | Type::Literal(_) | Type::Enumeration(_) => "s",
			Type::Array(_) | Type::Fields(_) => "a",
			Type::Table(id) if !id.is_map() => "a",
			Type::Object(id) if self.types.is_tuple(id) => "a",
			Type::Table(_) | Type::Object(_) => "o",
			Type::Tagged(id) => match self.types.tagged(id).literal() {
				Some(literal) => self.start(literal.value_type),
				None => "o",
			},
			_ => "n",
		}
	}

	fn starts(&self, ty: Type) -> String {
		let members = self.types.members(&ty).iter();
		members.map(|&member| self.start(member)).collect()
	}

	/// The first byte tells the members apart, then their literals, their tags or their fields.
	fn read_union(&self, code: &mut Code, members: &[Type]) -> Result<(), String> {
		let mut expected = Vec::new();
		code.line("when reader.next() is {");
		for (starts, bytes, name) in [
			("s", "34", "a string"),
			("n", "45 | 48..=57", "a number"),
			("tf", "102 | 116", "a boolean"),
			("a", "91", "an array"),
			("o", "123", "an object"),
			("0", "110", "null"),
		] {
			let members = members.iter().copied();
			let is_there = |&member: &Type| starts.contains(self.start(member));
			let members: Vec<_> = members.filter(is_there).collect();
			if members.is_empty() {
				continue;
			}
			expected.push(name.to_owned());
			code.line(&format!("{bytes} => {{"));
			let is_literal = |member| match member {
				Type::Tagged(id) => self.types.tagged(id).literal().is_some(),
				_ => false,
			};
			match members.as_slice() {
				[Type::None] => code.line("try reader.word(\"null\")\nnone"),
				_ if starts == "o" => self.read_forms(code, &members)?,
				&[member] if self.literals(member).is_none() && !is_literal(member) => {
					let read = self.read(code, member);
					code.line(&read);
				}
				_ => {
					let read = match starts {
						"n" => self.read_numbers(code, &members),
						"a" => None,
						_ => self.read_literals(code, starts, &members),
					};
					read.ok_or_else(|| {
						format!(
							"JSON writes several members of this union as {name}, and can't tell them apart"
						)
					})?;
				}
			}
			code.line("}");
		}
		let expected = listed(&expected);
		code.line(&format!("else => try reader.refuse(\"{expected}\")\n}}"));
		Ok(())
	}

	/// The strings or the booleans that these members name, or nothing when one string can be the
	/// value of several members.
	fn read_literals(&self, code: &mut Code, starts: &str, members: &[Type]) -> Option<()> {
		let mut arms: Vec<(String, String)> = Vec::new();
		for &member in members {
			for literal in self.literals(member)?.texts {
				let value = match member {
					Type::Tagged(id) => self.tagged_name(code, id),
					Type::Enumeration(_) => {
						format!("{}.{}", code.part(member), literal.trim_matches('"'))
					}
					_ => literal.clone(),
				};
				if arms.iter().any(|(known, _)| *known == literal) {
					return None;
				}
				arms.push((literal, value));
			}
		}
		let read = if starts == "s" { "string" } else { "boolean" };
		code.line("let start = reader.start()");
		code.line(&format!("let found = try reader.{read}()"));
		if starts == "s" {
			for arms in arms.chunks(MAXIMUM_ARMS) {
				code.line("when found is {");
				for (literal, value) in arms {
					code.line(&format!("{literal} => return {value}"));
				}
				code.line("else => {}\n}");
			}
		} else {
			for (literal, value) in &arms {
				code.line(&format!("if found == {literal} {{ return {value} }}"));
			}
		}
		let expected: Vec<_> = arms.into_iter().map(|(literal, _)| literal).collect();
		code.line(&refusal(&expected));
		Some(())
	}

	/// The integer ranges or the literals that these members accept, or nothing when one number can
	/// be the value of several members.
	fn read_numbers(&self, code: &mut Code, members: &[Type]) -> Option<()> {
		let mut has_float = false;
		let mut ranges: Vec<[f64; 2]> = Vec::new();
		let mut tests = Vec::new();
		let mut expected = Vec::new();
		for &member in members {
			let (number, value) = match member {
				Type::Tagged(id) => (
					self.types.tagged(id).literal()?.value_type,
					Some(self.tagged_name(code, id)),
				),
				_ => (member, None),
			};
			let (bounds, [minimum, maximum]) = match number {
				Type::Integer(range) if !range.base.is_wide() => {
					let bounds = [range.minimum, range.maximum];
					(bounds.map(f64::from), bounds.map(|bound| bound.to_string()))
				}
				Type::FloatLiteral(bits) => {
					has_float = true;
					let value = f64::from_bits(bits);
					([value; 2], [value, value].map(|bound| bound.to_string()))
				}
				_ => return None,
			};
			let is_apart = |[low, high]: &[f64; 2]| bounds[1] < *low || *high < bounds[0];
			if !ranges.iter().all(is_apart) {
				return None;
			}
			let (test, name, number) = match minimum == maximum {
				true => (format!("number == {minimum}"), minimum.clone(), minimum),
				false => (
					format!("number >= {minimum} and number <= {maximum}"),
					format!("an integer from {minimum} to {maximum}"),
					"number".to_owned(),
				),
			};
			let value = value.unwrap_or(number);
			tests.push(format!("if {test} {{ return {value} }}"));
			expected.push(name);
			ranges.push(bounds);
		}
		if has_float && ranges.iter().any(|[low, high]| low != high) {
			return None;
		}
		let read = if has_float { "float" } else { "integer" };
		code.line("let start = reader.start()");
		code.line(&format!("let number = try reader.{read}()"));
		code.line(&tests.join("\n"));
		code.line(&refusal(&expected));
		Some(())
	}

	/// An object, a map, or the members of named unions, which their tag tells apart.
	fn read_forms(&self, code: &mut Code, members: &[Type]) -> Result<(), String> {
		let (mut tagged, mut objects) = (Vec::new(), Vec::new());
		for &member in members {
			match member {
				Type::Tagged(id) => tagged.push(id),
				Type::Object(id) => objects.push(id),
				_ => {}
			}
		}
		if let (&[member], true) = (members, tagged.is_empty()) {
			let read = self.read(code, member);
			code.line(&read);
			return Ok(());
		}
		if tagged.len() + objects.len() < members.len() {
			return Err("JSON writes a map as an object: it can't tell it apart from another member of this union".into());
		}
		// The field `type` of an object can hold the name of a member.
		let names: Vec<_> =
			(tagged.iter().map(|&id| quoted(&self.types.tagged(id).name))).collect();
		for &id in objects.iter().filter(|_| !names.is_empty()) {
			let Some((_, field)) = Field::find(self.types.fields(id), "type") else {
				continue;
			};
			let literals = self.literals(field.value_type);
			let is_apart = match literals {
				Some(literals) => !literals.texts.iter().any(|text| names.contains(text)),
				None => !self.starts(field.value_type).contains('s'),
			};
			if !is_apart {
				return Err(format!(
					"the field `type` of {} can hold the name of another member of this union",
					self.describe(Type::Object(id))
				));
			}
		}
		if !tagged.is_empty() {
			self.read_tagged(code, &tagged, objects.is_empty())?;
		}
		match objects.is_empty() {
			true => Ok(()),
			false => self.read_objects(code, objects),
		}
	}

	fn read_tagged(
		&self,
		code: &mut Code,
		members: &[TaggedId],
		is_last: bool,
	) -> Result<(), String> {
		code.line("when try reader.tag() is {");
		let mut names: Vec<String> = Vec::new();
		for &id in members {
			let name = quoted(&self.types.tagged(id).name);
			if names.contains(&name) {
				return Err("two members of this union have the same name, which is all that JSON keeps of them".into());
			}
			code.line(&format!("{name} => {{"));
			names.push(name);
			let data = self.types.tagged(id).data();
			let read = match data {
				None => "try reader.skip()".to_owned(),
				Some(data) if self.is_beside_tag(data) => {
					format!("let data = {}", self.read(code, data))
				}
				Some(data) => {
					let part = code.part(data);
					format!("let data = (try @derivedRead<Wrapped<{part}>>(reader)).value")
				}
			};
			code.line(&read);
			let member = self.tagged_name(code, id);
			let value = match (data, self.types.object_payload(id)) {
				(None, _) => member,
				(_, Some(_)) => format!("{member} {{ ...data }}"),
				(_, None) => format!("{member}(data)"),
			};
			code.line(&format!(
				"{}{value}\n}}",
				if is_last { "" } else { "return " }
			));
		}
		code.line(&match is_last {
			true => format!(
				"else => try reader.refuseTag({})\n}}",
				quoted(&listed(&names))
			),
			false => "else => {}\n}".to_owned(),
		});
		Ok(())
	}

	/// The first object whose fields without a default are there, with the literals and the kinds
	/// that it expects.
	fn read_objects(&self, code: &mut Code, mut objects: Vec<ObjectId>) -> Result<(), String> {
		// A field that tells two members apart has to be there, even with a default.
		let tells = |field: &Field, other: ObjectId| {
			let other = self.types.fields(other).iter();
			let mut same = other.filter(|other| other.name == field.name);
			same.any(|other| self.are_apart(field.value_type, other.value_type))
		};
		let all = objects.clone();
		let needed = |id: &ObjectId| -> Vec<Field> {
			let fields = self.types.fields(*id).iter();
			let is_needed = |field: &&Field| {
				!field.value_type.may_be_none()
					&& (field.default.is_none()
						|| self.literals(field.value_type).is_some()
							&& all.iter().any(|&other| tells(field, other)))
			};
			fields.filter(is_needed).cloned().collect()
		};
		objects.sort_by_key(|id| std::cmp::Reverse(needed(id).len()));
		for (position, first) in objects.iter().enumerate() {
			for second in &objects[position + 1..] {
				let others = self.types.fields(*second);
				let is_apart = |field: &Field| {
					tells(field, *second) || others.iter().all(|other| other.name != field.name)
				};
				if !needed(first).iter().any(is_apart) {
					return Err(format!(
						"JSON can't tell {} apart from {}",
						self.describe(Type::Object(*first)),
						self.describe(Type::Object(*second))
					));
				}
			}
		}
		code.line("let fields = try reader.fields()");
		for id in objects {
			let tests = needed(&id).into_iter().map(|field| {
				let name = quoted(&field.name);
				let literals = self.literals(field.value_type).unwrap_or_default();
				let is_one = |method, literals: &[String]| {
					format!(
						"try reader.{method}(fields, {name}, [{}])",
						literals.join(", ")
					)
				};
				match (literals.texts.is_empty(), literals.numbers.is_empty()) {
					(false, true) if self.starts(field.value_type).contains('s') => {
						is_one("isText", &literals.texts)
					}
					(true, false) => is_one("isNumber", &literals.numbers),
					_ => {
						let starts = self.starts(field.value_type);
						format!("reader.starts(fields, {name}, \"{starts}\")")
					}
				}
			});
			let tests: Vec<_> = tests.collect();
			let read = self.read(code, Type::Object(id));
			code.line(&match tests.is_empty() {
				true => format!("return {read}"),
				false => format!("if {} {{ return {read} }}", tests.join(" and ")),
			});
		}
		code.line("try reader.fail(\"no member of the union has the fields of this object\")");
		Ok(())
	}

	/// The literals of a type that accepts nothing else.
	fn literals(&self, ty: Type) -> Option<Literals> {
		let mut literals = Literals::default();
		for &member in self.types.members(&ty) {
			let member = match member {
				Type::Tagged(id) => self.types.tagged(id).literal()?.value_type,
				_ => member,
			};
			match member {
				Type::Literal(id) => literals.texts.push(quoted(self.types.literal(id))),
				Type::BooleanLiteral(literal) => literals.texts.push(literal.to_string()),
				Type::Enumeration(id) => {
					let names = self.enumeration_names(id);
					literals.texts.extend(names.iter().map(|name| quoted(name)));
				}
				Type::Integer(range) if range.minimum == range.maximum && !range.base.is_wide() => {
					literals.numbers.push(range.minimum.to_string());
				}
				Type::FloatLiteral(bits) => {
					literals.numbers.push(f64::from_bits(bits).to_string());
				}
				_ => return None,
			}
		}
		Some(literals)
	}

	/// Whether no text fits both types, at first sight.
	fn are_apart(&self, first: Type, second: Type) -> bool {
		if let (Some(first), Some(second)) = (self.literals(first), self.literals(second)) {
			let is_apart = |first: &[String], second: &[String]| {
				!first.iter().any(|text| second.contains(text))
			};
			return is_apart(&first.texts, &second.texts)
				&& is_apart(&first.numbers, &second.numbers);
		}
		let others = self.starts(second);
		!self
			.starts(first)
			.chars()
			.any(|start| others.contains(start))
	}

	/// Whether the data of a member can stand beside the field `type` which names the member.
	pub(super) fn is_beside_tag(&self, data: Type) -> bool {
		match data {
			Type::Object(id) if !self.types.is_tuple(id) => self
				.types
				.fields(id)
				.iter()
				.all(|field| field.name != "type"),
			_ => false,
		}
	}

	/// The member in the text, by the name of its union.
	pub(super) fn tagged_name(&self, code: &mut Code, id: TaggedId) -> String {
		let member = self.types.tagged(id);
		format!("{}.{}", code.part(member.union), member.name)
	}
}

fn refusal(expected: &[String]) -> String {
	format!("try reader.outside(start, {})", quoted(&listed(expected)))
}
