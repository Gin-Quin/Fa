//! `@parseJson(text)` (advanced brief §12.5): JSON to a value whose exact
//! type the analyzer computes. Objects keep their key order, integral
//! numbers written without a fraction or an exponent are integers, other
//! numbers floats, `null` is `none`. Malformed JSON is a thrown
//! `ParseError` (`META005` at the call).

use std::sync::Arc;

use ethnum::I256;

use crate::eval::Error;
use crate::text::Text;
use crate::value::{Object, Value};

mod write;
pub(crate) use write::stringify;

/// Parses a JSON text.
pub fn parse(text: &str) -> Result<Value, Error> {
	parse_inner(text, false)
}

// The native grammar is the diagnostic contract. Container frames live on
// the heap so the 1000-container limit is independent of the Rust stack.
fn parse_inner(text: &str, maps: bool) -> Result<Value, Error> {
	Parser {
		bytes: text.as_bytes(),
		text,
		position: 0,
		maps,
		surrogates: &[],
	}
	.parse()
}

struct Parser<'t> {
	bytes: &'t [u8],
	text: &'t str,
	position: usize,
	maps: bool,
	/// Byte positions replaced by a valid UTF-8 placeholder on malformed String input.
	surrogates: &'t [(usize, u16)],
}

#[derive(Default)]
struct Frame {
	object: bool,
	// 0: first item/key, 1: after comma, 3: separator.
	state: u8,
	key: Option<Text>,
	fields: Vec<(Text, Value)>,
	items: Vec<Value>,
}

