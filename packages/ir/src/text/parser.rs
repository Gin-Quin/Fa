use std::collections::HashMap;
use std::sync::Arc;

use super::ParseError;
use super::tokens::{Token, tokenize};
use crate::names::{is_name, is_private_field, is_reserved, is_tag};
use crate::*;

type Parsed<Output> = Result<Output, ParseError>;

/// Resolve names across the whole program, leaving scope and type checks to [validate].
pub fn parse(text: &str) -> Result<Program, ParseError> {
	let tokens = tokenize(text);
	let mut functions = HashMap::new();
	let mut count = 0;
	for [keyword, name] in tokens.array_windows() {
		if keyword.text == "function" && is_name(name.text) {
			functions.entry(name.text).or_insert(FunctionId(count));
			count = count.saturating_add(1);
		}
	}
	Parser {
		tokens: &tokens,
		functions,
		locals: HashMap::new(),
		declarations: Vec::new(),
		layouts: Layouts::default(),
	}
	.program()
}

struct Parser<'text> {
	tokens: &'text [Token<'text>],
	functions: HashMap<&'text str, FunctionId>,
	locals: HashMap<&'text str, (LocalId, Type)>,
	declarations: Vec<Local>,
	layouts: Layouts,
}

impl<'text> Parser<'text> {
	fn current(&self) -> Token<'text> {
		// The final token marks the end of input and is never consumed.
		self.tokens[0]
	}

	fn second(&self) -> &str {
		self.tokens.get(1).map_or("", |token| token.text)
	}

	fn take(&mut self) -> Token<'text> {
		let token = self.current();
		if !token.text.is_empty() {
			self.tokens = &self.tokens[1..];
		}
		token
	}

	fn consume(&mut self, text: &str) -> bool {
		if self.current().text == text {
			self.take();
			true
		} else {
			false
		}
	}

	fn require(&mut self, text: &str) -> Parsed<()> {
		if self.consume(text) {
			Ok(())
		} else {
			Err(self.current().expected(&format!("{text:?}")))
		}
	}

	fn name(&mut self) -> Parsed<Token<'text>> {
		let token = self.take();
		if token.is_name() {
			Ok(token)
		} else {
			Err(not_a_name(token, "a name"))
		}
	}

	fn function_name(&mut self) -> Parsed<Token<'text>> {
		let token = self.take();
		if is_name(token.text) {
			Ok(token)
		} else {
			Err(not_a_name(token, "a function name"))
		}
	}

	fn program(&mut self) -> Parsed<Program> {
		let mut functions = Vec::new();
		let mut file = None;
		let mut entry = None;
		let mut tests = Vec::new();
		let mut layouts = Vec::new();
		let mut modules = Vec::new();
		loop {
			let keyword = self.take();
			match keyword.text {
				"" => break,
				"file" => file = Some(self.take().string()?),
				"layout" if entry.is_none() && functions.is_empty() => {
					if self.number()? as usize != layouts.len() {
						return Err(keyword.expected("a consecutive layout index"));
					}
					self.require("=")?;
					layouts.push((layouts.len() as u64, self.value_type()?));
				}
				"module" if entry.is_none() && functions.is_empty() => {
					if self.number()? as usize != modules.len() {
						return Err(keyword.expected("a consecutive module index"));
					}
					self.require(":")?;
					modules.push(self.value_type()?);
				}
				"entry" => {
					if entry.is_some() {
						return Err(keyword.error("expected only one entry line, found another"));
					}
					let name = self.function_name()?;
					entry = Some(self.function_reference(name, "entry")?);
					self.layouts = Layouts::new(std::mem::take(&mut layouts));
					(modules.iter_mut()).for_each(|module: &mut Type| module.attach(&self.layouts));
				}
				"test" => {
					let mode = if self.consume("skip") {
						TestMode::Skip
					} else if self.consume("only") {
						TestMode::Only
					} else {
						TestMode::Run
					};
					let name = self.take().string()?;
					let function = self.function_name()?;
					tests.push(Test {
						name,
						mode,
						function: self.function_reference(function, "test function")?,
						location: self.location()?,
					});
				}
				"function" | "async" => {
					let is_async = keyword.text == "async";
					if is_async {
						self.require("function")?;
					}
					let Some(file) = &file else {
						return Err(keyword.expected("a file line before the first function"));
					};
					functions.push(Arc::new(self.function(file, is_async)?));
				}
				_ => return Err(keyword.expected("file, entry, test or function")),
			}
		}
		let entry = entry.ok_or_else(|| self.current().expected("an entry line"))?;
		Ok(Program {
			layouts: self.layouts.clone(),
			modules,
			functions,
			entry,
			tests,
			libraries: Libraries::default(),
			identities: Identities::default(),
		})
	}

	fn function_reference(&self, name: Token<'_>, role: &str) -> Parsed<FunctionId> {
		self.functions
			.get(name.text)
			.copied()
			.ok_or_else(|| name.error(format!("unknown {role} {:?}", name.text)))
	}

	fn function(&mut self, file: &str, is_async: bool) -> Parsed<Function> {
		let name = self.function_name()?.text.to_owned();
		self.require("(")?;
		self.collect_locals();
		if !self.consume(")") {
			loop {
				let ownership = self.parameter_ownership();
				let is_shared = ownership == Ownership::Mutable
					&& self.second() != ":"
					&& self.consume("shared");
				let is_live = self.second() != ":" && self.consume("live");
				let is_followed = is_live || self.second() != ":" && self.consume("followed");
				let local = self.declaration(ownership)?;
				let parameter = &mut self.declarations[local.index()];
				(parameter.is_shared, parameter.is_followed) = (is_shared, is_followed);
				parameter.is_live = is_live;
				if !self.consume(",") {
					break;
				}
			}
			self.require(")")?;
		}
		let parameter_count = self.declarations.len();
		self.require(":")?;
		let result = self.value_type()?;
		let errors = self.errors()?;
		let outside = match self.consume("foreign") {
			true => Some(Outside::Foreign(self.foreign()?)),
			false => None,
		};
		let body = match &outside {
			Some(_) => Block::default(),
			None => self.block(0)?,
		};
		let locals = std::mem::take(&mut self.declarations);
		Ok(Function {
			name,
			file: file.into(),
			parameter_count,
			result,
			errors,
			is_async,
			locals,
			body,
			outside,
		})
	}

	fn foreign(&mut self) -> Parsed<Foreign> {
		let word = self.take();
		let code = match word.text {
			"symbol" => ForeignCode::Symbol(self.take().text.to_owned()),
			"read" => ForeignCode::Read,
			"write" => ForeignCode::Write,
			"offset" => {
				self.require("<")?;
				let item = self.value_type()?;
				self.require(">")?;
				ForeignCode::Offset(item)
			}
			"copy" => ForeignCode::Copy,
			"text" => ForeignCode::Text,
			_ => return Err(word.expected("the code of a foreign function")),
		};
		self.require("(")?;
		let mut arguments = Vec::new();
		while !self.consume(")") {
			if !arguments.is_empty() {
				self.require(",")?;
			}
			let word = self.take();
			arguments.push(match word.text {
				"value" => Passing::Value,
				"address" => Passing::Address,
				"items" => Passing::Items,
				"text" => Passing::Text,
				"code" => {
					let name = self.function_name()?;
					Passing::Code(self.function_reference(name, "function")?)
				}
				_ => return Err(word.expected("how an argument reaches C")),
			});
		}
		Ok(Foreign { code, arguments })
	}

	// Read past entire types so that a field name never declares a local. Keep the type
	// for paths that precede their declaration (reported later by UsedInScope).
	fn collect_locals(&mut self) {
		self.locals.clear();
		let start = self.tokens;
		let mut count = 0;
		let mut parameters = true;
		let mut after_local = false;
		while !matches!(self.current().text, "" | "function")
			&& !(self.current().text == "async" && self.second() == "function")
		{
			if after_local {
				self.state();
			}
			let name = self.take();
			if name.text == ")" {
				parameters = false;
			}
			if (parameters || after_local) && name.is_name() && self.consume(":") {
				let Ok(value_type) = self.value_type() else {
					break;
				};
				self.locals
					.entry(name.text)
					.or_insert((LocalId(count), value_type));
				count += 1;
			}
			after_local = matches!(
				name.text,
				"local" | "static" | "catch" | "borrow" | "mut" | "resolve" | "view"
			);
		}
		self.tokens = start;
	}

	fn parameter_ownership(&mut self) -> Ownership {
		if self.second() != ":" && self.consume("own") {
			Ownership::Owned
		} else if self.second() != ":" && self.consume("view") {
			Ownership::View
		} else if self.second() != ":" && self.consume("mut") {
			Ownership::Mutable
		} else {
			Ownership::Borrowed
		}
	}

	fn declaration(&mut self, ownership: Ownership) -> Parsed<LocalId> {
		let is_state = self.state();
		let name = self.name()?.text.to_owned();
		self.require(":")?;
		let value_type = self.value_type()?;
		let local = LocalId(self.declarations.len() as u32);
		self.declarations.push(Local {
			is_state,
			..Local::new(name, ownership, value_type)
		});
		Ok(local)
	}

	/// The local with the name that follows.
	fn known_local(&mut self, error: &str) -> Parsed<LocalId> {
		let name = self.name()?;
		let known = self.locals.get(name.text);
		known.map(|known| known.0).ok_or_else(|| name.error(error))
	}

	/// The word before the name of an observed place.
	fn state(&mut self) -> bool {
		self.second() != ":" && self.consume("state")
	}

	fn value_type(&mut self) -> Parsed<Type> {
		let mut types = vec![self.named_type()?];
		loop {
			if self.consume("?") {
				types.push(Type::None);
			} else if self.consume("|") {
				types.push(self.named_type()?);
			} else {
				return Ok(Type::union(types));
			}
		}
	}

	fn named_type(&mut self) -> Parsed<Type> {
		let token = self.take();
		match token.text {
			"{" => {
				let mut fields = Vec::new();
				while self.current().text != "}" {
					let is_state = self.state();
					let name = self.field_name()?;
					self.require(":")?;
					let value_type = self.value_type()?;
					fields.push(Field {
						is_state,
						..Field::new(name, value_type)
					});
					if !self.consume(",") {
						break;
					}
				}
				self.require("}")?;
				Ok(Type::Record(fields.into()))
			}
			"Rec" => {
				self.require("<")?;
				let key = self.number()? as u64;
				self.require(">")?;
				Ok(self.layouts.reference(key))
			}
			"Fields" => {
				self.require("{")?;
				let mut paths = Vec::new();
				if !self.consume("}") {
					loop {
						let path = self.take();
						if !path.text.split('.').all(crate::names::identifier) {
							return Err(path.expected("a flag path"));
						}
						paths.push(path.text.to_owned());
						if !self.consume(",") {
							break;
						}
					}
					self.require("}")?;
				}
				Ok(Type::Fields(paths))
			}
			"Enum" => {
				self.require("{")?;
				let pinned = self.second() == "=";
				let mut members = Vec::new();
				while self.current().text != "}" {
					let name = self.name()?.text.to_owned();
					let value = if pinned {
						self.require("=")?;
						self.integer()?
					} else {
						Integer::new(members.len() as i128)
					};
					members.push(Member { name, value });
					if !self.consume(",") {
						break;
					}
				}
				self.require("}")?;
				Ok(Type::Enumeration(members))
			}
			// A tuple is the record whose fields are named by their positions. One item parses,
			// for the validator to refuse it (`ValidRecord`).
			"(" => {
				let mut fields = Vec::new();
				loop {
					let value_type = self.value_type()?;
					fields.push(Field::new(fields.len().to_string(), value_type));
					if !self.consume(",") {
						break;
					}
				}
				self.require(")")?;
				Ok(Type::Record(fields.into()))
			}
			"Selection" | "OptionalSelection" => {
				self.require("<")?;
				let owner = self.value_type()?;
				self.require(",")?;
				let item = self.value_type()?;
				self.require(">")?;
				Ok(Type::Selection(Box::new(Selection {
					owner,
					item,
					optional: token.text == "OptionalSelection",
				})))
			}
			"Function" => {
				self.require("<")?;
				let is_async = self.consume("async");
				self.require("(")?;
				let mut parameters = Vec::new();
				if !self.consume(")") {
					loop {
						parameters.push(Parameter {
							ownership: self.parameter_ownership(),
							is_followed: self.consume("followed"),
							value_type: self.value_type()?,
						});
						if !self.consume(",") {
							break;
						}
					}
					self.require(")")?;
				}
				self.require(":")?;
				let result = self.value_type()?;
				let errors = self.errors()?;
				self.require(">")?;
				Ok(Type::Function(Box::new(FunctionType {
					parameters,
					result,
					errors,
					is_async,
				})))
			}
			"Task" => {
				self.require("<")?;
				let result = self.value_type()?;
				let errors = self.errors()?;
				self.require(">")?;
				Ok(Type::Task(Box::new(TaskType { result, errors })))
			}
			"Array" | "GrowingArray" | "InlineArray" | "Pool" | "Columnar" | "Set" | "Map"
			| "Cell" => {
				self.require("<")?;
				let item = self.value_type()?;
				let sequence = match token.text {
					"Set" => Type::Set(Box::new(item)),
					"Cell" => Type::cell(item, None),
					"Map" => {
						self.require(",")?;
						let value = self.value_type()?;
						Type::Map(Box::new(Type::Record(
							[Field::new("0", item), Field::new("1", value)].into(),
						)))
					}
					"GrowingArray" => Type::Array(Box::new(item), ArrayStorage::Growing),
					"Pool" => Type::Array(Box::new(item), ArrayStorage::Pool),
					"Columnar" => Type::Array(Box::new(item), ArrayStorage::Columnar),
					"InlineArray" => {
						self.require(",")?;
						Type::Array(Box::new(item), ArrayStorage::Inline(self.number()?))
					}
					_ => Type::dynamic_array(item),
				};
				self.require(">")?;
				Ok(sequence)
			}
			"Worker" => {
				self.require("<")?;
				let name = self.take().string()?;
				self.require(",")?;
				let contents = self.value_type()?;
				self.require(">")?;
				Ok(Type::cell(contents, Some(name)))
			}
			"Float32" => Ok(Type::Float32),
			"Float64" => Ok(Type::Float64),
			"BigInt" => Ok(Type::BigInt),
			"Observer" => Ok(Type::Observer),
			"Source" => Ok(Type::Source),
			"Pointer" => Ok(Type::Pointer),
			"Percentage" => Ok(Type::Percentage),
			"Boolean" => Ok(Type::Boolean),
			"String" => Ok(Type::String),
			"Bytes" => Ok(Type::Bytes),
			"None" => Ok(Type::None),
			"Void" => Ok(Type::Void),
			"Never" => Ok(Type::Never),
			"Integer" | "WideInteger" => {
				self.require("<")?;
				let minimum = self.integer()?;
				self.require(",")?;
				let maximum = self.integer()?;
				self.require(">")?;
				Ok(Type::Integer(match token.text == "WideInteger" {
					true => Range::wide(minimum, maximum),
					false => Range::new(minimum, maximum),
				}))
			}
			tag if is_tag(tag) => {
				if !self.consume("(") {
					return Ok(Type::Tagged(Tagged::new(tag.into(), None)));
				}
				let transparent = self.consume("=");
				let data = self.value_type()?;
				self.require(")")?;
				Ok(Type::Tagged(if transparent {
					Tagged::transparent(tag.into(), data)
				} else {
					Tagged::new(tag.into(), Some(data))
				}))
			}
			name => Range::NAMED
				.into_iter()
				.find(|(candidate, _)| *candidate == name)
				.map(|(_, range)| Type::Integer(range))
				.ok_or_else(|| token.error(format!("unknown type {name:?}"))),
		}
	}

	fn errors(&mut self) -> Parsed<Option<Type>> {
		self.consume("throws")
			.then(|| self.value_type())
			.transpose()
	}

	/// A private field begins with `#`.
	fn field_name(&mut self) -> Parsed<String> {
		let name = if is_private_field(self.current().text) {
			self.take()
		} else {
			self.name()?
		};
		Ok(name.text.to_owned())
	}

	fn integer(&mut self) -> Parsed<Integer> {
		let token = self.take();
		token.text.parse().map_err(|_| {
			token.error(format!(
				"expected a signed 256-bit integer, found {}",
				token.text
			))
		})
	}

	fn number(&mut self) -> Parsed<u32> {
		let token = self.take();
		token
			.text
			.parse()
			.map_err(|_| token.expected("an unsigned 32-bit number"))
	}

	fn label(&mut self) -> Parsed<Label> {
		self.require("@")?;
		Ok(Label(self.number()?))
	}

	fn block(&mut self, depth: usize) -> Parsed<Block> {
		let opening = self.current();
		self.require("{")?;
		if depth > MAXIMUM_NESTING {
			return Err(opening.error(format!("blocks are nested deeper than {MAXIMUM_NESTING}")));
		}
		let mut block = Block::default();
		while !self.consume("}") {
			block.statements.push(self.statement(depth)?);
		}
		Ok(block)
	}

	fn statement(&mut self, depth: usize) -> Parsed<Statement> {
		if self.second() == "=" {
			return self.assignment();
		}
		let keyword = self.take();
		match keyword.text {
			"if" => {
				let condition = self.operand()?;
				let then_block = self.block(depth + 1)?;
				let else_block = if self.consume("else") {
					self.block(depth + 1)?
				} else {
					Block::default()
				};
				Ok(Statement::If {
					condition,
					then_block,
					else_block,
				})
			}
			"loop" => Ok(Statement::Loop {
				label: self.label()?,
				parallel: match self.consume("parallel") {
					true => Some(self.parallel()?),
					false => None,
				},
				body: self.block(depth + 1)?,
			}),
			"do" => {
				let body = self.block(depth + 1)?;
				self.require("catch")?;
				Ok(Statement::Catch {
					body,
					error: self.declaration(Ownership::Owned)?,
					handler: self.block(depth + 1)?,
				})
			}
			_ => self.simple_statement(keyword),
		}
	}

	/// The locals of a loop whose rounds several threads can share.
	fn parallel(&mut self) -> Parsed<Parallel> {
		self.require("(")?;
		let counter = self.known_local("unknown counter")?;
		let is_inclusive = self.consume("through");
		if !is_inclusive {
			self.require("to")?;
		}
		let end = self.known_local("unknown end")?;
		let threads = match self.consume(",") {
			true => Some(self.known_local("unknown number of threads")?),
			false => None,
		};
		self.require(")")?;
		Ok(Parallel {
			counter,
			end,
			is_inclusive,
			threads,
		})
	}

	fn simple_statement(&mut self, keyword: Token<'_>) -> Parsed<Statement> {
		match keyword.text {
			"expose" => {
				let local = self.known_local("unknown module local")?;
				self.require("as")?;
				self.require("module")?;
				let module = ModuleId(self.number()?);
				Ok(Statement::Expose { local, module })
			}
			"resolve" | "reselect" => {
				let rebind = keyword.text == "reselect";
				let local = if rebind {
					self.known_local("unknown reference")?
				} else {
					self.declaration(Ownership::Borrowed)?
				};
				self.require("=")?;
				let owner = self.place()?;
				self.require("from")?;
				let selection = self.operand()?;
				Ok(Statement::Resolve {
					local,
					owner,
					selection,
					rebind,
				})
			}
			"borrow" => {
				let local = self.declaration(Ownership::Borrowed)?;
				self.require("=")?;
				let (place, guard) = self.borrow_source()?;
				Ok(Statement::Borrow {
					local,
					place,
					guard,
				})
			}
			"reborrow" => {
				let local = self.known_local("unknown reference")?;
				self.require("=")?;
				if self.consume("none") {
					return Ok(Statement::ClearReference(local));
				}
				let (place, guard) = self.borrow_source()?;
				Ok(Statement::Reborrow {
					local,
					place,
					guard,
				})
			}
			"defer_drop" | "defer_child" | "finalize" => {
				self.require("(")?;
				let place = self.place()?;
				self.require(",")?;
				let name = self.function_name()?;
				let destructor = self.function_reference(name, "destructor")?;
				self.require(")")?;
				if keyword.text == "defer_child" {
					Ok(Statement::DeferChild { place, destructor })
				} else if keyword.text == "finalize" {
					Ok(Statement::Finalize { place, destructor })
				} else if place.path.is_empty() {
					Ok(Statement::Defer {
						local: place.local,
						destructor,
					})
				} else {
					Err(keyword.error("a deferred drop needs a local"))
				}
			}
			"drop" | "drop_if_live" => {
				self.require("(")?;
				let local = self.known_local("unknown drop local")?;
				let destructor = if self.consume(",") {
					let name = self.function_name()?;
					Some(self.function_reference(name, "destructor")?)
				} else {
					None
				};
				self.require(")")?;
				Ok(Statement::Drop {
					local,
					destructor,
					conditional: keyword.text == "drop_if_live",
				})
			}
			"local" | "static" | "mut" | "view" => {
				let ownership = match keyword.text {
					"mut" => Ownership::Mutable,
					"view" => Ownership::View,
					_ => Ownership::Owned,
				};
				let local = self.declaration(ownership)?;
				self.declarations[local.index()].is_static = keyword.text == "static";
				let value = if self.consume("=") {
					Some(self.value()?)
				} else {
					None
				};
				Ok(Statement::Declare { local, value })
			}
			"defer_drain" => {
				self.require("(")?;
				self.require(")")?;
				Ok(Statement::DeferDrain)
			}
			"call" => Ok(Statement::Call(self.call(false)?)),
			"block" => Ok(Statement::Call(self.call(true)?)),
			"start" | "act" => Ok(Statement::Start(self.start(keyword.text == "act")?)),
			"read" => Ok(Statement::Read(self.source_path()?)),
			"change" => Ok(Statement::Change(self.source_path()?)),
			"break" => Ok(Statement::Break(self.label()?)),
			"continue" => Ok(Statement::Continue(self.label()?)),
			"return"
				if self.current().position.line != keyword.position.line
					|| self.current().text == "}" =>
			{
				Ok(Statement::Return(None))
			}
			"return" => Ok(Statement::Return(Some(self.operand()?))),
			"throw" => Ok(Statement::Throw(self.operand()?)),
			"assertion_failed" => Ok(Statement::AssertionFailed(Assertion {
				text: self.take().string()?,
				operands: self.arguments()?,
				location: self.location()?,
			})),
			"stop" => Ok(Statement::Stop {
				reason: self.take().string()?,
				location: self.location()?,
			}),
			"" => Err(keyword.expected("\"}\"")),
			_ => Err(keyword.expected("a statement")),
		}
	}

	fn assignment(&mut self) -> Parsed<Statement> {
		let place = self.place()?;
		self.require("=")?;
		Ok(Statement::Assign {
			place,
			value: self.value()?,
		})
	}

	fn borrow_source(&mut self) -> Parsed<(Place, Option<Operand>)> {
		if self.second() == "(" && self.consume("guarded") {
			self.require("(")?;
			let guard = self.operand()?;
			self.require(",")?;
			let place = self.place()?;
			self.require(")")?;
			Ok((place, Some(guard)))
		} else {
			Ok((self.place()?, None))
		}
	}

	fn place(&mut self) -> Parsed<Place> {
		let mut token = self.take();
		// A numeric suffix belongs to the local name, as in point.1.x.
		let end = token
			.text
			.match_indices(['.', '['])
			.map(|(index, _)| index)
			.find(|&index| {
				token.text[index..].starts_with('[')
					|| !token.text[index + 1..].starts_with(|first: char| first.is_ascii_digit())
			})
			.unwrap_or(token.text.len());
		let (name, mut path) = token.text.split_at(end);
		let (local, mut current) = self
			.locals
			.get(name)
			.map(|(local, value_type)| (*local, value_type))
			.ok_or_else(|| token.error(format!("unknown local {name:?}")))?;
		let mut place = Place::from(local);
		token.position.column = token.position.column.saturating_add(end as u32);
		// Dots inside brackets belong to a tag.
		while !path.is_empty() {
			let length = if path.starts_with('[') {
				path.find(']').map_or(path.len(), |index| index + 1)
			} else {
				path[1..]
					.find(['.', '['])
					.map_or(path.len(), |index| index + 1)
			};
			let (written, rest) = path.split_at(length);
			let selection = match written {
				"[as:array]" => Some(PathStep::AsArray),
				"[as:set]" => Some(PathStep::AsSet),
				"[as:map]" => Some(PathStep::AsMap),
				"[contents]" => Some(PathStep::Contents),
				_ => None,
			};
			if let Some(step) = selection {
				if let Some((_, selected)) = step.resolve(current) {
					current = selected;
				}
				place.path.push(step);
				token.position.column = token.position.column.saturating_add(written.len() as u32);
				path = rest;
				continue;
			}
			if let Some(tags) = written
				.strip_prefix('[')
				.and_then(|text| text.strip_suffix(']'))
				&& tags.contains('|')
				&& let Some(field) = rest.strip_prefix('.')
			{
				let length = field.find(['.', '[']).unwrap_or(field.len());
				let (name, rest) = field.split_at(length);
				let step = PathStep::Shared {
					tags: tags.split('|').map(str::to_owned).collect(),
					name: name.to_owned(),
				};
				if let Some((_, selected)) = step.resolve(current) {
					current = selected;
				}
				place.path.push(step);
				token.position.column = token
					.position
					.column
					.saturating_add((written.len() + length + 1) as u32);
				path = rest;
				continue;
			}
			let field = current.records().find_map(|record| {
				let fields = record.fields;
				(0..fields.len())
					.find(|&index| record.step(index) == written)
					.map(|index| (record.offset + index, &fields[index]))
			});
			let name = written.strip_prefix('.').unwrap_or(written);
			token.position.column = token
				.position
				.column
				.saturating_add((written.len() - name.len()) as u32);
			if let Some((index, field)) = field {
				place.push_field(index);
				current = &field.value_type;
			} else if let Some((start, end)) = written
				.strip_prefix("[view:")
				.and_then(|s| s.strip_suffix(']'))
				.and_then(|s| s.split_once(':'))
			{
				let view = PathStep::View(Box::new([
					self.index(token, start)?,
					self.index(token, end)?,
				]));
				if let Some((_, ty)) = view.resolve(current) {
					current = ty;
				}
				place.path.push(view);
			} else if let Some(index) = written
				.strip_prefix("[byte:")
				.and_then(|s| s.strip_suffix(']'))
			{
				place.path.push(PathStep::Byte(self.index(token, index)?));
				if let Some((_, item)) = current.bytes() {
					current = item;
				}
			} else if let Some(index) = written
				.strip_prefix('[')
				.and_then(|text| text.strip_suffix(']'))
				&& !matches!(current.alternative(Kind::Tuple), Some(Type::Record(_)))
				&& !index.is_empty()
				&& !is_tag(index)
			{
				place.path.push(PathStep::Index(self.index(token, index)?));
				if let Some((_, item)) = current.sequence().or_else(|| current.bytes()) {
					current = item;
				}
			} else {
				return Err(token.error(format!("unknown field {name:?} in {current}")));
			};
			token.position.column = token.position.column.saturating_add(name.len() as u32);
			path = rest;
		}
		Ok(place)
	}

	fn index(&self, token: Token, index: &str) -> Parsed<Operand> {
		if let Ok(number) = index.parse() {
			return Ok(Operand::Constant(Constant::Integer(number)));
		}
		let name = index.strip_prefix('@').unwrap_or(index);
		let (local, _) = self
			.locals
			.get(name)
			.ok_or_else(|| token.error(format!("unknown index {index:?}")))?;
		Ok(Operand::Place((*local).into()))
	}

	fn operand(&mut self) -> Parsed<Operand> {
		let token = self.current();
		if self.second() == "(" && self.consume("gather") {
			return self
				.list(|parser| {
					let spread = parser.second() == "(" && parser.consume("spread");
					if spread {
						parser.require("(")?;
					}
					let place = parser.place()?;
					if spread {
						parser.require(")")?;
					}
					Ok(VariadicItem { spread, place })
				})
				.map(Operand::Gather);
		}
		if self.ownership_operand() {
			self.take();
			self.require("(")?;
			let place = self.place()?;
			self.require(")")?;
			return Ok(match token.text {
				"move" => Operand::Move(place),
				"borrow" => Operand::Borrow(place),
				"forward" => Operand::Forward(place),
				_ => Operand::Copy(place),
			});
		}
		if self.consume("@") {
			return Ok(Operand::Place(self.place()?));
		}
		let numeric = token
			.text
			.starts_with(|first: char| first == '-' || first.is_ascii_digit());
		let constant = match token.text {
			"true" | "false" => Constant::Boolean(self.take().text == "true"),
			"none" => {
				self.take();
				Constant::None
			}
			text if text.starts_with('"') => Constant::String(self.take().string()?),
			text if super::is_named_float(text) || numeric && text.contains(['.', 'e']) => {
				self.take();
				let value = text.parse().map_err(|_| token.expected("a float"))?;
				Constant::Float64(Float64::new(value))
			}
			text if numeric && text.ends_with('n') => {
				self.take();
				let value = text[..text.len() - 1]
					.parse()
					.map_err(|_| token.expected("a big integer"))?;
				Constant::BigInt(value)
			}
			_ if numeric => Constant::Integer(self.integer()?),
			text if token.is_name() || is_reserved(text) || text.contains(['.', '[']) => {
				return Ok(Operand::Place(self.place()?));
			}
			_ => return Err(token.expected("an operand")),
		};
		Ok(Operand::Constant(constant))
	}

	fn arguments(&mut self) -> Parsed<Vec<Operand>> {
		self.list(Self::operand)
	}

	fn record_field(&mut self) -> Parsed<(Operand, FieldOrigin)> {
		let origin = match (self.current().text, self.second()) {
			("default", "(") => FieldOrigin::Default,
			("spread", "(") => FieldOrigin::Spread,
			_ => return Ok((self.operand()?, FieldOrigin::Written)),
		};
		self.take();
		self.require("(")?;
		let operand = self.operand()?;
		self.require(")")?;
		Ok((operand, origin))
	}

	fn list<T>(&mut self, read: fn(&mut Self) -> Parsed<T>) -> Parsed<Vec<T>> {
		self.require("(")?;
		let mut arguments = Vec::new();
		if !self.consume(")") {
			loop {
				arguments.push(read(self)?);
				if !self.consume(",") {
					break;
				}
			}
			self.require(")")?;
		}
		Ok(arguments)
	}

	fn start(&mut self, is_action: bool) -> Parsed<Start> {
		let name = self.function_name()?;
		let function = self.function_reference(name, "function")?;
		let arguments = self.arguments()?;
		let destructor = if self.second() != "(" && self.consume("finalize") {
			let name = self.function_name()?;
			Some(self.function_reference(name, "destructor")?)
		} else {
			None
		};
		self.reject_stop("a start")?;
		Ok(Start {
			function,
			arguments,
			is_action,
			destructor,
		})
	}

	fn call(&mut self, blocks: bool) -> Parsed<Call> {
		let callee = if self.consume("@") {
			let name = self.name()?;
			let (local, _) = self
				.locals
				.get(name.text)
				.ok_or_else(|| name.error(format!("unknown local {:?}", name.text)))?;
			Callee::Indirect(*local)
		} else {
			let name = self.take();
			match Builtin::named(name.text) {
				Some(builtin) => Callee::Builtin(builtin),
				None => Callee::Function(self.function_reference(name, "callee")?),
			}
		};
		let arguments = self.arguments()?;
		self.reject_stop("a call")?;
		Ok(Call {
			callee,
			arguments,
			blocks,
		})
	}

	fn reject_stop(&self, found: &str) -> Parsed<()> {
		if self.current().text == "or" && self.second() == "stop" {
			return Err(self.current().error(format!(
				"expected an operation before \"or stop\", found {found}"
			)));
		}
		Ok(())
	}

	fn ownership_operand(&self) -> bool {
		self.second() == "("
			&& matches!(self.current().text, "copy" | "move" | "borrow" | "forward")
	}

	fn value(&mut self) -> Parsed<Value> {
		if self.second() == "(" && !self.ownership_operand() {
			return self.operation();
		}
		if self
			.second()
			.starts_with(|digit: char| digit.is_ascii_digit())
			&& self.consume("module")
		{
			return Ok(Value::Module(ModuleId(self.number()?)));
		}
		let arguments = self.tokens.get(2).is_some_and(|token| token.text == "(");
		if arguments && self.consume("closure") {
			let name = self.function_name()?;
			let function = self.function_reference(name, "function")?;
			return Ok(Value::Closure(function, self.arguments()?));
		}
		if arguments && matches!(self.current().text, "start" | "act") {
			let is_action = self.take().text == "act";
			return Ok(Value::Start(self.start(is_action)?));
		}
		if arguments || self.second() == "@" {
			let blocks = self.current().text == "block";
			if blocks || self.current().text == "call" {
				self.take();
				return Ok(Value::Call(self.call(blocks)?));
			}
		}
		let operand = self.operand()?;
		self.reject_stop("an operand")?;
		Ok(Value::Use(operand))
	}

	fn operation(&mut self) -> Parsed<Value> {
		let token = self.take();
		let name = token.text;
		if name == "select" {
			self.require("(")?;
			let owner = self.place()?;
			self.require(",")?;
			let (place, guard) = self.borrow_source()?;
			self.require(")")?;
			Ok(Value::Select(Some(Box::new(Selected {
				owner,
				place,
				guard,
			}))))
		} else if name == "absent" {
			self.require("(")?;
			self.require(")")?;
			Ok(Value::Select(None))
		} else if name == "arguments" {
			self.require("(")?;
			self.require(")")?;
			self.reject_stop("the program arguments")?;
			Ok(Value::Arguments)
		} else if name == "observer" {
			self.require("(")?;
			self.require(")")?;
			Ok(Value::Observer)
		} else if name == "source" {
			if self.second() == ")" {
				self.require("(")?;
				self.require(")")?;
				Ok(Value::Source(None))
			} else {
				Ok(Value::Source(Some(self.source_path()?)))
			}
		} else if name == "source_among" {
			self.require("(")?;
			let mut places = vec![self.place()?];
			while self.consume(",") {
				places.push(self.place()?);
			}
			self.require(")")?;
			Ok(Value::SourceAmong(places))
		} else if name == "is" {
			self.require("(")?;
			let operand = self.operand()?;
			self.require(",")?;
			let member = self.value_type()?;
			self.require(")")?;
			self.reject_stop("a kind test")?;
			Ok(Value::Is(operand, member))
		} else if name == "tag" {
			self.require("(")?;
			let tag = self.take();
			if !is_tag(tag.text) {
				return Err(tag.expected("a tag"));
			}
			let operand = self.consume(",").then(|| self.operand()).transpose()?;
			self.require(")")?;
			self.reject_stop("a tagged value")?;
			Ok(Value::Tag(tag.text.into(), operand))
		} else if name == "slice" {
			let arguments = self.arguments()?;
			let operands =
				arguments
					.into_boxed_slice()
					.try_into()
					.map_err(|arguments: Box<[_]>| {
						token.error(format!(
							"expected 3 operands for {name}, found {}",
							arguments.len()
						))
					})?;
			self.reject_stop("a slice")?;
			Ok(Value::Slice(operands))
		} else if name == "array" {
			let items = self.arguments()?;
			self.reject_stop("an array")?;
			Ok(Value::Array(items))
		} else if name == "record" {
			let fields = self.list(Self::record_field)?;
			self.reject_stop("a record")?;
			Ok(Value::Record(fields.into_iter().collect()))
		} else if let Some(operation) = StringOperation::named(name) {
			let operands = self.arguments()?;
			self.reject_stop("a string operation")?;
			Ok(Value::Transform(operation, operands))
		} else if let Some(operator) = UnaryOperator::named(name) {
			let arguments = self.arguments()?;
			let [operand] = arguments.try_into().map_err(|arguments: Vec<_>| {
				token.error(format!(
					"expected 1 operand for {name}, found {}",
					arguments.len()
				))
			})?;
			Ok(Value::Unary {
				operator,
				operand,
				overflow: self.overflow()?,
			})
		} else if let Some(operator) = BinaryOperator::named(name) {
			let arguments = self.arguments()?;
			let [left, right] = arguments.try_into().map_err(|arguments: Vec<_>| {
				token.error(format!(
					"expected 2 operands for {name}, found {}",
					arguments.len()
				))
			})?;
			Ok(Value::Binary {
				operator,
				left,
				right,
				overflow: self.overflow()?,
			})
		} else {
			Err(token.error(format!("unknown operation {name:?}")))
		}
	}

	/// The place of a source and the steps from it, between parentheses.
	fn source_path(&mut self) -> Parsed<SourcePath> {
		self.require("(")?;
		let source = self.place()?;
		let mut steps = Vec::new();
		while self.consume(",") {
			let token = self.take();
			steps.push(match token.text {
				"length" => SourceStep::Length,
				"items" => SourceStep::Items,
				"present" => SourceStep::Present,
				"item" => {
					self.require("(")?;
					let item = self.operand()?;
					self.require(")")?;
					SourceStep::Item(item)
				}
				text if text.starts_with('"') => SourceStep::Field(token.string()?),
				_ => return Err(token.expected("a step of a source")),
			});
		}
		self.require(")")?;
		Ok(SourcePath { source, steps })
	}

	fn overflow(&mut self) -> Parsed<Overflow> {
		if !self.consume("or") {
			return Ok(Overflow::Impossible);
		}
		if self.consume("wrap") {
			return Ok(Overflow::Wrap);
		}
		if self.consume("saturate") {
			return Ok(Overflow::Saturate);
		}
		if self.consume("none") {
			return Ok(Overflow::None);
		}
		if self.consume("round") {
			return Ok(Overflow::Round);
		}
		self.require("stop")?;
		Ok(Overflow::Stop {
			type_name: self.take().string()?,
			location: self.location()?,
		})
	}

	fn location(&mut self) -> Parsed<Location> {
		self.require("at")?;
		let file = if self.current().text.starts_with('"') {
			Some(self.take().string()?.into_boxed_str())
		} else {
			None
		};
		let line = self.number()?;
		self.require(":")?;
		let column = self.number()?;
		Ok(Location { file, line, column })
	}
}

fn not_a_name(token: Token<'_>, description: &str) -> ParseError {
	if is_reserved(token.text) {
		token.error(format!(
			"expected {description}, found the reserved word {:?}",
			token.text
		))
	} else {
		token.expected(description)
	}
}
