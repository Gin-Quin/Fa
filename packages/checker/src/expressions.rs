//! Expressions: the dispatch over their kinds, whether a value goes where a type is expected,
//! literals, templates and names.

use fa_parser::nodes::{IntegerLiteral, StringPart};
use fa_parser::{Name, SourceSpan};

use crate::check::Checker;
use crate::checked::{
	ArrayStorage, Expression, ExpressionKind, Integer, IntegerBase, IntegerType, Kind, LocalId,
	Target, TemplatePart, Type, UnionId,
};
use crate::codes;
use crate::entry::Role;
use crate::generics::{MemberInput, Usage};
use crate::intervals::Interval;
use crate::list_items::ListItems;
use crate::scopes::{Body, OffsetRule, ReturnRule};
use crate::statements;
use crate::syntax::{self, View};
use crate::values::{Effects, Value, Wants, known};

impl<'tree> Checker<'tree> {
	/// `an Integer`, `a UInt8`, `a Boolean`, …
	pub fn describe(&self, value_type: Type) -> String {
		if !value_type.has_values() {
			return "no value".to_string();
		}
		let name = self.type_name(value_type);
		let article = if name.starts_with(['A', 'E', 'I', 'O']) {
			"an"
		} else {
			"a"
		};
		format!("{article} `{name}`")
	}

	pub fn type_name(&self, value_type: Type) -> String {
		if let Some(name) = self.types.recursive_name(value_type) {
			return name.to_owned();
		}
		if let Some(name) = self.abstract_parameter(value_type) {
			return self.text(name).to_owned();
		}
		if self.error_types.all == Some(value_type) {
			return "Error".to_owned();
		}
		if let Some(name) = self.declared_name(value_type) {
			return name;
		}
		match value_type {
			Type::Integer(integer) => integer.name(self.target),
			Type::Fields(id) => self.fields_name(id),
			Type::BigInt => "BigInt".to_owned(),
			Type::Enumeration(id) => self.types.enumeration_name(id),
			Type::FloatLiteral(bits) => format!("{:?}", f64::from_bits(bits)),
			Type::BooleanLiteral(value) => value.to_string(),
			Type::Float => "Float".to_string(),
			Type::Float32 => "Float32".to_string(),
			Type::Percentage => "Percentage".to_string(),
			Type::Boolean => "Boolean".to_string(),
			Type::String => "String".to_string(),
			Type::Literal(id) => format!("\"{}\"", self.types.literal(id)),
			Type::None => "None".to_string(),
			Type::Tagged(id) => self.types.tagged(id).tag(),
			Type::Union(union) => match self.types.alternatives(union) {
				[Type::None, rest @ ..] if let Some(name) = self.types.union_name(rest) => {
					format!("{name}?")
				}
				items if let Some(name) = self.types.union_name(items) => name.to_owned(),
				[Type::None, inner] => format!("{}?", self.type_name(*inner)),
				alternatives => {
					let mut names = alternatives.to_vec();
					names.sort_by_key(|item| *item == Type::None);
					names
						.iter()
						.map(|&item| self.type_name(item))
						.collect::<Vec<_>>()
						.join(" | ")
				}
			},
			Type::Object(_) if self.is_range(value_type) => "Range".to_string(),
			Type::Object(_) if let Some(component) = self.types.component(value_type) => {
				self.text(self.declared_types[component].name).to_owned()
			}
			Type::Object(object) | Type::Cell(object) => self.object_name(object),
			Type::Table(id) => {
				let name = id.kind;
				match self.types.map_pair(id) {
					Some((key, value)) => format!(
						"{name:?}<{}, {}>",
						self.type_name(key),
						self.type_name(value)
					),
					None => format!("{name:?}<{}>", self.type_name(self.types.table_item(id))),
				}
			}
			Type::Array(id) => {
				let item = self.type_name(self.types.item_type(id));
				match id.storage {
					ArrayStorage::Inline(limit) => format!("InlineArray<{item}, {limit}>"),
					ArrayStorage::Growing => format!("GrowingArray<{item}>"),
					ArrayStorage::Bytes => "Bytes".to_string(),
					ArrayStorage::Pool => format!("Pool<{item}>"),
					ArrayStorage::GrowingPool => format!("GrowingPool<{item}>"),
					ArrayStorage::Dynamic => format!("Array<{item}>"),
				}
			}
			Type::Function(id) => {
				let signature = self.types.function(id);
				let parameters = signature
					.parameters
					.iter()
					.enumerate()
					.map(|(i, &ty)| {
						let name = signature.names.get(i).filter(|name| !name.is_empty());
						let name = name.map(|&name| self.text(name));
						let name = name.map_or(String::new(), |name| format!("{name}: "));
						if signature.variadic
							&& i + 1 == signature.parameters.len()
							&& let Some(item) = self.types.array_item(ty)
						{
							format!("...{name}{}", self.type_name(item))
						} else {
							name + &self.type_name(ty)
						}
					})
					.collect::<Vec<_>>()
					.join(", ");
				let errors = match signature.errors {
					Type::Never => String::new(),
					errors => format!(" throws {}", self.type_name(errors)),
				};
				let mode = if signature.is_async { "async " } else { "" };
				format!(
					"{mode}({parameters}) => {}{errors}",
					self.type_name(signature.result)
				)
			}
			Type::Task(id) => {
				let task = self.types.task(id);
				let result = self.type_name(task.result);
				match task.errors {
					Type::Never => format!("Task<{result}>"),
					errors => format!("Task<{result}> throws {}", self.type_name(errors)),
				}
			}
			Type::Pointer(id) => match self.types.pointer_target(id) {
				Type::String => "CString".to_string(),
				target => format!("Pointer<{}>", self.type_name(target)),
			},
			Type::Subscription => "Subscription".to_string(),
			Type::Void => "Void".to_string(),
			Type::Never => "Never".to_string(),
		}
	}

