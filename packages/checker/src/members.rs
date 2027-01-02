//! The members of the built-in types, found in one table by the type of the receiver and the
//! name: a property read without parentheses, a method called with its arguments, a constant read
//! from the name of a type (design/checker.md, section 5.26).

mod references;

use fa_parser::{Name, SourceSpan};

use crate::array_methods::Change;
use crate::callbacks::Traversal;
use crate::check::{Checker, conversion_type};
use crate::checked::{
	BitOperator, ComparisonOperator, ExpressionKind, Field, FloatFunction, Integer, IntegerBase,
	StringOperation, StringSearch, TemplatePart, Type,
};
use crate::codes;
use crate::functions::MethodCall;
use crate::integer_methods::IntegerMethod;
use crate::intervals::Interval;
use crate::iteration::place_root;
use crate::iterators::{Chain, Items};
use crate::scopes::Body;
use crate::syntax::{self, View};
use crate::values::{Value, Wants};

/// What a member reads: a value, or the type that a name of the prelude writes.
pub enum Receiver {
	Value(Box<Value>),
	Type(Type),
}

/// A safe call supplies its receiver from the branch where the value is present.
pub enum MethodTarget<'a> {
	Path(&'a [usize]),
	Value(Box<Value>, usize),
}

/// A member that a built-in type has.
enum BuiltinMember {
	FlagNames,
	Parse,
	/// `items.length` or the storage observation `items.capacity`
	Length,
	/// `ratio.round()`: a method without argument.
	Method(FloatFunction),
	/// `Integer.round(value)` and the other rounding conversions.
	Rounded(FloatFunction),
	/// `Int8.maxValue`, `Float.nan`: a constant of the receiver's type.
	Integer(Integer),
	Float(f64),
	/// A method whose direct call takes a specialised path.
	Operation,
}

const FLOAT_METHODS: [(&str, FloatFunction); 8] = [
	("floor", FloatFunction::Floor),
	("ceil", FloatFunction::Ceiling),
	("truncate", FloatFunction::Truncate),
	("round", FloatFunction::Round),
	("sqrt", FloatFunction::SquareRoot),
	("abs", FloatFunction::Absolute),
	("isNaN", FloatFunction::IsNan),
	("isFinite", FloatFunction::IsFinite),
];

/// The constants of the float types: their name, then their value in `Float` and in `Float32`.
/// `epsilon` is the gap between 1 and the next value.
const FLOAT_CONSTANTS: [(&str, f64, f32); 4] = [
	("maxValue", f64::MAX, f32::MAX),
	("infinity", f64::INFINITY, f32::INFINITY),
	("nan", f64::NAN, f32::NAN),
	("epsilon", f64::EPSILON, f32::EPSILON),
];

impl<'tree> Checker<'tree> {
	/// The number type that a name of the prelude writes, as in `Float.nan`, unless a local hides
	/// it.
	pub fn builtin_type(&self, body: &Body, index: usize) -> Option<Type> {
		let View::Name(name) = syntax::view(self.tree, index) else {
			return None;
		};
		let text = self.text(name);
		if !self.sees_prelude(body, text) {
			return None;
		}
		match text {
			"String" => Some(Type::String),
			"Boolean" => Some(Type::Boolean),
			_ => conversion_type(text, self.target),
		}
	}

	/// A constant expression can read only a named property of a prelude type.
	pub fn integer_property(
		&self,
		receiver: usize,
		field: usize,
	) -> Option<(IntegerBase, Integer)> {
		let View::Name(name) = syntax::view(self.tree, receiver) else {
			return None;
		};
		let View::Name(field) = syntax::view(self.tree, field) else {
			return None;
		};
		if self.modules.has_binding(self.text(name)) {
			return None;
		}
		let ty = conversion_type(self.text(name), self.target)?;
		let Type::Integer(integer) = ty else {
			return None;
		};
		let BuiltinMember::Integer(value) = member_of(ty, true, self.text(field))? else {
			return None;
		};
		Some((integer.base, value))
	}

	/// A contract can use the same integer constants as executable code.
	pub fn integer_constant(&self, body: &Body, index: usize, name: &str) -> bool {
		self.builtin_type(body, index).is_some_and(|receiver| {
			matches!(
				member_of(receiver, true, name),
				Some(BuiltinMember::Integer(_))
			)
		})
	}