impl Parser<'_> {
	fn error(&self, message: &str) -> Error {
		if self.maps {
			return json_error(&format!("JSON Parse error: {message}"));
		}
		let line = self.bytes[..self.position.min(self.bytes.len())]
			.iter()
			.filter(|&&b| b == b'\n')
			.count()
			+ 1;
		Error::Thrown(Value::error(
			"ParseError",
			vec![(
				"message",
				Value::String(format!("malformed JSON at line {line}: {message}").into()),
			)],
		))
	}

	/// A token is one complete code point, or the original lone UTF-16 unit.
	fn token_error(&self, prefix: &str, at: usize, quoted: bool) -> Error {
		let suffix = if quoted { "'" } else { "" };
		if let Ok(index) = self.surrogates.binary_search_by_key(&at, |&(at, _)| at) {
			let mut units: Vec<_> = format!("JSON Parse error: {prefix}")
				.encode_utf16()
				.collect();
			units.push(self.surrogates[index].1);
			units.extend(suffix.encode_utf16());
			return json_error_text(Text::from_units(&units));
		}
		let token = self.text[at..].chars().next().expect("an input character");
		self.error(&format!("{prefix}{token}{suffix}"))
	}

	fn string_units(&self, start: usize, end: usize, out: &mut Vec<u16>) {
		if self.surrogates.is_empty() {
			out.extend(self.text[start..end].encode_utf16());
			return;
		}
		for (offset, scalar) in self.text[start..end].char_indices() {
			match self
				.surrogates
				.binary_search_by_key(&(start + offset), |&(at, _)| at)
			{
				Ok(index) => out.push(self.surrogates[index].1),
				Err(_) => out.extend(scalar.encode_utf16(&mut [0; 2]).iter().copied()),
			}
		}
	}

	fn peek(&self) -> Option<u8> {
		self.bytes.get(self.position).copied()
	}

	fn skip_whitespace(&mut self) {
		while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
			self.position += 1;
		}
	}

	fn parse(&mut self) -> Result<Value, Error> {
		let mut stack: Vec<Frame> = Vec::new();
		loop {
			self.skip_whitespace();
			let mut completed = None;
			if let Some(frame) = stack.last_mut() {
				let close = if frame.object { b'}' } else { b']' };
				if matches!(frame.state, 0 | 3) && self.peek() == Some(close) {
					self.position += 1;
					let frame = stack.pop().expect("the current container");
					completed = Some(if frame.object {
						self.object_value(frame.fields)?
					} else {
						Value::Array(Arc::new(frame.items))
					});
				} else {
					if frame.state == 3 {
						if self.peek() != Some(b',') {
							return Err(self.error(if frame.object {
								"Expected '}'"
							} else {
								"Expected ']'"
							}));
						}
						self.position += 1;
						frame.state = 1;
						self.skip_whitespace();
					}
					if frame.object {
						if self.peek() != Some(b'"') {
							return Err(self.error(if frame.state == 0 {
								"Expected '}'"
							} else {
								"Property name must be a string literal"
							}));
						}
						frame.key = Some(self.string()?);
						self.skip_whitespace();
						if self.peek() != Some(b':') {
							return Err(self
								.error("Expected ':' before value in object property definition"));
						}
						self.position += 1;
						self.skip_whitespace();
					} else if frame.state == 1 && self.peek() == Some(b']') {
						return Err(self.error("Unexpected comma at the end of array expression"));
					}
					frame.state = 3;
				}
			}
			let value = match completed {
				Some(value) => value,
				None => match self.peek() {
					Some(byte @ (b'{' | b'[')) => {
						if stack.len() >= 1000 {
							return Err(self.error("Exceeded the maximum depth"));
						}
						self.position += 1;
						stack.push(Frame {
							object: byte == b'{',
							..Frame::default()
						});
						continue;
					}
					Some(b'"') => Value::String(self.string()?),
					Some(b'-' | b'0'..=b'9') => self.number()?,
					Some(byte @ (b'}' | b']' | b',' | b':' | b'.')) => {
						return Err(self.error(&format!("Unexpected token '{}'", byte as char)));
					}
					Some(byte) if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$') => {
						let start = self.position;
						while self
							.peek()
							.is_some_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$'))
						{
							self.position += 1;
						}
						match &self.text[start..self.position] {
							"true" => Value::Boolean(true),
							"false" => Value::Boolean(false),
							"null" => Value::None,
							word => {
								return Err(
									self.error(&format!("Unexpected identifier \"{word}\""))
								);
							}
						}
					}
					Some(_) => {
						return Err(self.token_error("Unrecognized token '", self.position, true));
					}
					None => return Err(self.error("Unexpected EOF")),
				},
			};
			match stack.last_mut() {
				Some(frame) if frame.object => {
					let key = frame.key.take().expect("the object key");
					if let Some((_, slot)) = frame.fields.iter_mut().find(|(name, _)| *name == key)
					{
						*slot = value;
					} else {
						frame.fields.push((key, value));
					}
				}
				Some(frame) => frame.items.push(value),
				None => {
					self.skip_whitespace();
					if self.peek().is_some() {
						return Err(self.error("Unable to parse JSON string"));
					}
					return Ok(value);
				}
			}
		}
	}

	fn object_value(&self, fields: Vec<(Text, Value)>) -> Result<Value, Error> {
		if self.maps {
			return Ok(Value::Map(Arc::new(
				fields
					.into_iter()
					.map(|(key, v)| (Value::String(key), v))
					.collect(),
			)));
		}
		let fields = fields
			.into_iter()
			.map(|(key, v)| {
				let key = key.as_str().ok_or_else(|| {
					self.error("a compile-time object field name must be well-formed text")
				})?;
				Ok((Arc::from(key), v))
			})
			.collect::<Result<Vec<_>, Error>>()?;
		Ok(Value::Object(Arc::new(Object { fields })))
	}

	fn string(&mut self) -> Result<Text, Error> {
		let start = self.position + 1;
		let mut end = start;
		// Native precedence: first find a closing quote, then validate escapes.
		while self.bytes.get(end) != Some(&b'"') {
			match self.bytes.get(end) {
				None | Some(0..=31) => return Err(self.error("Unterminated string")),
				Some(b'\\') => end += 2,
				_ => end += 1,
			}
		}
		self.position = start;
		let mut out = Vec::new();
		while self.position < end {
			let start = self.position;
			while self.position < end && self.peek() != Some(b'\\') {
				self.position += 1;
			}
			self.string_units(start, self.position, &mut out);
			if self.position == end {
				break;
			}
			self.position += 1;
			let escape = self.peek().expect("a terminated escape");
			self.position += 1;
			out.push(match escape {
				b'"' => 34,
				b'\\' => 92,
				b'/' => 47,
				b'b' => 8,
				b'f' => 12,
				b'n' => 10,
				b'r' => 13,
				b't' => 9,
				b'u' => {
					let digits = self.text.get(self.position..self.position + 4).filter(|s| {
						self.position + 4 <= end && s.bytes().all(|b| b.is_ascii_hexdigit())
					});
					let unit = digits
						.and_then(|s| u16::from_str_radix(s, 16).ok())
						.ok_or_else(|| self.error("\\u must be followed by 4 hex digits"))?;
					self.position += 4;
					unit
				}
				_ => {
					return Err(self.token_error(
						"Invalid escape character ",
						self.position - 1,
						false,
					));
				}
			});
		}
		self.position = end + 1;
		Ok(Text::from_units(&out))
	}

	fn number(&mut self) -> Result<Value, Error> {
		let start = self.position;
		if self.peek() == Some(b'-') {
			self.position += 1;
		}
		if !self.peek().is_some_and(|b| b.is_ascii_digit()) {
			return Err(self.error("Invalid number"));
		}
		if self.peek() == Some(b'0') {
			self.position += 1;
		} else {
			while self.peek().is_some_and(|b| b.is_ascii_digit()) {
				self.position += 1;
			}
		}
		let mut integral = true;
		if self.peek() == Some(b'.') {
			self.position += 1;
			integral = false;
			if !self.peek().is_some_and(|b| b.is_ascii_digit()) {
				return Err(self.error("Invalid digits after decimal point"));
			}
			while self.peek().is_some_and(|b| b.is_ascii_digit()) {
				self.position += 1;
			}
		}
		if matches!(self.peek(), Some(b'e' | b'E')) {
			self.position += 1;
			integral = false;
			if matches!(self.peek(), Some(b'+' | b'-')) {
				self.position += 1;
			}
			if !self.peek().is_some_and(|b| b.is_ascii_digit()) {
				return Err(self.error("Unable to parse JSON string"));
			}
			while self.peek().is_some_and(|b| b.is_ascii_digit()) {
				self.position += 1;
			}
		}
		let literal = &self.text[start..self.position];
		if integral && let Ok(value) = I256::from_str_radix(literal, 10) {
			return Ok(Value::Integer(value));
		}
		literal
			.parse::<f64>()
			.map(Value::Float)
			.map_err(|_| self.error("Invalid number"))
	}
}