	/// A literal or operation takes its expected type from its own kind.
	pub fn wanted(&self, wants: Wants, kind: Kind) -> Wants {
		match wants.value() {
			Wants::Type(expected) => {
				Wants::Type(self.types.alternative(expected, kind).unwrap_or(expected))
			}
			wants => wants,
		}
	}

	/// The value as an operation reads it: one alternative, which is not `none`. A string literal type,
	/// or a union of string literals alone, is a `String` there, the facts of its position aside.
	pub fn present(&mut self, value: Value, operator: &str) -> Option<Value> {
		let actual = value.value_type();
		if self.types.only_float_literals(actual) {
			return Some(
				Value::new(value.expression.kind, Type::Float, value.expression.span)
					.with(None, value.effects),
			);
		}
		if matches!(actual, Type::Union(_)) && self.types.only_integers(actual) {
			return Some(value.into_integer_value(&self.types));
		}
		if let Some(length) = self.literal_length(actual) {
			let Value {
				expression,
				effects,
				..
			} = value;
			let kind = expression.kind;
			return Some(
				Value::new(kind, Type::String, expression.span).with(Some(length), effects),
			);
		}
		if let Type::Union(union) = actual {
			if !matches!(self.types.alternatives(union), [Type::None, _]) {
				let message = format!(
					"{} can hold any of `{}`: narrow it with `is` before using `{operator}`",
					self.subject(value.span()),
					self.type_name(actual)
				);
				self.error(codes::NEEDS_NARROWING, message, value.span());
				return None;
			}
		} else if actual != Type::None {
			return Some(value);
		}
		// `.` has a safe form, `?.`, which reads only a value that is there
		let advice = if operator == "." {
			": write `?.` to read it only when it holds one"
		} else {
			""
		};
		let message = format!(
			"{} may be `none`, and `{operator}` needs a value{advice}",
			self.subject(value.span())
		);
		self.error(codes::MAY_BE_NONE, message, value.span());
		None
	}

	/// `Integer` on the target.
	pub fn integer(&self) -> IntegerType {
		IntegerBase::Integer.whole(self.target)
	}

	/// Checks an expression, one level deeper, and its type when one is expected.
	pub fn value(&mut self, body: &mut Body<'tree>, index: usize, wants: Wants) -> Option<Value> {
		self.checked_value(body, index, wants, false)
	}

	/// The last expression of a block: a value of the expected type, or no value, which leaves
	/// the block without one for its caller to report.
	pub fn tail(&mut self, body: &mut Body<'tree>, index: usize, wants: Wants) -> Option<Value> {
		self.checked_value(body, index, wants, true)
	}

	fn checked_value(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		wants: Wants,
		accepts_void: bool,
	) -> Option<Value> {
		let span = self.span(index);
		let request = if matches!(wants, Wants::Result(_))
			&& body.access.returned.is_some()
			&& matches!(
				syntax::view(self.tree, index),
				View::Call { .. } | View::Try(_)
			) {
			Wants::Reference
		} else {
			wants
		};
		let value = self.nested(span, 1, |checker| checker.expression(body, index, request))?;
		if self.reads_side != Some(span) {
			self.no_side(&value)?;
		}
		let mut value = self.typed(body, value, wants, accepts_void)?;
		self.stays_foreign(value.value_type(), span)?;
		// A property gives its component a value of its own, like `Column { children = items }`.
		if body.return_rule == ReturnRule::Property
			&& matches!(wants, Wants::Result(_))
			&& crate::iteration::place_root(&value.expression).is_some()
		{
			value = value.stored_item(&self.types);
		}
		// A written branch checks its own returns. An operation that merely
		// uses a branch or a block internally still owes a proof here.
		if let Wants::Result(expected) = wants
			&& value.effects.completes
			&& value.value_type() != Type::Void
			&& !syntax::forwards_result(self.tree, index)
		{
			if body.access.returned.is_some() {
				value.borrow_view();
			}
			self.check_return_owner(body, &value)?;
			let returned = value.saved(self, &mut body.facts, expected);
			self.prove_guarantees(body, Some(returned), value.span());
		}
		Some(value)
	}

