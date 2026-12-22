//! Type functions for collections, object fields and string literals.

mod logic;
mod signatures;

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{ExpressionKind, Field, ObjectId, ObjectPart, Type};
use crate::codes;
use crate::scopes::Body;
use crate::syntax::{self, View};
use crate::values::{Value, Wants};

impl Checker<'_> {
	pub fn collection_type_function(
		&mut self,
		name: &str,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Type> {
		if matches!(name, "Pick" | "Omit" | "Record") {
			return self.key_set_type(name, arguments, span);
		}
		let [argument] = arguments else {
			self.error(
				codes::UNKNOWN_TYPE,
				format!("`{name}` takes one type parameter"),
				span,
			);
			return None;
		};
		let subject = self.written_type(*argument, false)?;
		let expected = match (name, subject) {
			("Uppercase" | "Lowercase" | "Capitalize", _) => {
				return self.string_type(name, subject, span);
			}
			("KeyType", Type::Table(id)) if id.is_map() => return Some(self.types.table_key(id)),
			("KeyType", _) => "a map",
			("Values", Type::Table(id)) if id.is_map() => return Some(self.types.map_pair(id)?.1),
			("Values", _) if let Some(item) = self.types.collection_item(subject) => {
				return Some(item);
			}
			("Values", _) => "a collection",
			(_, Type::Object(id)) if !self.types.is_tuple(id) && !self.is_range(subject) => {
				if matches!(name, "Partial" | "Required") {
					let mut fields = self.types.fields(id).to_vec();
					fields.retain(|field| !field.name.starts_with('#'));
					for field in &mut fields {
						field.value_type = if name == "Partial" {
							self.optional(field.value_type)
						} else if let Some(inner) = self.without_none(field.value_type) {
							inner
						} else {
							self.error(
								codes::REQUIRED_NONE,
								format!(
									"Field `{}` has type `None` and cannot be required",
									field.name
								),
								span,
							);
							return None;
						};
					}
					return Some(Type::Object(self.types.add_object(fields)));
				}
				let mut paths = Vec::new();
				self.object_keys(id, name == "DeepKeys", "", &mut paths, span)?;
				return Some(self.types.add_flags(paths));
			}
			_ => "an object",
		};
		let found = self.describe(subject);
		self.error(
			codes::TYPE_FUNCTION_SUBJECT,
			format!("`{name}` expects {expected}, found {found}"),
			span,
		);
		None
	}

	fn string_type(&mut self, name: &str, subject: Type, span: SourceSpan) -> Option<Type> {
		let mut results = Vec::new();
		for member in self.types.members(&subject).to_vec() {
			match member {
				Type::String => results.push(member),
				Type::Literal(id) => {
					let text = self.types.literal(id);
					let result = match name {
						"Uppercase" => text.to_uppercase(),
						"Lowercase" => text.to_lowercase(),
						_ => {
							let mut chars = text.chars();
							chars
								.next()
								.into_iter()
								.flat_map(char::to_uppercase)
								.chain(chars)
								.collect()
						}
					};
					results.push(self.types.add_literal(&result));
				}
				_ => {
					self.error(
						codes::STRING_TYPE_SUBJECT,
						format!(
							"`{name}` expects a string type, found {}",
							self.describe(member)
						),
						span,
					);
					return None;
				}
			}
		}
		Some(self.types.union(results))
	}

	fn object_keys(
		&mut self,
		id: ObjectId,
		deep: bool,
		prefix: &str,
		paths: &mut Vec<String>,
		span: SourceSpan,
	) -> Option<()> {
		for field in self.types.fields(id).to_vec() {
			if field.name.starts_with('#') {
				continue;
			}
			let path = format!("{prefix}{}", field.name);
			if deep
				&& let Type::Object(child) = field.value_type
				&& !self.types.is_tuple(child)
				&& !self.types.fields(child).is_empty()
				&& !self.is_range(field.value_type)
			{
				self.nested(span, 1, |checker| {
					checker.object_keys(child, true, &format!("{path}."), paths, span)
				})?;
			} else {
				if paths.len() >= 128 {
					self.error(
						codes::TOO_MANY_FLAGS,
						"A Fields type can have at most 128 flags, including those in groups",
						span,
					);
					return None;
				}
				paths.push(path);
			}
		}
		Some(())
	}
}

impl<'tree> Checker<'tree> {
	fn key_set_type(&mut self, name: &str, arguments: &[usize], span: SourceSpan) -> Option<Type> {
		let [first, second] = arguments else {
			self.error(
				codes::UNKNOWN_TYPE,
				format!("`{name}` takes two parameters"),
				span,
			);
			return None;
		};
		if name == "Record" {
			let keys = self.selected_keys(*first)?;
			let item = self.written_type(*second, false)?;
			return self.record_keys(keys, item);
		}
		let subject = self.written_type(*first, false)?;
		let selected = self.selected_keys(*second)?;
		self.selected_type(subject, selected, name == "Pick", span)
	}

