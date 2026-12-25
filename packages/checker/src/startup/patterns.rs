//! A declaration of several module values still runs only once.

use fa_parser::{Name, SourceSpan};

use super::Initializer;
use crate::check::{Checker, checked_body};
use crate::checked::{Block, Category, ExpressionKind, Field, ObjectPart, Type};
use crate::codes;
use crate::destructuring::Bindings;
use crate::intervals::Interval;
use crate::scopes::{Body, ReturnRule};
use crate::values::Value;

impl<'tree> Checker<'tree> {
	/// Evaluate the pattern once. Each name then initializes from one field of
	/// the saved record and can be reassigned independently of the others.
	pub(super) fn pattern_initializers(
		&mut self,
		body: Body<'tree>,
		bindings: Bindings,
		names: &[Name],
		span: SourceSpan,
	) -> Option<Vec<Initializer>> {
		let mut intervals = Vec::new();
		let mut fields = Vec::new();
		let mut parts = Vec::new();
		for (position, &name) in names.iter().enumerate() {
			let text = self.text(name);
			let local = body.lookup(text)?;
			let ty = body.local(local)?.value_type?;
			let interval = body.facts.read(local).map(|side| side.interval);
			intervals.push(interval);
			fields.push(Field::new(text.to_owned(), ty));
			let value = Value::new(ExpressionKind::Local(local), ty, name.span());
			parts.push(ObjectPart::Value(position, value.expression));
		}
		let record = self.types.add_object(fields);
		let ty = Type::Object(record);
		let result = Value::new(ExpressionKind::Object(parts), ty, span);
		let block = Block {
			statements: bindings.statements,
			result: bindings
				.effects
				.completes
				.then(|| Box::new(result.expression)),
		};
		let checked = checked_body(body, block)?;
		let id = self.generated_function("pattern", span, 0, ty, checked);
		self.globals.pattern_sources.push((id, *names.first()?));
		let source = Initializer {
			id,
			ty,
			interval: None,
		};
		names
			.iter()
			.zip(intervals)
			.enumerate()
			.map(|(position, (&name, interval))| {
				self.pattern_binding(source, name, position, interval)
			})
			.collect()
	}

	fn pattern_binding(
		&mut self,
		source: Initializer,
		name: Name,
		position: usize,
		interval: Option<Interval>,
	) -> Option<Initializer> {
		let mut body = Body::new(ReturnRule::FieldDefault);
		let span = name.span();
		let local = body.temporary(span, source.ty)?;
		self.connect(&mut body, local, source);
		let Type::Object(record) = source.ty else {
			unreachable!("a pattern returns the record of its bindings")
		};
		let record_value = Value::new(ExpressionKind::Local(local), source.ty, span);
		let value = self.field_at(record_value, record, position, span);
		let ty = value.value_type();
		if self.types.ownership(ty) == Category::Unique {
			let text = self.text(name);
			let message = format!(
				"A pattern of module values used in a function or above it copies each part, but `{text}` is a resource. Declare the whole object and read its fields"
			);
			self.error(codes::UNIQUE_COPY, message, span);
			return None;
		}
		let checked = checked_body(body, value.copied().into_block().block)?;
		let id = self.generated_function("init", span, 0, ty, checked);
		Some(Initializer { id, ty, interval })
	}
}