	/// The value, when it has the type expected.
	pub fn typed(
		&mut self,
		body: &mut Body<'tree>,
		value: Value,
		wants: Wants,
		accepts_void: bool,
	) -> Option<Value> {
		if !value.effects.completes || value.value_type() == Type::Never {
			let mut value = value;
			value.effects.completes = false;
			value.expression.value_type = Type::Never;
			return Some(value);
		}
		let mut value = value;
		// In an unannotated place a member literal infers its enumeration.
		// The exact value stays in the facts. A copied subset keeps its type.
		if wants == Wants::Value
			&& let Type::Enumeration(id) = value.value_type()
			&& matches!(value.expression.kind, ExpressionKind::Integer(_))
		{
			value.expression.value_type = Type::Enumeration(self.types.whole_enumeration(id));
		}
		if let Wants::Type(expected) = wants.value() {
			if value.value_type() == Type::String
				&& let ExpressionKind::Local(local) = value.expression.kind
				&& let Some(text) = body.local(local)?.literal_string.as_deref()
				&& let Some(&literal) =
					self.types.members(&expected).iter().find(
						|ty| matches!(ty, Type::Literal(id) if self.types.literal(*id) == text),
					) {
				value.expression.value_type = literal;
				value.interval = None;
				value.origin = None;
			}
			self.scalar_literal(&mut value, expected, Some(body));
			value = self.tagged_literal(value, expected);
			if self.types.holds_lent(value.value_type()) {
				value = self.as_any_element(body, value, expected)?;
			}
			if let Type::Function(given) = value.value_type()
				&& let Some(Type::Function(target)) =
					self.types.alternative(expected, Kind::Function)
				&& given != target
			{
				value = self.adapt_function(value, given, target)?;
			}
			if let Type::Task(given) = value.value_type()
				&& let Some(Type::Task(target)) = self.types.alternative(expected, Kind::Task)
				&& self.types.widens_task(target, given)
			{
				value = self.converted_task(body, value, target)?;
			}
			if self.types.alternative(expected, Kind::Object).is_some()
				&& self
					.types
					.alternative_for(expected, value.value_type())
					.is_none()
			{
				value = self.object_data(value);
			}
			if matches!(value.value_type(), Type::Union(_))
				&& self.types.only_integers(value.value_type())
				&& self.types.integer_hull(expected).is_some()
				&& !self.types.multiple_integers(expected)
			{
				value = value.into_integer_value(&self.types);
			}
		}
		let is_void = value.value_type() == Type::Void;
		if let Wants::Type(expected) = wants.value()
			&& !(accepts_void && is_void)
			&& !self.goes_into(body, &mut value, expected)
		{
			return None;
		}
		if let Wants::Type(expected) = wants.value()
			&& self.types.both_numeric_kinds(expected)
		{
			value = value.into_integer_alternative(&self.types, expected)?;
		}
		if let Wants::Type(expected) = wants.value()
			&& self.types.needs_item_type(value.value_type())
		{
			// A store supplies a type even when the value came from an indexed expression.
			let target = self
				.types
				.alternative_for(expected, value.value_type())
				.unwrap_or(expected);
			let span = value.span();
			let effects = value.effects;
			let block = value.into_block();
			value = Value::new(ExpressionKind::Sequence(block.block), target, span)
				.with(block.interval, effects);
		}
		let target = match wants.value() {
			Wants::Type(expected) if !is_void => expected,
			_ => value.value_type(),
		};
		let copies = matches!(wants, Wants::Copy(_))
			&& self.types.changes_records(value.value_type(), target)
			&& crate::iteration::place_root(&value.expression).is_some();
		self.record_store(body, if copies { value.copied() } else { value }, target)
	}

	/// An already checked value. An integer can fit by its interval or compare
	/// with an integer of another range even when its type alone is too wide.
	pub fn position(&self, union: UnionId, given: Type) -> i128 {
		if matches!(given, Type::Object(_))
			&& let Some(index) = self
				.types
				.alternatives(union)
				.iter()
				.position(|&item| item == given)
		{
			return index as i128;
		}
		let mixed = self.types.both_integer_kinds(Type::Union(union));
		self.types
			.alternatives(union)
			.iter()
			.position(|&item| match (item, given) {
				(Type::Integer(a), Type::Integer(b)) => {
					(!mixed || a.base.is_wide() == b.base.is_wide())
						&& Interval::of(a).contains(Interval::of(b))
				}
				_ => self.types.holds(item, given),
			})
			.expect("a checked value has an alternative") as i128
	}

	/// An integer has its own interval, which even its type can fail to contain in a clause.
	pub(crate) fn goes_into(
		&mut self,
		body: &Body<'tree>,
		value: &mut Value,
		expected: Type,
	) -> bool {
		let actual = value.value_type();
		if !self.check_object_choice(expected, actual, value.span()) {
			return false;
		}
		if matches!(actual, Type::Integer(_)) && self.types.multiple_integers(expected) {
			let literal = matches!(value.expression.kind, ExpressionKind::Integer(_));
			return self.fits_union(value.span(), literal, value.side().interval, expected);
		}
		let target = self
			.types
			.alternative_for(expected, actual)
			.unwrap_or(expected);
		let (code, message) = match (target, actual) {
			(Type::Never, _) => (
				codes::TYPE_MISMATCH,
				format!(
					"No value satisfies `Never`. This expression produces {}",
					self.describe(actual)
				),
			),
			(Type::Enumeration(target), Type::Enumeration(id))
				if target.same_declaration(id)
					&& (self.types.accepts(Type::Enumeration(target), actual)
						|| self.types.enumeration_members(id).all(|member| {
							self.types.includes_member(target, member.value)
								|| !value.side().may_equal(&body.facts, member.value)
						})) =>
			{
				// Each arm proves the destination separately. Their interval
				// alone at the join could include an excluded member.
				value.expression.value_type = Type::Enumeration(target);
				return true;
			}
			(Type::Integer(target), Type::Integer(_)) => {
				let is_literal = matches!(value.expression.kind, ExpressionKind::Integer(_));
				let interval = known(value.interval, actual);
				return self.fits(value.span(), is_literal, interval, target, body.offsets);
			}
			(Type::Object(wanted), Type::Object(given))
				if matches!(value.expression.kind, ExpressionKind::Object(_))
					&& let Some(name) = self.types.missing_field(given, wanted) =>
			{
				(
					codes::UNKNOWN_FIELD_GIVEN,
					format!("`{name}` is not a field of the expected type"),
				)
			}
			_ if self.types.accepts(expected, actual) => return true,
			(Type::Table(wanted), Type::Table(given))
				if wanted.kind == given.kind
					&& self.types.table_key(wanted) != self.types.table_key(given)
					&& self
						.types
						.accepts(self.types.table_key(wanted), self.types.table_key(given)) =>
			{
				(
					codes::INEXACT_KEY,
					format!(
						"The keys of {} must match {} exactly. Convert the collection with .from()",
						self.describe(actual),
						self.describe(self.types.table_key(wanted))
					),
				)
			}
			(Type::Percentage, _)
				if matches!(
					value.expression.kind,
					ExpressionKind::Integer(_) | ExpressionKind::Float(_)
				) =>
			{
				(
					codes::MISSING_PERCENT,
					"Expected a `Percentage` here: write the number with a `%` suffix".to_string(),
				)
			}
			(_, Type::None) if matches!(value.expression.kind, ExpressionKind::None) => {
				let optional = self.optional(expected);
				let message = format!(
					"Expected {} here, which is never `none`: write the type `{}` to accept it",
					self.describe(expected),
					self.type_name(optional)
				);
				(codes::NONE_NOT_ACCEPTED, message)
			}
			_ if actual.may_be_none() && !expected.may_be_none() => (
				codes::MAY_BE_NONE,
				format!(
					"{} may be `none`, but {} is expected here",
					self.subject(value.span()),
					self.describe(target)
				),
			),
			(Type::Object(wanted), Type::Object(given))
				if let Some(name) = self.types.missing_field(wanted, given) =>
			{
				let missing = match crate::relations::is_links_name(name) {
					true => "relations between its collections".to_owned(),
					false => format!("`{name}`"),
				};
				(
					codes::TYPE_MISMATCH,
					format!(
						"Expected {} here, but this `{}` has no {missing}",
						self.describe(expected),
						self.type_name(actual)
					),
				)
			}
			(_, Type::Literal(_)) if let ExpressionKind::String(text) = &value.expression.kind => (
				codes::TYPE_MISMATCH,
				format!("\"{text}\" doesn't satisfy `{}`", self.type_name(expected)),
			),
			_ => {
				let expected = self.describe(expected);
				let actual = self.describe(actual);
				let message = match value.expression.kind {
					ExpressionKind::Arithmetic { .. } | ExpressionKind::Negate { .. } => {
						format!("The result is {actual}, not {expected}")
					}
					_ => format!("Expected {expected} here, but this is {actual}"),
				};
				(codes::TYPE_MISMATCH, message)
			}
		};
		self.error(code, message, value.span());
		false
	}