	/// The receiver and the name of a callee `receiver.name` other than `console.log`.
	pub fn method(&self, body: &Body, callee: usize) -> Option<&'tree [usize]> {
		let View::Access(operands) = syntax::view(self.tree, callee) else {
			return None;
		};
		match syntax::view(self.tree, operands[0]) {
			View::Name(name)
				if self.text(name) == "console" && self.sees_prelude(body, "console") =>
			{
				None
			}
			_ => Some(operands),
		}
	}

	/// Select the method on the declared receiver before accessing a union member's data.
	pub fn method_call(
		&mut self,
		body: &mut Body<'tree>,
		target: MethodTarget<'_>,
		explicit: &[usize],
		arguments: &[usize],
		wants: Wants,
		span: SourceSpan,
	) -> Option<Value> {
		let (member, receiver, evaluated) = match target {
			MethodTarget::Path(operands) => {
				let (&member, path) = operands.split_last()?;
				(member, path, None)
			}
			MethodTarget::Value(value, member) => (member, &[][..], Some(value)),
		};
		if let &[first] = receiver
			&& let View::Name(qualifier) = syntax::view(self.tree, first)
			&& self.text(qualifier) == "Math"
			&& self.sees_prelude(body, "Math")
			&& let View::Name(name) = syntax::view(self.tree, member)
		{
			return self.math(body, self.text(name), arguments, span);
		}
		if let &[first] = receiver
			&& let View::Name(qualifier) = syntax::view(self.tree, first)
			&& self.text(qualifier) == "Task"
			&& self.sees_prelude(body, "Task")
			&& let View::Name(name) = syntax::view(self.tree, member)
		{
			return self.task_function(body, name, arguments, span);
		}
		let is_read = self.reads_chain.take() == Some(span);
		let receiver = match (evaluated, receiver) {
			(Some(value), _) => Some(Receiver::Value(value)),
			(None, &[first]) => {
				let read = |checker: &mut Self| checker.receiver(body, receiver, span);
				match self.chain_or(first, read) {
					Ok(chain) => {
						let given = (explicit, arguments);
						return self.chain_method(body, chain, member, given, is_read, span);
					}
					Err(receiver) => receiver,
				}
			}
			(None, _) => self.receiver(body, receiver, span),
		};
		let held = match &receiver {
			Some(Receiver::Value(value)) if value.side.is_none() => Some(value.expression.clone()),
			_ => None,
		};
		self.after_arguments(body, &held, |checker, body| {
			let call = MethodCall {
				explicit,
				arguments,
				is_read,
				wants,
				span,
			};
			checker.receiver_call(body, receiver, member, call)
		})
	}

	pub(crate) fn no_generic_arguments(
		&mut self,
		explicit: &[usize],
		span: SourceSpan,
	) -> Option<()> {
		if explicit.is_empty() {
			return Some(());
		}
		let message = "This method takes no generic arguments";
		self.error(codes::GENERIC_ARITY, message, span);
		None
	}

	fn receiver_call(
		&mut self,
		body: &mut Body<'tree>,
		receiver: Option<Receiver>,
		member: usize,
		call: MethodCall,
	) -> Option<Value> {
		let MethodCall {
			explicit,
			arguments,
			is_read,
			wants,
			span,
		} = call;
		body.selecting(|body, _| {
			let member = syntax::view(self.tree, member);
			if let (Some(Receiver::Value(value)), View::Name(name)) = (&receiver, &member) {
				if !value.effects.completes {
					return Some(value.as_ref().clone().at(span));
				}
				self.check_borrowed_input(body, value);
				if value.side.is_some() {
					self.no_generic_arguments(explicit, span)?;
					if self.text(*name) == "values" {
						self.argument_count("values", span, arguments, std::iter::empty())?;
						self.give_chain(Chain::linked(value.as_ref().clone()), is_read, span);
						return None;
					}
					let value = value.as_ref().clone();
					return self.side_method(body, value, *name, arguments, span);
				}
				if let Some(method) = self.value_method(value.value_type(), self.text(*name)) {
					if self.types.is_worker(value.value_type()) {
						return self.action_call(body, value, *name, call);
					}
					let function = method.function(self, body, call)?;
					return self.user_call(
						body,
						function,
						Some(method.receiver(value.as_ref().clone())),
						arguments,
						span,
					);
				}
				let ty = value.value_type();
				if let Some(function) = self.pointer_method(ty, self.text(*name)) {
					self.no_generic_arguments(explicit, span)?;
					let receiver = Some(value.as_ref().clone());
					return self.user_call(body, function, receiver, arguments, span);
				}
				if matches!(ty, Type::Union(_))
					&& !ty.may_be_none()
					&& self
						.types
						.members(&ty)
						.iter()
						.any(|&item| self.value_method(item, self.text(*name)).is_some())
				{
					let count = self.types.members(&ty).len();
					return self.nested(span, count, |checker| {
						checker.common_call(body, value.as_ref().clone(), *name, call)
					});
				}
				self.no_generic_arguments(explicit, span)?;
				if ty.may_be_none()
					&& (Change::named(self.text(*name)).is_some()
						|| matches!(self.text(*name), "deleteWhere" | "add" | "getOrInsert"))
					&& let Some(local) = place_root(&value.expression)
				{
					self.check_designation(body, local, value.span())?;
				}
				if self.text(*name) == "toString" {
					let value = value.as_ref().clone();
					self.arguments(body, arguments, &[], None);
					self.argument_count("toString", span, arguments, std::iter::empty())?;
					self.printable(&value)?;
					if value.value_type() == Type::Void {
						self.error(
							codes::INTERPOLATE_VOID,
							"This expression gives no value to print",
							value.span(),
						);
						return None;
					}
					let length = self.printed_length(&value);
					let kind =
						ExpressionKind::Template(vec![TemplatePart::Expression(value.expression)]);
					return Some(
						Value::new(kind, Type::String, span).with(Some(length), value.effects),
					);
				}
			}
			let receiver = receiver.and_then(|receiver| match receiver {
				Receiver::Value(value) => {
					let value = self.present(*value, ".")?;
					Some(Receiver::Value(Box::new(self.object_data(value))))
				}
				_ => Some(receiver),
			});
			if let (Some(Receiver::Type(ty)), View::Name(name)) = (&receiver, &member)
				&& matches!(
					member_of(*ty, true, self.text(*name)),
					Some(BuiltinMember::Parse)
				) {
				return self.parse_text(body, *ty, arguments, span);
			}
			if let (Some(Receiver::Type(ty @ Type::Integer(integer))), View::Name(name)) =
				(&receiver, &member)
				&& let Some(BuiltinMember::Rounded(function)) =
					member_of(*ty, true, self.text(*name))
			{
				let operation = format!("{}.{}", self.type_name(*ty), self.text(*name));
				let argument = self.single_argument(&operation, span, arguments, "value")?;
				let value = self.value(body, argument, Wants::Operand)?;
				if !value.effects.completes {
					return Some(value.at(span));
				}
				return self.rounded_integer(body, *integer, function, value, &operation, span);
			}
			if let (Some(Receiver::Type(ty)), View::Name(name)) = (&receiver, &member)
				&& let Some(method) = references::Method::named(*ty, self.text(*name))
			{
				let function = self.method_reference(*ty, method, self.text(*name), span)?;
				return self.indirect_call(body, function, arguments, span);
			}
			if let (Some(Receiver::Value(value)), View::Name(name)) = (&receiver, &member) {
				if matches!(value.value_type(), Type::Task(_)) {
					return self.task_method(body, value.as_ref().clone(), *name, arguments, span);
				}
				if value.value_type() == Type::Subscription {
					let subscription = value.as_ref().clone();
					return self.subscription_method(body, subscription, *name, arguments, span);
				}
				match (value.value_type(), self.text(*name)) {
					(Type::Object(id), field)
						if let Some((position, _)) = Field::find(self.types.fields(id), field) =>
					{
						self.field_access(value.value_type(), *name)?;
						let field_span = SourceSpan::new(value.span().start, name.span().end);
						let function =
							self.field_at(value.as_ref().clone(), id, position, field_span);
						let function = self.read_property(body, function)?;
						return self.indirect_call(body, function, arguments, span);
					}
					(number, "clamp")
						if number.is_float() || matches!(number, Type::Integer(_)) =>
					{
						return self.clamp(body, value.as_ref().clone(), arguments, span);
					}
					(Type::Integer(_), name) if let Some(method) = IntegerMethod::named(name) => {
						return self.integer_method(
							body,
							value.as_ref().clone(),
							method,
							arguments,
							span,
						);
					}
					(Type::Integer(_), name) if let Some(operator) = BitOperator::named(name) => {
						return self.bits(
							body,
							value.as_ref().clone(),
							operator,
							name,
							arguments,
							span,
						);
					}
					(Type::BigInt | Type::Integer(_), "abs") => {
						self.argument_count("abs", span, arguments, std::iter::empty())?;
						return self.integer_absolute(body, value.as_ref().clone(), span);
					}
					(Type::Array(id), name) if id.is_pool() && !is_pool_method(name) => {}
					(Type::Array(id), "add") if id.is_pool() => {
						return self.pool_add(body, value.as_ref().clone(), arguments, span, wants);
					}
					(Type::Array(_) | Type::Table(_) | Type::String, "isEmpty") => {
						self.argument_count("isEmpty", span, arguments, std::iter::empty())?;
						let length = self.length(value.as_ref().clone(), span);
						let zero =
							Value::integer(Integer::ZERO, Type::Integer(self.integer()), span);
						return self.compared(
							vec![length, zero],
							&[ComparisonOperator::Equal],
							span,
						);
					}
					(Type::String, "toUtf8") => {
						self.argument_count("toUtf8", span, arguments, std::iter::empty())?;
						return Some(self.encode_utf8(value.as_ref().clone(), span));
					}
					(Type::Array(id), "toArray") if id.is_bytes() => {
						self.argument_count("toArray", span, arguments, std::iter::empty())?;
						return Some(self.bytes_to_array(value.as_ref().clone(), span));
					}
					(ty @ (Type::Array(_) | Type::Table(_)), "find")
						if !matches!(ty, Type::Table(id) if id.is_map())
							&& (wants == Wants::Reference
								|| !self.loaded(self.types.collection_item(ty)?)) =>
					{
						return self.find_item(body, value.as_ref().clone(), arguments, span);
					}
					(Type::Table(id), name)
						if matches!(name, "reserve" | "delete" | "take" | "clear")
							|| (id.is_map() && matches!(name, "get" | "getOrInsert"))
							|| (!id.is_map() && name == "add") =>
					{
						return self.table_method(
							body,
							value.as_ref().clone(),
							(
								name,
								wants == Wants::Reference
									|| (name == "get" || place_root(&value.expression).is_some())
										&& self
											.types
											.map_pair(id)
											.is_some_and(|(_, item)| !self.loaded(item)),
							),
							arguments,
							span,
						);
					}
					(Type::Table(id), "includes") => {
						let argument = self.single_argument("includes", span, arguments, "key")?;
						let key =
							self.value(body, argument, Wants::Type(self.types.table_key(id)))?;
						return self.table_membership(
							body,
							value.as_ref().clone(),
							key,
							false,
							span,
						);
					}
					(Type::Array(id), "get")
						if wants == Wants::Reference || !self.loaded(self.types.item_type(id)) =>
					{
						return self.array_lookup(
							body,
							value.as_ref().clone(),
							id,
							arguments,
							span,
						);
					}
					(Type::Array(id), "get") => {
						return self.array_get(body, value.as_ref().clone(), id, arguments, span);
					}
					(Type::Array(id), _) if id.is_bytes() => {}
					(
						Type::Array(id),
						name @ ("insert" | "pop" | "take" | "delete" | "clear" | "deleteWhere"
						| "sortInPlace" | "reverseInPlace"),
					) if id.only_grows() => {
						self.error(
							codes::GROWING_CHANGE,
							format!(
								"A growing collection cannot remove or move items: only `{}` has `{name}`",
								id.storage.name().trim_start_matches("Growing")
							),
							span,
						);
						return None;
					}
					(Type::Array(id), name @ ("delete" | "take")) if id.is_pool() => {
						return self.pool_remove(
							body,
							value.as_ref().clone(),
							name,
							arguments,
							span,
						);
					}
					(collection @ (Type::Array(_) | Type::Table(_)), name)
						if let Some(items) = Items::named(collection, name) =>
					{
						self.argument_count(name, span, arguments, std::iter::empty())?;
						self.give_chain(Chain::over(value.as_ref().clone(), items), is_read, span);
						return None;
					}
					(Type::Array(_) | Type::Table(_), "deleteWhere") => {
						return self.delete_where(body, value.as_ref().clone(), arguments, span);
					}
					(Type::Array(_) | Type::Table(_), name)
						if let Some(method) = Traversal::named(value.value_type(), name) =>
					{
						return self.traverse_collection(
							body,
							Chain::entries(value.as_ref().clone()),
							method,
							arguments,
							span,
						);
					}
					(Type::Array(_), "sort") if !arguments.is_empty() => {
						let argument =
							self.single_argument(self.text(*name), span, arguments, "order")?;
						return self.sorted_by(body, value.as_ref().clone(), argument, span);
					}
					(Type::Array(id), name @ ("sort" | "reverse")) => {
						self.argument_count(name, span, arguments, std::iter::empty())?;
						let method = if name == "sort" {
							Change::Sort
						} else {
							Change::Reverse
						};
						return self.ordered_copy(body, value.as_ref().clone(), id, method, span);
					}
					(
						Type::Table(id),
						name @ ("union" | "intersection" | "difference" | "isSubsetOf"),
					) if !id.is_map() => {
						let argument = self.single_argument(name, span, arguments, "other")?;
						return self.set_operation(
							body,
							value.as_ref().clone(),
							name,
							argument,
							span,
						);
					}
					(Type::Table(id), "sum") if !id.is_map() => {
						self.argument_count("sum", span, arguments, std::iter::empty())?;
						return self.collection_sum(body, value.as_ref().clone(), span);
					}
					(Type::Array(_), "sum") => {
						self.argument_count("sum", span, arguments, std::iter::empty())?;
						return self.collection_sum(body, value.as_ref().clone(), span);
					}
					(Type::Array(id), name @ ("includes" | "indexOf")) => {
						let argument = self.single_argument(name, span, arguments, "item")?;
						return self.search_array(
							body,
							value.as_ref().clone(),
							id,
							argument,
							name,
							span,
						);
					}
					(Type::Array(_) | Type::String, name)
						if let Some(method) = Change::named(name)
							&& (method == Change::Reserve
								|| matches!(value.value_type(), Type::Array(_))) =>
					{
						return self.change_array(
							body,
							value.as_ref().clone(),
							(method, name),
							arguments,
							span,
						);
					}
					(receiver, name)
						if let Some(operation) = StringOperation::named(receiver, name) =>
					{
						return self.transform_string(
							body,
							value.as_ref().clone(),
							operation,
							name,
							arguments,
							span,
						);
					}
					(Type::String, name) if let Some(operation) = StringSearch::named(name) => {
						let argument = self.single_argument(name, span, arguments, "search")?;
						let argument = self.value(body, argument, Wants::Type(Type::String))?;
						return self.search_string(
							value.as_ref().clone(),
							argument,
							operation,
							span,
						);
					}
					(Type::String, name @ ("get" | "codeUnitAt")) => {
						let argument = self.single_argument(name, span, arguments, "index")?;
						let operation = (name != "get").then_some(name);
						let argument =
							self.value(body, argument, Wants::Type(Type::Integer(self.integer())))?;
						return self.string_item(
							body,
							value.as_ref().clone(),
							argument,
							operation,
							span,
						);
					}
					_ => {}
				}
			}
			// The arguments are checked for their own errors, even when the method is refused. A
			// method that is not known could take a spread.
			let Some(receiver) = receiver else {
				let given = |&argument| syntax::spread(self.tree, argument).unwrap_or(argument);
				let given: Vec<_> = arguments.iter().map(given).collect();
				self.arguments(body, &given, &[], None);
				return None;
			};
			self.arguments(body, arguments, &[], None);
			match (receiver, member) {
				(receiver, View::Name(name)) => {
					self.builtin_member(receiver, name, Some(arguments), span)
				}
				_ => {
					self.error(codes::UNKNOWN_MEMBER, "Expected the name of a method", span);
					None
				}
			}
		})
	}

	/// The receiver of a method, evaluated once before any written argument.
	fn receiver(
		&mut self,
		body: &mut Body<'tree>,
		operands: &[usize],
		span: SourceSpan,
	) -> Option<Receiver> {
		if let &[first] = operands {
			if let Some(value_type) = self.builtin_type(body, first) {
				return Some(Receiver::Type(value_type));
			}
			self.reads_side = Some(self.span(first));
		}
		let end = self.span(*operands.last()?).end;
		let value = self.access(body, operands, SourceSpan::new(span.start, end))?;
		Some(Receiver::Value(Box::new(value)))
	}

	/// The member `name` of the receiver, read without parentheses when `arguments` is `None`.
	pub fn builtin_member(
		&mut self,
		receiver: Receiver,
		name: Name,
		arguments: Option<&[usize]>,
		span: SourceSpan,
	) -> Option<Value> {
		let text = self.text(name);
		let (receiver_type, of_type) = match &receiver {
			Receiver::Value(value) => (value.value_type(), false),
			Receiver::Type(value_type) => (*value_type, true),
		};
		if of_type
			&& arguments.is_none()
			&& let Some(reference) = references::Method::named(receiver_type, text)
		{
			return self.method_reference(receiver_type, reference, text, span);
		}
		let Some(member) = member_of(receiver_type, of_type, text) else {
			if let (Receiver::Value(value), None) = (&receiver, arguments)
				&& let Some(field) = self.shown_field(receiver_type, text)
			{
				return self.shown(value, field, span);
			}
			if self.unconstrained_operation(receiver_type, text, name.span()) {
				return None;
			}
			let owner = match of_type {
				true => format!("`{}`", self.type_name(receiver_type)),
				false => self.describe(receiver_type),
			};
			let message = match receiver_type {
				Type::Cell(id) if Field::find(self.types.fields(id), text).is_some() => {
					self.closed_contents(receiver_type)
				}
				_ => format!("{owner} has no member `{text}`"),
			};
			self.error(codes::UNKNOWN_MEMBER, message, name.span());
			return None;
		};
		let value = match (member, receiver, arguments) {
			(BuiltinMember::Operation, _, Some(_)) => {
				self.error(
					codes::UNKNOWN_MEMBER,
					format!(
						"{} has no method named {}",
						self.describe(receiver_type),
						text
					),
					name.span(),
				);
				return None;
			}
			(
				BuiltinMember::Method(_)
				| BuiltinMember::Operation
				| BuiltinMember::FlagNames
				| BuiltinMember::Rounded(_)
				| BuiltinMember::Parse,
				_,
				None,
			) => {
				self.error(
					codes::UNKNOWN_MEMBER,
					format!("Call `{text}` on the instance or wrap the call in a lambda"),
					span,
				);
				return None;
			}
			(
				BuiltinMember::Length | BuiltinMember::Integer(_) | BuiltinMember::Float(_),
				_,
				Some(_),
			) => {
				let message = format!("`{text}` is not a method: write it without parentheses");
				self.error(codes::NOT_CALLABLE, message, span);
				return None;
			}
			(BuiltinMember::FlagNames, Receiver::Value(operand), Some(arguments)) => {
				self.argument_count(text, span, arguments, std::iter::empty())?;
				let kind = ExpressionKind::FlagNames(Box::new(operand.expression));
				Value::new(kind, self.types.array(Type::String), span).with(None, operand.effects)
			}
			(BuiltinMember::Method(function), Receiver::Value(operand), Some(arguments)) => {
				self.argument_count(text, span, arguments, std::iter::empty())?;
				operand.float_method(function, span)
			}
			(BuiltinMember::Length, Receiver::Value(array), None) if text == "capacity" => {
				if let Type::Array(id) = receiver_type
					&& let Some(capacity) = id.capacity()
				{
					let kind = ExpressionKind::Capacity(Box::new(array.expression), capacity);
					return Some(
						Value::new(kind, Type::Integer(self.integer()), span)
							.with(Some(Interval::exact(capacity)), array.effects),
					);
				}
				// Both engines observe the length. Portable facts only guarantee
				// nonnegative capacity and room for the initialized items.
				let mut value = self.length(*array, span);
				value.origin = None;
				value.expression.value_type = self.count_type();
				value.interval.as_mut()?.maximum = self.integer().maximum;
				value
			}
			(BuiltinMember::Length, Receiver::Value(array), None) => self.length(*array, span),
			(BuiltinMember::Integer(value), ..) => Value::integer(value, receiver_type, span),
			(BuiltinMember::Float(value), ..) => Value::float(value, receiver_type, span),
			_ => unreachable!("a method and a property have a value as receiver"),
		};
		Some(value)
	}
}

