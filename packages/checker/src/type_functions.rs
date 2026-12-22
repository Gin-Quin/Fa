//! Type functions that inspect collection items and public object fields.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{ObjectId, Type};
use crate::codes;

impl Checker<'_> {
	pub fn collection_type_function(
		&mut self,
		name: &str,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Type> {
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
			("KeyType", Type::Table(id)) if id.is_map() => return Some(self.types.table_key(id)),
			("KeyType", _) => "a map",
			("Values", Type::Table(id)) if id.is_map() => return Some(self.types.map_pair(id)?.1),
			("Values", _) if let Some(item) = self.types.collection_item(subject) => {
				return Some(item);
			}
			("Values", _) => "a collection",
			(_, Type::Object(id)) if !self.types.is_tuple(id) && !self.is_range(subject) => {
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