	/// Whether an integer value goes where `expected` is: its interval must be inside the range.
	/// A literal of one value is named by that value. `rule` chooses the advice: a clause holds
	/// no test.
	pub fn fits(
		&mut self,
		span: SourceSpan,
		is_literal: bool,
		interval: Interval,
		expected: IntegerType,
		rule: OffsetRule,
	) -> bool {
		let range = Interval::of(expected);
		if range.contains(interval) {
			return true;
		}
		let (code, subject, [be, fit, exceed]) = match interval.minimum {
			value if is_literal && value == interval.maximum => (
				codes::LITERAL_DOES_NOT_FIT,
				value.to_string(),
				["is", "doesn't fit", "exceeds"],
			),
			_ => (
				codes::MAY_NOT_FIT,
				self.subject(span),
				["may be", "may not fit", "may exceed"],
			),
		};
		let is_below = interval.minimum < range.minimum;
		// a value that may be negative says so; a whole type is named; a ranged one gives the
		// bound it breaks
		let is_ranged = expected != expected.base.whole(self.target);
		let problem = match (is_below, is_ranged) {
			(true, _) if expected.minimum == 0 && code == codes::MAY_NOT_FIT => {
				format!("{be} negative")
			}
			(_, false) => format!("{fit} in {}", self.describe(Type::Integer(expected))),
			(true, true) => format!("{be} less than the minimum value of {}", expected.minimum),
			(false, true) => format!("{exceed} the maximum value of {}", expected.maximum),
		};
		let advice = match rule {
			_ if code != codes::MAY_NOT_FIT => "",
			OffsetRule::Exact => ": state its range in an earlier `where`",
			_ => ": narrow it with a test first",
		};
		self.error(code, format!("{subject} {problem}{advice}"), span);
		false
	}

	/// A constant expression: the checker computes some of them itself.
	fn closed_expression(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		wants: Wants,
	) -> Option<Value> {
		match syntax::view(self.tree, index) {
			View::Arithmetic { .. } | View::Negate(_) => {
				if let Some(number) = self.constant_number(index, wants) {
					return number;
				}
			}
			View::Is { value, .. } if self.names_type(value) => {
				let result = self.type_condition(index)?;
				return Some(Value::boolean(result, self.span(index)));
			}
			_ => {}
		}
		self.compile_time.unfolded = Some(index);
		self.expression(body, index, wants)
	}