/// Direct calls take the specialised paths above. Without parentheses, recognise
/// a method before diagnosing an unknown field.
fn method_name(receiver: Type, name: &str) -> bool {
	if StringOperation::named(receiver, name).is_some() {
		return true;
	}
	match receiver {
		Type::String => {
			StringSearch::named(name).is_some()
				|| matches!(
					name,
					"get" | "isEmpty" | "reserve" | "codeUnitAt" | "toUtf8"
				)
		}
		Type::Array(id) if id.is_pool() => is_pool_method(name),
		Type::Array(_) => {
			Traversal::named(receiver, name).is_some()
				|| Change::named(name).is_some()
				|| matches!(
					name,
					"get" | "includes" | "indexOf" | "isEmpty" | "sort" | "reverse" | "sum"
				)
		}
		Type::Integer(_) => {
			IntegerMethod::named(name).is_some() || BitOperator::named(name).is_some()
		}
		Type::BigInt => name == "abs",
		_ => false,
	}
}

/// The elements of a pool have no positions: it lacks the methods that take or give one.
fn is_pool_method(name: &str) -> bool {
	matches!(
		name,
		"add"
			| "delete"
			| "take"
			| "deleteWhere"
			| "clear"
			| "reserve"
			| "find"
			| "includes"
			| "isEmpty"
			| "map"
			| "filter"
			| "reduce"
			| "some"
			| "every"
			| "sum"
			| "keyedBy"
			| "values"
	)
}