/// Supplies lexical captures for lazy field defaults. The schema itself
/// remains ordinary constant metadata, shared until this binding step.
pub(crate) fn bind_defaults(value: &mut Value, closures: &[Value]) {
	match value {
		Value::Function(function) => {
			if let Some(closure) = closures.iter().find(
				|value| matches!(value,Value::Function(other) if other.function == function.function),
			) {
				*value = closure.clone();
			}
		}
		Value::Array(items) | Value::Tuple(items) => {
			for item in Arc::make_mut(items) {
				bind_defaults(item, closures);
			}
		}
		Value::Object(object) => {
			for (_, field) in &mut Arc::make_mut(object).fields {
				bind_defaults(field, closures);
			}
		}
		Value::Member(member) => {
			if let Some(data) = &mut Arc::make_mut(member).data {
				bind_defaults(data, closures);
			}
		}
		_ => {}
	}
}

/// JSON inputs use the same parser on a borrowed UTF-8 view of bytes. A
/// malformed Fa string tags its lone units with byte-position placeholders;
/// token reads and diagnostics restore those units without U+FFFD.
fn read(input: &Value) -> Result<Value, Error> {
	let parsed = match input {
		Value::Bytes(bytes) => {
			let text = std::str::from_utf8(bytes)
				.map_err(|_| json_error("invalid UTF-8 in JSON input"))?;
			parse_inner(text, true)
		}
		Value::String(text) => match text.as_str() {
			Some(text) => parse_inner(text, true),
			None => parse_malformed(text),
		},
		_ => return Err(json_error("expected a String or Bytes")),
	}?;
	Ok(parsed)
}

/// A JSON conversion suspends when an omitted field needs its Fa default.
/// The machine calls that function on its ordinary explicit call stack.
/// Completed defaults are memoized by their input object and property identity
/// while conversion resumes; map keys may contain arbitrary code units.
pub(crate) struct Reader {
	value: Value,
	schema: Value,
	js: bool,
	defaults: Vec<((usize, usize), Value)>,
	pending: Option<(usize, usize)>,
}

pub(crate) enum ReadProgress {
	Call(Value),
	Done(Value),
}

enum Failure {
	Error(Error),
	Default(Box<((usize, usize), Value)>),
}
impl From<Error> for Failure {
	fn from(error: Error) -> Self {
		Self::Error(error)
	}
}