	/// Every arm is a call: the frame of this function is on the stack once per level of
	/// nesting, and it stays small only that way.
	pub(crate) fn expression(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		wants: Wants,
	) -> Option<Value> {
		let span = self.span(index);
		if wants == Wants::Item && !syntax::chooses_items(self.tree, index) {
			return self.list_item(body, index);
		}
		if self.is_evaluated(index) {
			return self.evaluated_call(body, index, wants);
		}
		if let Some(derived) = self.derived_call(body, index) {
			return derived;
		}
		if body.return_rule == ReturnRule::Constant
			&& (self.compile_time.unfolded.take_if(|found| *found == index)).is_none()
		{
			return self.closed_expression(body, index, wants);
		}
		if let Wants::Type(Type::Object(id)) = wants.value()
			&& self.is_callback_table(id)
		{
			return self.callback_argument(body, id, index);
		}
		if self.callback_at(body, index).is_some() {
			return self.callback_instance(body, index, Usage::Reference(wants));
		}
		if let Some(id) = self.inferred_member(body, index, MemberInput::Bare, wants)? {
			return self.bare_member(id, span);
		}
		if let Some((template, explicit)) = self.generic_at(Some(body), index) {
			if !template.is_function() {
				self.type_as_value(span);
				return None;
			}
			let explicit = explicit.unwrap_or_default();
			let usage = Usage::Reference(wants);
			let id = self.reflecting(Some(body), explicit, |checker| {
				checker.applied_function(template, explicit, span, usage)
			})?;
			return self.function_value(id, span);
		}
		if let Some((target, _)) = syntax::application(self.tree, index) {
			if syntax::identifier(self.tree, target)
				.is_some_and(|name| body.lookup(self.text(name)).is_some())
			{
				self.error(
					codes::GENERIC_ARITY,
					"This value takes no generic arguments",
					span,
				);
			} else if self.type_or_constraint(index, true).is_some() {
				self.type_as_value(span);
			}
			return None;
		}
		if syntax::lambda(self.tree, index) {
			let expected = match self.wanted(wants, Kind::Function) {
				Wants::Type(Type::Function(id)) => Some(self.types.function(id).clone()),
				_ => None,
			};
			return self.lambda(body, index, expected.as_ref(), false);
		}
		match syntax::view(self.tree, index) {
			View::Template(parts) => self.template(body, parts, span),
			View::Name(name) => self.name(body, name, span, wants),
			View::Fields(_) => {
				self.error(
					codes::TYPE_MISMATCH,
					"A Fields declaration gives a type, not a value",
					span,
				);
				None
			}
			View::Enumeration(_) => self.anonymous_enumeration(span),
			View::NamedUnion { .. } => self.anonymous_union(span),
			View::ImplicitMember(name) => self.implicit_member(name, span, wants),
			View::Percentage(operand) => self.percentage_expression(body, operand, span),
			View::Copy(operand) => self.copy_expression(body, operand, span, wants),
			View::Negate(operand) => self.negate(body, operand, span, wants),
			View::Not(operand) => self.not(body, operand, span),
			View::Arithmetic { operator, operands } => {
				self.arithmetic(body, operator, operands, span, wants)
			}
			View::Comparison {
				operands,
				operators,
			} => self.comparison(body, operands, operators, span),
			View::Is {
				value,
				pattern,
				negated,
			} => self.is_expression(body, value, pattern, negated, span),
			View::Range(range) => self.range_value(body, range),
			View::IsIn {
				value,
				collection,
				negated,
			} => self.membership(body, value, collection, negated, span),
			View::Logic { operator, operands } => self.logic(body, operator, operands, span),
			View::Fallback(operands) => self.fallback(body, operands, span, wants),
			View::Partial { .. } => self
				.partial(body, index, false, None, wants)
				.map(|result| result.value),
			View::Compose(operands) => self
				.composition(body, operands, span, None, wants)
				.map(|(value, _)| value),
			View::Call {
				callee,
				arguments: [argument],
			} if body.access.observations.ensures
				&& syntax::identifier(self.tree, callee)
					.is_some_and(|name| matches!(self.text(name), "old" | "new")) =>
			{
				let exit = self.text(syntax::identifier(self.tree, callee)?) == "new";
				self.contract_moment(body, *argument, exit, span)
			}
			View::Call { callee, arguments } => self.call(body, index, callee, arguments, wants),
			View::Access(operands) if matches!(syntax::view(self.tree, operands[0]), View::Name(name) if self.text(name) == "console") => {
				self.console_reference(body, operands, span)
			}
			View::Access(operands) => self.access(body, operands, span),
			View::Object(members) => self.object_literal(body, None, members, span, wants),
			View::TypedObject { type_name, members } => {
				self.object_literal(body, Some(type_name), members, span, wants)
			}
			View::List(items) => self.array_literal(body, ListItems::Written(items), span, wants),
			View::Tuple {
				items,
				is_grouped: true,
			} => self.tuple_literal(body, items, span, wants),
			View::Tuple { items, .. } => self.tuple_without_parentheses(items, span),
			View::Index { target, index } => self.item(body, target, index, span),
			View::SafeAccess { left, steps } => self.safe_access(body, left, &steps, wants, span),
			View::If { .. } => self.if_expression(body, index, wants),
			View::When { subject, branches } => {
				self.when_expression(body, subject, branches, span, wants)
			}
			View::For(source) if wants == Wants::Item => {
				statements::for_items(self, body, source, span)
			}
			View::StaticIf { .. } => self.static_if(body, index, span, wants),
			View::StaticFor(_) if wants == Wants::Item => self.static_code(body, index, wants),
			View::Do(block) => self.do_block(body, block, span, wants),
			View::Loop(loop_body) => {
				statements::loop_expression(self, body, loop_body, span, wants)
			}
			View::Try(covered) => self.try_expression(body, covered, span, wants),
			View::Catch {
				left,
				name,
				handler,
			} => self.catch(body, left, name, handler, span, wants),
			View::Throw(error) => self.throw(body, error, span),
			View::Await(operand) => self.await_expression(body, operand, span, wants),
			View::Start(operand) => self.start_expression(body, operand, span, wants),
			View::Watch => self.watch(body, index, span, true),
			View::Break(_) | View::Return(_) | View::Continue => {
				statements::jump(self, body, index, span)
			}
			View::Misplaced if syntax::spread(self.tree, index).is_some() => {
				self.error(
					codes::INVALID_SPREAD,
					"Spread a value inside a collection or into a variadic parameter",
					span,
				);
				None
			}
			view => self.simple(view, span, wants),
		}
	}

	fn percentage_expression(
		&mut self,
		body: &mut Body<'tree>,
		operand: usize,
		span: SourceSpan,
	) -> Option<Value> {
		let value = self.value(body, operand, Wants::Operand)?;
		if !value.effects.completes {
			return Some(value.at(span));
		}
		self.percentage(value, span)
	}

	/// A copy has its own storage but proves the same facts as its input.
	fn copy_expression(
		&mut self,
		body: &mut Body<'tree>,
		operand: usize,
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		let wants = wants.value();
		let operand_wants = match wants {
			Wants::Type(expected) if self.types.has_places(expected) => Wants::Copy(expected),
			_ => wants,
		};
		let mut value = self.value(body, operand, operand_wants)?;
		if value.effects.completes {
			// A copy to a narrower record duplicates only the selected
			// data. The original owner retains its destructor.
			let value_type = match (wants, value.value_type()) {
				(Wants::Type(expected), ty @ Type::Object(_)) => {
					self.types.alternative_for(expected, ty).unwrap_or(ty)
				}
				_ => value.value_type(),
			};
			value.expression = Expression {
				value_type,
				kind: ExpressionKind::Copy(Box::new(value.expression)),
				span,
			};
		}
		Some(value.at(span))
	}

	/// `try` leaves no trace: its operand gives the value.
	fn try_expression(
		&mut self,
		body: &mut Body<'tree>,
		covered: usize,
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		self.propagating(body, span, |checker, body| {
			checker.expression(body, covered, wants)
		})
	}