/// The table of the built-in members: the member `name` of a value of the type `receiver`, or of
/// that type itself when `of_type`; `None` when the type does not have it.
fn member_of(receiver: Type, of_type: bool, name: &str) -> Option<BuiltinMember> {
	Some(match (receiver, of_type) {
		(_, false) if name == "toString" => BuiltinMember::Operation,
		(collection @ (Type::Array(_) | Type::Table(_)), false)
			if !matches!(collection, Type::Array(id) if id.is_bytes())
				&& (name == "capacity" || collection.has_count(name)) =>
		{
			BuiltinMember::Length
		}
		(Type::Array(id), false) if id.is_bytes() => match name {
			"length" => BuiltinMember::Length,
			"get" | "isEmpty" | "toArray" => BuiltinMember::Operation,
			_ => return None,
		},
		(Type::String, false) if matches!(name, "length" | "capacity") => BuiltinMember::Length,
		(Type::Fields(_), false) => match name {
			"toStringArray" => BuiltinMember::FlagNames,
			_ => return None,
		},
		(Type::Percentage, false) => match name {
			"abs" => BuiltinMember::Method(FloatFunction::Absolute),
			_ => return None,
		},
		(float, false) if float.is_float() => match name {
			"clamp" => BuiltinMember::Operation,
			_ => {
				let (_, function) = FLOAT_METHODS.iter().find(|(method, _)| *method == name)?;
				BuiltinMember::Method(*function)
			}
		},
		(Type::Integer(_), false) if matches!(name, "abs" | "clamp") => BuiltinMember::Operation,
		(Type::Object(_) | Type::Tagged(_) | Type::Enumeration(_), false) => return None,
		(_, false) if method_name(receiver, name) => BuiltinMember::Operation,
		(Type::BigInt | Type::Integer(_) | Type::Float | Type::Float32, true)
			if name == "parse" =>
		{
			BuiltinMember::Parse
		}
		(float @ (Type::Float | Type::Float32), true) => {
			let &(_, double, single) = FLOAT_CONSTANTS
				.iter()
				.find(|(constant, ..)| *constant == name)?;
			BuiltinMember::Float(match float {
				Type::Float32 => single.into(),
				_ => double,
			})
		}
		(Type::Integer(integer), true) => match name {
			"minValue" => BuiltinMember::Integer(integer.minimum),
			"maxValue" => BuiltinMember::Integer(integer.maximum),
			"jsMaxSafeInteger" if integer.base == IntegerBase::Integer => {
				BuiltinMember::Integer(((1_i64 << 53) - 1).into())
			}
			"round" => BuiltinMember::Rounded(FloatFunction::Round),
			"floor" => BuiltinMember::Rounded(FloatFunction::Floor),
			"ceil" => BuiltinMember::Rounded(FloatFunction::Ceiling),
			"truncate" => BuiltinMember::Rounded(FloatFunction::Truncate),
			_ => return None,
		},
		_ => return None,
	})
}