impl Reader {
	pub fn new(input: &Value, schema: Value, js: bool) -> Result<Self, Error> {
		Ok(Self {
			value: read(input)?,
			schema,
			js,
			defaults: Vec::new(),
			pending: None,
		})
	}
	pub fn advance(
		&mut self,
		returned: Option<Value>,
		mut step: impl FnMut() -> Result<(), Error>,
	) -> Result<ReadProgress, Error> {
		if let Some(path) = self.pending.take() {
			self.defaults
				.push((path, returned.expect("the JSON default returned")));
		}
		match convert(
			&self.value,
			&self.schema,
			self.js,
			"the value",
			ShapeContext {
				names: &[],
				owner: "",
				depth: 0,
			},
			&self.defaults,
			&mut step,
		) {
			Ok(value) => Ok(ReadProgress::Done(value)),
			Err(Failure::Error(error)) => Err(error),
			Err(Failure::Default(request)) => {
				let (path, function) = *request;
				self.pending = Some(path);
				Ok(ReadProgress::Call(function))
			}
		}
	}
}

/// Keep UTF-8 byte scanning for ordinary input. Only a malformed String
/// needs placeholders, distinguished from real U+E000 by their byte positions.
fn parse_malformed(text: &Text) -> Result<Value, Error> {
	let mut output = String::new();
	let mut surrogates = Vec::new();
	for scalar in char::decode_utf16(text.units()) {
		match scalar {
			Ok(c) => output.push(c),
			Err(surrogate) => {
				surrogates.push((output.len(), surrogate.unpaired_surrogate()));
				output.push('\u{e000}');
			}
		}
	}
	Parser {
		bytes: output.as_bytes(),
		text: &output,
		position: 0,
		maps: true,
		surrogates: &surrogates,
	}
	.parse()
}

fn json_error(message: &str) -> Error {
	json_error_text(message.into())
}

fn json_error_text(message: Text) -> Error {
	Error::Thrown(Value::error(
		"JsonError",
		vec![("message", Value::String(message))],
	))
}

fn property<'a>(value: &'a Value, name: &str) -> Option<&'a Value> {
	match value {
		Value::Object(object) => object.get(name),
		Value::Map(entries) => crate::value::map_get(entries, &Value::string(name)),
		Value::Member(member) => member.data.as_ref().and_then(|data| property(data, name)),
		_ => None,
	}
}

fn kind(schema: &Value) -> &str {
	match schema {
		Value::Member(member) => member.name.strip_prefix("Schema.").unwrap_or(""),
		_ => "",
	}
}

fn list_property<'a>(value: &'a Value, name: &str) -> &'a [Value] {
	property(value, name)
		.and_then(Value::items)
		.unwrap_or_default()
}

#[derive(Clone, Copy)]
struct ShapeContext<'a> {
	names: &'a [(&'a str, &'a Value)],
	owner: &'a str,
	depth: u32,
}