	/// A literal, or an expression refused without looking inside.
	fn simple(&mut self, view: View<'tree>, span: SourceSpan, wants: Wants) -> Option<Value> {
		let refusal = match view {
			View::Integer(_) | View::BigInteger(_) | View::Float(_) | View::String(_)
				if self.parser_reported(span) =>
			{
				return None;
			}
			View::Integer(literal) => return self.literal(literal, span, wants),
			View::BigInteger(text) => return Value::big_literal(self.text(text), span),
			View::Float(value) => {
				let float = match wants.value() {
					Wants::Type(ty) => self.types.float_type(ty).unwrap_or(Type::Float),
					_ => Type::Float,
				};
				return self.rounded_literal(value, float, span);
			}
			View::Boolean(value) => return Some(Value::boolean(value, span)),
			View::String(text) => {
				let kind = ExpressionKind::String(text.to_string());
				let length = Interval::units(text);
				let value = Value::new(kind, Type::String, span).with(Some(length), Effects::NONE);
				return match wants.value() {
					Wants::Type(expected) => self.adapted(value, expected),
					_ => Some(value),
				};
			}
			View::None => return Some(Value::new(ExpressionKind::None, Type::None, span)),
			View::Invalid => return None,
			View::EmptyGroup => {
				self.error(
					codes::TOO_FEW_ITEMS,
					"`()` is not a value: write a value between the parentheses",
					span,
				);
				return None;
			}
			View::Placeholder => {
				self.error(
					codes::LATER_LEVEL,
					"`...` leaves out code in an example: write the code it stands for",
					span,
				);
				return None;
			}
			View::Test { .. } => {
				self.error(
					codes::MISPLACED_TEST,
					"Declare a test at the top level of a `.test.fa` file or in one of its namespaces",
					span,
				);
				return None;
			}
			View::Later(later, _) => later,
			View::ErrorType | View::Optional(_) | View::Union(_) => {
				self.type_as_value(span);
				return None;
			}
			View::For(_) | View::While { .. } => {
				self.error(
					codes::LOOP_WITHOUT_VALUE,
					"A `for` or a `while` may run zero times, so it has no value: use a `loop` and `break` with the value",
					span,
				);
				return None;
			}
			View::Property { .. } | View::Mount | View::Render(_) => {
				self.error(
					codes::COMPONENT_STATEMENT,
					"Only the body of a component declares this: write it directly there",
					span,
				);
				return None;
			}
			_ => {
				self.error(
					codes::VOID_VALUE,
					"This statement has no value. Write it on its own line",
					span,
				);
				return None;
			}
		};
		self.later(refusal, span);
		None
	}

	fn literal(
		&mut self,
		literal: IntegerLiteral,
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		if let Wants::Type(ty) = wants.value()
			&& self.types.members(&ty).contains(&Type::BigInt)
			&& self.types.float_type(ty).is_some()
		{
			self.error(codes::TYPE_MISMATCH,
				"This integer literal could denote a float or a BigInt. Write a decimal point or the suffix `n`",
				span);
			return None;
		}
		if self.wanted(wants, Kind::Number) == Wants::Type(Type::BigInt) {
			return Some(Value::big_integer(signed(literal), span));
		}
		if let Some(float) = self.wanted_float(wants) {
			return self.float_literal(literal.magnitude, literal.is_negative, float, span);
		}
		if let Wants::Type(expected) = wants.value()
			&& self.types.both_integer_kinds(expected)
		{
			return Some(Value::integer_literal(
				signed(literal),
				Type::Integer(self.integer()),
				span,
			));
		}
		if let Wants::Type(Type::Integer(expected)) = self.wanted(wants, Kind::Number)
			&& expected.base.is_wide()
		{
			return Some(Value::integer_literal(
				signed(literal),
				Type::Integer(expected),
				span,
			));
		}
		let value = match wants {
			Wants::NumericOperand(_) if signed(literal) >= i128::MIN => signed(literal),
			_ => self.integer_literal(literal, span)?,
		};
		Some(Value::integer_literal(
			value,
			Type::Integer(self.integer()),
			span,
		))
	}

	pub fn integer_literal(
		&mut self,
		literal: IntegerLiteral,
		span: SourceSpan,
	) -> Option<Integer> {
		self.default_integer(signed(literal), span)
	}

	pub fn default_integer(&mut self, value: Integer, span: SourceSpan) -> Option<Integer> {
		if !Interval::bounds(Target::Native).contains(Interval::exact(value)) {
			self.error(
				codes::LITERAL_TOO_LARGE,
				format!("{value} doesn't fit in an `Integer`, which holds −2^63 to 2^63 − 1"),
				span,
			);
			return None;
		};
		if !Interval::bounds(self.target).contains(Interval::exact(value)) {
			self.error(
				codes::OUTSIDE_JAVASCRIPT_BOUNDS,
				format!(
					"{value} doesn't fit in an `Integer` on JavaScript, which holds ±(2^53 − 1)"
				),
				span,
			);
			return None;
		}
		Some(value)
	}

	/// The float type that `wants` asks of a number, if it asks one.
	fn wanted_float(&self, wants: Wants) -> Option<Type> {
		match self.wanted(wants, Kind::Number) {
			Wants::Type(float) if float.is_float() => Some(float.scalar_base()),
			_ => None,
		}
	}

	/// An integer literal as a value of the float type `float`: it adapts when the float holds it
	/// exactly. The integer zero has no sign.
	fn float_literal(
		&mut self,
		magnitude: u128,
		is_negative: bool,
		float: Type,
		span: SourceSpan,
	) -> Option<Value> {
		let sign = if is_negative && magnitude != 0 {
			"-"
		} else {
			""
		};
		let bits = u128::BITS - magnitude.leading_zeros();
		let value = magnitude as f64;
		if bits > f64::MANTISSA_DIGITS + magnitude.trailing_zeros() || float.nearest(value) != value
		{
			self.error(
				codes::FLOAT_LITERAL_DOES_NOT_FIT,
				format!(
					"A `{}` cannot represent {sign}{magnitude} exactly",
					self.type_name(float)
				),
				span,
			);
			return None;
		}
		Some(Value::float(
			if sign.is_empty() { value } else { -value },
			float,
			span,
		))
	}