	fn selected_keys(&mut self, index: usize) -> Option<&'tree [usize]> {
		let index = self.bound_keys(index).unwrap_or(index);
		if let View::Object(keys) = syntax::view(self.tree, index) {
			return Some(keys);
		}
		self.error(
			codes::INVALID_KEY_SET,
			"Write a key set in braces",
			self.span(index),
		);
		None
	}

	fn selected_key(&mut self, index: usize) -> Option<(&'tree str, Option<&'tree [usize]>)> {
		if let Some((name, children)) = syntax::flag(self.tree, index) {
			let text = self.text(name);
			self.public_key(text, name.span())?;
			return Some((text, children));
		}
		self.error(
			codes::INVALID_KEY_SET,
			"Expected a field name or a group of fields",
			self.span(index),
		);
		None
	}

	fn record_keys(&mut self, keys: &[usize], item: Type) -> Option<Type> {
		let mut fields = Vec::new();
		for &index in keys {
			let (name, children) = self.selected_key(index)?;
			if Field::find(&fields, name).is_some() {
				self.error(
					codes::INVALID_KEY_SET,
					format!("Repeated key `{name}`"),
					self.span(index),
				);
				return None;
			}
			let ty = match children {
				None => item,
				Some(children) => self.nested(self.span(index), 1, |checker| {
					checker.record_keys(children, item)
				})?,
			};
			fields.push(Field::new(name.into(), ty));
		}
		Some(Type::Object(self.types.add_object(fields)))
	}

	/// Iterate fields in declaration order. A nested omission of every
	/// member removes the enclosing group as well.
	fn selected_type(
		&mut self,
		subject: Type,
		keys: &[usize],
		pick: bool,
		span: SourceSpan,
	) -> Option<Type> {
		let Type::Object(id) = subject else {
			self.error(
				codes::INVALID_KEY_SET,
				"Only an object has named fields",
				span,
			);
			return None;
		};
		if self.types.is_tuple(id) || self.is_range(subject) {
			self.error(
				codes::INVALID_KEY_SET,
				"Select the fields of an object",
				span,
			);
			return None;
		}
		let mut source = self.types.fields(id).to_vec();
		source.retain(|field| !field.name.starts_with('#'));
		let mut selected = vec![None; source.len()];
		for &index in keys {
			let (name, children) = self.selected_key(index)?;
			let Some((position, _)) = Field::find(&source, name) else {
				self.error(
					codes::INVALID_KEY_SET,
					format!("Unknown field `{name}`"),
					self.span(index),
				);
				return None;
			};
			if selected[position]
				.replace((children, self.span(index)))
				.is_some()
			{
				self.error(
					codes::INVALID_KEY_SET,
					format!("Repeated key `{name}`"),
					self.span(index),
				);
				return None;
			}
		}
		let mut fields = Vec::new();
		for (mut field, selection) in source.into_iter().zip(selected) {
			if let Some((Some(children), span)) = selection {
				field.value_type = self.nested(span, 1, |checker| {
					checker.selected_type(field.value_type, children, pick, span)
				})?;
				if matches!(field.value_type, Type::Object(group) if self.types.fields(group).is_empty())
				{
					continue;
				}
			} else if selection.is_some() != pick {
				continue;
			}
			fields.push(field);
		}
		Some(Type::Object(self.types.add_object(fields)))
	}

	pub fn select_fields(
		&mut self,
		body: &mut Body<'tree>,
		name: &str,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let mut inputs =
			self.builtin_arguments(name, span, arguments, ["object", "keys"].into_iter())?;
		// The keys are compile-time constants and only the source is evaluated.
		inputs.sort_by_key(|&(position, _)| position);
		let arguments = [inputs[0].1, inputs[1].1];
		let source = self.value(body, arguments[0], Wants::Value)?;
		if !source.effects.completes {
			return Some(source.at(span));
		}
		let keys = self.selected_keys(arguments[1])?;
		let from = source.value_type();
		let target = self.selected_type(from, keys, name == "pick", span)?;
		self.held(body, source, span, |checker, _, local| {
			let source = Value::new(ExpressionKind::Local(local), from, span);
			Some(checker.selected_value(source, target))
		})
	}

	fn selected_value(&self, source: Value, target: Type) -> Value {
		if source.value_type() == target {
			return source;
		}
		let (Type::Object(from), Type::Object(to)) = (source.value_type(), target) else {
			unreachable!("only nested objects are projected")
		};
		let span = source.span();
		let parts = self
			.types
			.fields(to)
			.iter()
			.enumerate()
			.map(|(position, field)| {
				let (index, _) =
					Field::find(self.types.fields(from), &field.name).expect("selected field");
				let item = self.field_at(source.clone(), from, index, span);
				let value = self.selected_value(item, field.value_type);
				ObjectPart::Value(position, value.expression)
			})
			.collect();
		Value::new(ExpressionKind::Object(parts), target, span)
	}
}