fn convert(
	value: &Value,
	schema: &Value,
	js: bool,
	at: &str,
	context: ShapeContext<'_>,
	defaults: &[((usize, usize), Value)],
	step: &mut dyn FnMut() -> Result<(), Error>,
) -> Result<Value, Failure> {
	step()?;
	let ShapeContext {
		names,
		owner,
		depth,
	} = context;
	if depth > 512 {
		return Err(json_error("JSON is nested too deeply").into());
	}
	let mut convert = |v, s, at: &str| {
		self::convert(
			v,
			s,
			js,
			at,
			ShapeContext {
				depth: depth + 1,
				..context
			},
			defaults,
			step,
		)
	};
	let field = |name| property(schema, name).unwrap_or(&Value::None);
	let fail = |expected: &str| {
		let found = match value {
			Value::None => "null",
			Value::Boolean(_) => "boolean",
			Value::Integer(_) | Value::Float(_) => "number",
			Value::String(_) => "string",
			Value::Array(_) => "an array",
			_ => "object",
		};
		Failure::Error(json_error(&format!(
			"{at} should be {expected}, not {found}"
		)))
	};
	Ok(match kind(schema) {
		"Named" => {
			let name = field("name").as_str().unwrap_or("");
			let definition = field("definition");
			let mut nested = names.to_vec();
			nested.push((name, definition));
			return self::convert(
				value,
				definition,
				js,
				at,
				ShapeContext {
					names: &nested,
					owner: name,
					depth: depth + 1,
				},
				defaults,
				step,
			);
		}
		"Reference" => {
			let name = field("name").as_str().unwrap_or("");
			let definition = names
				.iter()
				.rev()
				.find(|(n, _)| *n == name)
				.map(|(_, s)| *s)
				.ok_or_else(|| json_error("unknown recursive JSON type"))?;
			return convert(value, definition, at);
		}
		"String" if matches!(value, Value::String(_)) => value.clone(),
		"Boolean" if matches!(value, Value::Boolean(_)) => value.clone(),
		"None" if matches!(value, Value::None) => Value::None,
		"Float" => {
			let mut number = value.as_f64().ok_or_else(|| fail("a number"))?;
			if field("bits").as_int() == Some(32.into()) {
				number = number as f32 as f64;
			}
			Value::Float(number)
		}
		"Integer" => {
			let number = match value {
				Value::Integer(number) => *number,
				Value::Float(number) if number.is_finite() && number.fract() == 0.0 => {
					format!("{number:.0}")
						.parse::<I256>()
						.map_err(|_| fail("an integer in range"))?
				}
				_ => return Err(fail("an integer")),
			};
			let bits = field("bits").as_int().unwrap_or(64.into()).as_u32();
			let signed = field("signed").as_bool().unwrap_or(true);
			if js
				&& field("jsNumber").as_bool().unwrap_or(true)
				&& number.abs() > I256::from(9_007_199_254_740_991i64)
			{
				return Err(
					json_error(&format!("{at} doesn't fit in an Integer on JavaScript")).into(),
				);
			}
			let lo = if signed {
				-(I256::ONE << (bits - 1))
			} else {
				I256::ZERO
			};
			let hi = (I256::ONE << (bits - u32::from(signed))) - I256::ONE;
			let lo = field("min").as_int().unwrap_or(lo);
			let hi = field("max").as_int().unwrap_or(hi);
			if number < lo {
				return Err(
					json_error(&format!("{at} should be at least {lo}, not {number}")).into(),
				);
			}
			if number > hi {
				return Err(
					json_error(&format!("{at} should be at most {hi}, not {number}")).into(),
				);
			}
			Value::Integer(number)
		}
		"StringLiteral" | "IntegerLiteral" | "FloatLiteral" | "BooleanLiteral" => {
			if value != field("value") {
				return Err(fail(&field("value").to_notation()));
			}
			value.clone()
		}
		"Union" => {
			for member in list_property(schema, "items") {
				match convert(value, member, at) {
					Ok(value) => return Ok(value),
					Err(suspended @ Failure::Default(..)) => return Err(suspended),
					Err(Failure::Error(Error::Thrown(ref error))) if matches!(error,Value::Member(m) if m.name.as_ref() == "JsonError") =>
						{}
					Err(error) => return Err(error),
				}
			}
			return Err(fail("one of the members of its union"));
		}
		"InlineArray" | "Collection" => {
			match (kind(schema), field("kind").as_str().unwrap_or("")) {
				("InlineArray", _) | ("Collection", "Array" | "GrowingArray") => {
					let Value::Array(items) = value else {
						return Err(fail("an array"));
					};
					if kind(schema) == "InlineArray" {
						let capacity = field("capacity")
							.as_int()
							.ok_or_else(|| fail("an array with a resolved inline capacity"))?;
						if I256::from(items.len() as u64) > capacity {
							return Err(fail("an array within its inline capacity"));
						}
					}
					Value::array(
						items
							.iter()
							.enumerate()
							.map(|(i, v)| convert(v, field("item"), &format!("{at}[{i}]")))
							.collect::<Result<_, _>>()?,
					)
				}
				("Collection", "Map" | "GrowingMap") => {
					let Value::Map(entries) = value else {
						return Err(fail("an object"));
					};
					Value::Map(Arc::new(
						entries
							.iter()
							.map(|(k, v)| {
								Ok((
									k.clone(),
									convert(v, field("item"), &format!("{at}.{}", k.to_text()))?,
								))
							})
							.collect::<Result<_, Failure>>()?,
					))
				}
				_ => return Err(fail("a JSON collection")),
			}
		}
		"Object" => {
			if !matches!(value, Value::Map(_)) {
				return Err(fail("an object"));
			}
			let mut object = Object::default();
			for field in list_property(schema, "properties") {
				let name = property(field, "name")
					.and_then(Value::as_str)
					.unwrap_or("");
				let ty = property(field, "definition").unwrap_or(&Value::None);
				let converted = match property(value, name) {
					Some(value) => convert(value, ty, &format!("{at}.{name}"))?,
					None => {
						if let Some(initial) = property(field, "initial") {
							if matches!(initial, Value::Function(_)) {
								let path = (
									value as *const Value as usize,
									field as *const Value as usize,
								);
								match defaults.iter().find(|(p, _)| *p == path) {
									Some((_, value)) => value.clone(),
									None => {
										return Err(Failure::Default(Box::new((
											path,
											initial.clone(),
										))));
									}
								}
							} else {
								initial.clone()
							}
						} else {
							match convert(&Value::None, ty, &format!("{at}.{name}")) {
								Ok(none) => none,
								Err(Failure::Error(Error::Thrown(_))) => {
									return Err(
										json_error(&format!("{at} has no field `{name}`")).into()
									);
								}
								Err(error) => return Err(error),
							}
						}
					}
				};
				object.set(Arc::from(name), converted);
			}
			Value::Object(Arc::new(object))
		}
		"NamedUnion" => {
			let members = list_property(schema, "members");
			for member in members {
				let definition = property(member, "definition").unwrap_or(&Value::None);
				if kind(definition).ends_with("Literal")
					&& let Ok(result) = convert(value, definition, at)
				{
					return Ok(result);
				}
			}
			let tag = property(value, "type")
				.and_then(Value::as_str)
				.ok_or_else(|| fail("one of the members of its union"))?;
			let member = members
				.iter()
				.find(|m| property(m, "name").and_then(Value::as_str) == Some(tag))
				.ok_or_else(|| fail("one of the members of its union"))?;
			let definition = property(member, "definition").unwrap_or(&Value::None);
			let definition = if kind(definition) == "Named" {
				property(definition, "definition").unwrap_or(definition)
			} else {
				definition
			};
			let data = if matches!(definition, Value::None) {
				None
			} else {
				let flat = kind(definition) == "Object"
					&& !list_property(definition, "properties")
						.iter()
						.any(|f| property(f, "name").and_then(Value::as_str) == Some("type"));
				let input = if flat {
					value
				} else {
					property(value, "value")
						.ok_or_else(|| json_error(&format!("{at} has no field `value`")))?
				};
				Some(convert(input, definition, at)?)
			};
			Value::Member(Arc::new(crate::value::Member {
				name: Arc::from(format!("{owner}.{tag}")),
				kind: if field("errors").as_bool() == Some(true) {
					crate::value::MemberKind::Error
				} else {
					crate::value::MemberKind::Union
				},
				data,
			}))
		}
		"Fields" => {
			let Value::Array(flags) = value else {
				return Err(fail("an array of flags"));
			};
			let mut bits = I256::ZERO;
			for flag in flags.iter() {
				let Some(found) = list_property(schema, "paths")
					.iter()
					.find(|entry| entry.items().and_then(|items| items.first()) == Some(flag))
				else {
					return Err(fail("a known flag"));
				};
				bits |= found
					.items()
					.and_then(|items| items.get(1))
					.and_then(Value::as_int)
					.unwrap_or(I256::ZERO);
			}
			Value::Integer(bits)
		}
		"Enum" => {
			let pinned = field("pinned").as_bool().unwrap_or(false);
			let member = list_property(schema, "members")
				.iter()
				.find(|m| {
					if pinned {
						property(m, "value") == Some(value)
					} else {
						property(m, "name") == Some(value)
					}
				})
				.ok_or_else(|| fail("one of the members of its enumeration"))?;
			let name = property(member, "name")
				.and_then(Value::as_str)
				.unwrap_or("");
			Value::Member(Arc::new(crate::value::Member {
				name: Arc::from(format!("{owner}.{name}")),
				kind: crate::value::MemberKind::Enumeration,
				data: None,
			}))
		}
		_ => {
			return Err(fail(match kind(schema) {
				"String" => "a string",
				"Boolean" => "a boolean",
				"None" => "null",
				_ => "a JSON value",
			}));
		}
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn json_becomes_values() {
		let value = parse(
			r#"{"port": 8080, "debug": false, "ratio": 0.5, "tags": ["a", "é"], "none": null}"#,
		)
		.unwrap();
		assert_eq!(
			value.to_text(),
			"{ port = 8080, debug = false, ratio = 0.5, tags = [\"a\", \"é\"], none = none }"
		);
		assert!(matches!(parse("[1, 2"), Err(Error::Thrown(_))));
		assert!(matches!(parse("{} x"), Err(Error::Thrown(_))));
		assert_eq!(parse("-12").unwrap(), Value::int(-12));
		assert_eq!(parse("1e2").unwrap(), Value::Float(100.0));
	}
}