	/// A float literal as the nearest value of the float type `float`, refused when that is an
	/// infinity.
	pub(crate) fn rounded_float(
		&mut self,
		value: f64,
		float: Type,
		span: SourceSpan,
	) -> Option<f64> {
		let value = float.nearest(value);
		if !value.is_finite() {
			let message = format!("This literal is too large for {}", self.describe(float));
			self.error(codes::FLOAT_LITERAL_DOES_NOT_FIT, message, span);
			return None;
		}
		Some(value)
	}

	fn rounded_literal(&mut self, value: f64, float: Type, span: SourceSpan) -> Option<Value> {
		Some(Value::float(
			self.rounded_float(value, float, span)?,
			float,
			span,
		))
	}

	/// A number literal beside a float is a value of that float: `ratio * 2` multiplies by `2.0`,
	/// `single + 1.5` adds the `Float32` nearest to `1.5`. A string literal beside a type that
	/// holds literals is a literal type, which that type may hold.
	pub fn adapted(&mut self, mut value: Value, other: Type) -> Option<Value> {
		let float = self.types.float_type(other);
		let adapted = match &value.expression.kind {
			ExpressionKind::Integer(number)
				if value.integer_literal
					&& self.types.alternative(other, Kind::Number) == Some(Type::BigInt) =>
			{
				Some(Value::big_integer(*number, value.span()))
			}
			ExpressionKind::Integer(number)
				if let Some(float) = float
					&& self.types.integer_hull(other).is_none()
					&& matches!(value.value_type(), Type::Integer(_)) =>
			{
				self.float_literal(
					number.unsigned_abs().as_u128(),
					*number < 0,
					float,
					value.span(),
				)
			}
			// An infinity or NaN is a constant (`Float.nan`), not a literal: it keeps its type.
			ExpressionKind::Float(bits)
				if let Some(float) = float
					&& value.value_type() == Type::Float
					&& f64::from_bits(*bits).is_finite() =>
			{
				self.rounded_literal(f64::from_bits(*bits), float, value.span())
			}
			ExpressionKind::String(text)
				if value.value_type() == Type::String
					&& self
						.types
						.members(&other)
						.iter()
						.any(|item| matches!(item, Type::Literal(_))) =>
			{
				value.expression.value_type = self.types.add_literal(text);
				value.interval = None;
				Some(value)
			}
			_ => Some(value),
		}?;
		let mut adapted = adapted;
		self.scalar_literal(&mut adapted, other, None);
		let value = self.tagged_literal(adapted, other);
		if !self.check_object_choice(other, value.value_type(), value.span()) {
			return None;
		}
		Some(value)
	}

	/// Preserve singleton facts at a typed boundary, while unannotated
	/// literals continue to infer Boolean and Float.
	fn scalar_literal(&self, value: &mut Value, expected: Type, body: Option<&Body>) {
		let literal = match value.value_type() {
			Type::Boolean => value.constant().map(|n| Type::BooleanLiteral(n != 0)),
			Type::Float => value.known_float(body).map(Type::float_literal),
			_ => None,
		};
		if let Some(literal) = literal
			&& self.types.members(&expected).contains(&literal)
		{
			value.expression.value_type = literal;
		}
	}

	fn template(
		&mut self,
		body: &mut Body<'tree>,
		parts: &'tree [StringPart],
		span: SourceSpan,
	) -> Option<Value> {
		let mut checked = Some(Vec::new());
		let mut effects = Effects::NONE;
		let mut length = Interval::exact(0);
		for part in parts {
			let part = match part {
				StringPart::Literal(text) => {
					length = length.concatenated(Interval::units(text));
					Some(TemplatePart::Text(text.clone()))
				}
				StringPart::Expression(index) => self.interpolated(body, *index).map(|value| {
					effects = effects.then(value.effects);
					length = length.concatenated(self.printed_length(&value));
					TemplatePart::Expression(value.expression)
				}),
			};
			match (&mut checked, part) {
				(Some(checked), Some(part)) => checked.push(part),
				_ => checked = None,
			}
			if !effects.completes {
				let expressions = checked?.into_iter().filter_map(|part| match part {
					TemplatePart::Text(_) => None,
					TemplatePart::Expression(value) => Some(value),
				});
				return Some(Value::stopped_operands(expressions, effects, span));
			}
		}
		Some(
			Value::new(ExpressionKind::Template(checked?), Type::String, span)
				.with(Some(length), effects),
		)
	}

	fn interpolated(&mut self, body: &mut Body<'tree>, index: usize) -> Option<Value> {
		let value = self.value(body, index, Wants::Operand)?;
		self.printable(&value)?;
		self.check_borrowed_input(body, &value);
		if value.value_type() == Type::Void {
			self.error(
				codes::INTERPOLATE_VOID,
				"This expression gives no value: there is nothing to write in the string",
				value.span(),
			);
			return None;
		}
		Some(value)
	}

	fn name(
		&mut self,
		body: &mut Body<'tree>,
		name: Name,
		span: SourceSpan,
		wants: Wants,
	) -> Option<Value> {
		let text = self.text(name);
		let Some(local) = body.lookup(text) else {
			if let Some(constant) = self.constant_named(text) {
				let constant = self.refined(constant?, span);
				return self.constant_value(body, &constant, span);
			}
			if self.modules.names_namespace(text) {
				self.error(
					codes::TYPE_VALUE_CONTEXT,
					"A namespace has no value. Select one of its members",
					span,
				);
				return None;
			}
			if let Some(declaration) = self.global_named(body, text) {
				return self.read_global(body, declaration, span);
			}
			if self.modules.names_sleep(text) {
				return self.sleep(span);
			}
			if text == "arguments"
				&& body.return_rule == ReturnRule::TopLevel
				&& self.modules.role() == Role::Standalone
			{
				return Some(self.program_arguments(span));
			}
			if let Some(id) = self.builtin_error(text)
				&& self.types.tagged(id).union_name.is_empty()
			{
				return self.bare_member(id, span);
			}
			if let Some(id) = self.function_named(text) {
				return self.function_value(id, span);
			} else if self.declared_type(text).is_some() {
				self.type_as_value(span);
			} else {
				self.unknown_name(body, text, span);
			}
			return None;
		};
		let is_lent = matches!(wants.value(), Wants::Type(expected) if self.lends_function(body, local, expected, span));
		if !is_lent {
			body.store_function(local);
		}
		self.local_reference(body, local, span)
	}

	/// A value of a module. The compiler only knows the `static` ones outside the functions that
	/// it runs.
	pub(crate) fn read_global(
		&mut self,
		body: &mut Body<'tree>,
		declaration: Name,
		span: SourceSpan,
	) -> Option<Value> {
		if let Some(constant) = self.static_declared(declaration) {
			return self.constant_value(body, &constant?, span);
		}
		if body.return_rule == ReturnRule::Constant {
			self.unknown_value(self.text(declaration), span);
			return None;
		}
		self.read_module(body, declaration, span)
	}

	/// A local keeps its side unless narrowing changes the type and hence the positions.
	pub fn local_value(
		&mut self,
		body: &mut Body<'tree>,
		local: LocalId,
		span: SourceSpan,
	) -> Option<Value> {
		body.mark_read(local);
		self.check_reference(body, local, span)?;
		let value_type = body.local(local)?.value_type?;
		let kind = if let Some(input) = body.view_input(&self.types, local, &[]) {
			let read = Value::new(ExpressionKind::Local(local), input, span);
			let value = self.record_store(body, read, value_type)?.expression;
			ExpressionKind::ReadView {
				local,
				value: Box::new(value),
			}
		} else {
			ExpressionKind::Local(local)
		};
		let mut value = Value::new(kind, value_type, span);
		// A name whose initializer leaves can only be read in unreachable code.
		if value_type == Type::Never {
			value.effects = Effects::effect(false, false);
		}
		let slot = if body.facts.references.contains(local) {
			let (root, fields) = self.observation_path(body, local, Vec::new());
			if fields.is_empty() {
				local
			} else {
				body.observe(root, fields, value_type, span)
					.unwrap_or(local)
			}
		} else {
			local
		};
		self.read_facts(body, slot, value)
	}

	pub fn read_facts(
		&mut self,
		body: &mut Body<'tree>,
		local: LocalId,
		mut value: Value,
	) -> Option<Value> {
		let value_type = value.value_type();
		let Some(side) = body.facts.read(local) else {
			return Some(value);
		};
		let literals = [Type::String, Type::Float, Type::Boolean];
		let mut literals = literals.into_iter();
		let (value_type, side) = (body.literal_members(side))
			.filter(|_| literals.any(|literal| self.types.accepts(value_type, literal)))
			.unwrap_or((value_type, side));
		value.expression.value_type = value_type;
		if value_type == Type::Float {
			value.origin = side.origin;
			return Some(value);
		}
		if matches!(value_type, Type::BooleanLiteral(_)) {
			value.interval = Interval::of_type(value_type);
			return Some(value);
		}
		if let Type::Enumeration(id) = value_type {
			body.facts
				.track_members(side, self.types.enumeration(id).values());
		}
		if let Type::Union(union) = value_type {
			value.discriminant = body.local(local)?.discriminant.clone();
			value.integer_payload = if let Some(ty @ Type::Enumeration(id)) =
				self.types.alternative(value_type, Kind::Number)
			{
				let payload = body.integer_side(side, Interval::of_type(ty)?);
				body.facts
					.track_members(payload, self.types.enumeration(id).values());
				Some(Box::new(payload))
			} else {
				self.types
					.integer_hull(value_type)
					.map(|integer| Box::new(body.integer_side(side, Interval::of(integer))))
			};
			let alternatives = self.types.alternatives(union);
			let possible: Vec<_> = side
				.possible_positions(&body.facts)
				.map(|position| alternatives[position])
				.collect();
			if possible.len() != alternatives.len() {
				value.expression.value_type = self.types.union(possible);
				if matches!(value.value_type(), Type::Union(_)) {
					value.narrowed_from = Some(Box::new((union, side)));
				} else if matches!(value.value_type(), Type::Integer(_)) {
					return Some(value.into_integer_value(&self.types));
				} else if matches!(
					value.value_type(),
					Type::String | Type::Float | Type::Boolean | Type::Array(_) | Type::Table(_)
				) {
					let payload = body.payload_facts(local, value.value_type(), value.span())?;
					let (members, position) = body
						.literal_members(payload)
						.unwrap_or((value.value_type(), payload));
					value.expression.value_type = members;
					value.interval = (members != Type::Float).then_some(position.interval);
					value.origin = position.origin;
				} else if matches!(value.value_type(), Type::Enumeration(_))
					&& let Some(payload) = value.integer_payload.take()
				{
					let position = side.at_position(self.position(union, value.value_type()));
					body.facts.recover_members(position, *payload);
					value.interval = Some(payload.interval);
					value.origin = payload.origin;
				}
				return Some(value);
			}
		}
		value.interval = Some(side.interval);
		value.origin = side.origin;
		Some(value)
	}
}

pub fn signed(literal: IntegerLiteral) -> Integer {
	let magnitude = Integer::from(literal.magnitude);
	if literal.is_negative {
		-magnitude
	} else {
		magnitude
	}
}
