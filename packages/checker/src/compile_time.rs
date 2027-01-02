//! What the compiler computes: `static` values, calls with `@`, `@if` and `@for`. The check asks
//! for a value that only a run gives, and starts again with the answer:
//! `design/compile-time.md` gives the rules.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::Arc;

use fa_parser::{Name, SourceSpan};
use rustc_hash::FxHashMap;

use crate::check::{Checker, checked_body};
use crate::checked::{
	self, Block, Callee, ComparisonOperator, Expression, ExpressionKind, FunctionId, IntegerBase,
	Type, Visit,
};
use crate::codes;
use crate::constants::ConstantError;
use crate::identity::identity;
use crate::intervals::Interval;
use crate::scopes::{Body, Cover, OffsetRule, ReturnRule};
use crate::startup::Initializer;
use crate::syntax::{self, View};
use crate::values::{Effects, Value, Wants};

mod asked;
mod constant;
mod operations;
mod reconstruction;
mod reflection;
mod turns;

pub use asked::{Asked, Read};
pub(crate) use constant::Constant;
pub use constant::{Data, MAXIMUM_NESTING, MAXIMUM_VALUES, too_large};

/// The values that the driver computed, by the identity of what the check asked.
pub type Answers = HashMap<u64, Answer>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
	Value(Data),
	/// The code of the error, and what happened.
	Failure(&'static str, String),
}

#[derive(Default)]
pub(crate) struct CompileTime<'tree> {
	/// The `static` declarations, by scope and name.
	statics: FxHashMap<(usize, Name), Static>,
	/// Those that the check is reading, the outermost first.
	reading: Vec<Name>,
	/// Each value read so far, or nothing after an error or a question.
	values: FxHashMap<u64, Known>,
	/// What each `@if` around declarations keeps, then what it drops.
	branches: FxHashMap<usize, [Option<usize>; 2]>,
	/// The storage of the constants that are not written again at each use, by the code that names
	/// them: a test of one says nothing of another.
	shared: FxHashMap<&'tree str, Vec<(Rc<Constant>, Initializer)>>,
	/// What the `@if` around the code say of the constants, the outermost first.
	refined: Vec<Refined<'tree>>,
	pub(crate) answers: Arc<Answers>,
	questions: Vec<Question>,
	/// The types built from schemas, by the identities of the declaration and of the schema.
	rebuilt: FxHashMap<u64, Type>,
	/// What to read, by the identity of its answer.
	reads: Vec<(u64, Read)>,
	/// How many times the code read a constant.
	pub(crate) read: usize,
	/// The call with `@` whose own expression is about to be checked.
	open: Option<usize>,
	/// The constant expression that needs a run of the compiler.
	pub(crate) unfolded: Option<usize>,
	/// How many turns of `@for` the program has.
	turns: usize,
	/// How many types the schema in progress describes.
	described: usize,
	/// Whether an error already says that something is too large.
	is_too_large: bool,
	/// Whether the program asks the compiler to run something.
	pub(crate) is_used: bool,
}

/// A constant that has a narrower type in the branch of an `@if`.
struct Refined<'tree> {
	branch: SourceSpan,
	text: &'tree str,
	from: Rc<Constant>,
	to: Rc<Constant>,
}

/// A constant, or nothing after an error or a question.
type Known = Option<Rc<Constant>>;

#[derive(Clone)]
struct Static {
	index: usize,
	state: State,
	/// Whether some code names it.
	is_read: bool,
}

#[derive(Clone)]
enum State {
	Pending,
	Reading,
	Read(Known),
}

/// A value to compute: what this function gives.
struct Question {
	key: u64,
	function: FunctionId,
	span: SourceSpan,
}

impl<'tree> Checker<'tree> {
	pub(crate) fn declare_static(&mut self, scope: usize, name: Name, index: usize) {
		self.compile_time.is_used = true;
		let declaration = Static {
			index,
			state: State::Pending,
			is_read: false,
		};
		(self.compile_time.statics)
			.entry((scope, name))
			.or_insert(declaration);
	}

	/// Reads every `static` value of these scopes, even those that nothing uses.
	pub(crate) fn check_statics(&mut self, is_there: impl Fn(&Self, usize) -> bool) {
		let mut names: Vec<_> = self.compile_time.statics.keys().copied().collect();
		names.retain(|&(scope, _)| is_there(self, scope));
		names.sort_by_key(|(scope, name)| (name.start, *scope));
		for (scope, name) in names {
			self.static_value(scope, name);
		}
	}

	/// Reads a `static` value of a body where it stands: it can inspect the type of the values that
	/// its block declares above it.
	pub(crate) fn static_reached(&mut self, body: &mut Body<'tree>, index: usize) {
		let View::Static { name, .. } = syntax::view(self.tree, index) else {
			return;
		};
		let scope = self.modules.current;
		let types = self.read_reflected(body, index);
		let mut is_new = false;
		for text in self.inspected(index) {
			let local = body.lookup(text).and_then(|local| body.local(local));
			let ty = local.and_then(|local| local.value_type);
			is_new |= self.modules.declare_local(text, ty);
		}
		if is_new {
			self.modules.change_turn(&types);
			for ((_, _), declared) in (self.compile_time.statics.iter_mut())
				.filter(|((declared, other), _)| *declared == scope && other.start >= name.start)
			{
				declared.state = State::Pending;
			}
		}
		self.static_value(scope, name);
	}

	/// The constant that this name reads here: a `static` value, a generic argument or the variable
	/// of an `@for`.
	pub(crate) fn constant_named(&mut self, text: &str) -> Option<Known> {
		if let Some(bound) = self.bound_constant(text) {
			return Some(Some(bound));
		}
		if self.compile_time.statics.is_empty() {
			return None;
		}
		self.static_declared(self.modules.lookup(text)?)
	}

	/// The storage of the constant that a name gives, once some code uses it.
	pub(crate) fn storage_named(&self, text: &str) -> Option<Initializer> {
		let constant = self.bound_constant(text).or_else(|| {
			let name = self.modules.lookup(text)?;
			let declared = &(self.modules.scope_of(name), name);
			match &self.compile_time.statics.get(declared)?.state {
				State::Read(constant) => constant.clone(),
				_ => None,
			}
		});
		self.storage(text, &constant?)
	}

	fn storage(&self, text: &str, constant: &Rc<Constant>) -> Option<Initializer> {
		let mut shared = self.compile_time.shared.get(text)?.iter().rev();
		let is_it = |known: &Rc<Constant>| Rc::ptr_eq(known, constant) || known == constant;
		let (_, init) = shared.find(|(known, _)| is_it(known))?;
		Some(*init)
	}

	pub(crate) fn static_declared(&mut self, name: Name) -> Option<Known> {
		let scope = self.modules.scope_of(name);
		let declaration = self.compile_time.statics.get_mut(&(scope, name))?;
		declaration.is_read = true;
		Some(self.static_value(scope, name))
	}

	/// The constants of the blocks that no code names. Each turn and each instance has its own.
	pub(crate) fn report_unused_constants(&mut self) {
		let mut found = BTreeMap::new();
		for (&(scope, name), declaration) in &self.compile_time.statics {
			let is_free = self.text(name).starts_with('_') || !self.modules.is_block(scope);
			let is_read = found
				.entry((name.start, name.end))
				.or_insert((name, is_free));
			is_read.1 |= declaration.is_read;
		}
		for (name, _) in found.into_values().filter(|(_, is_read)| !is_read) {
			let name_text = self.text(name);
			let message =
				format!("`{name_text}` is never used: remove it, or start its name with `_`");
			self.warning(codes::UNUSED_VALUE, message, name.span());
		}
	}

	/// The constant at the end of a path, like `settings.port`.
	pub(crate) fn constant_path(&mut self, body: Option<&Body>, index: usize) -> Option<Known> {
		match syntax::view(self.tree, index) {
			View::Name(name) => {
				let text = self.text(name);
				(body.is_none_or(|body| body.lookup(text).is_none()))
					.then(|| self.constant_named(text))?
					.map(|constant| Some(self.refined(constant?, name.span())))
			}
			View::Access(operands) => self.constant_field(body, operands),
			_ => None,
		}
	}

	/// The text of a constant used as a key.
	pub(crate) fn constant_key_of(&mut self, body: &Body, index: usize) -> Option<Option<String>> {
		let Some(constant) = self.constant_path(Some(body), index)? else {
			return Some(None);
		};
		match &constant.data {
			Data::String(text) => Some(Some(text.clone())),
			_ => None,
		}
	}

	/// `value[key]`, where the key is a path of fields like `nested.name`.
	pub(crate) fn field_named(
		&mut self,
		body: &mut Body<'tree>,
		value: Value,
		key: &str,
		index: usize,
		span: SourceSpan,
	) -> Option<Value> {
		key.split('.').try_fold(value, |value, name| {
			let field = match value.value_type() {
				Type::Object(id) => {
					let fields = self.types.fields(id);
					let position = fields.iter().position(|field| field.name == name);
					position
						.filter(|_| !name.starts_with('#'))
						.map(|field| (id, field))
				}
				_ => None,
			};
			let Some((id, field)) = field else {
				let message = format!("{} has no field `{key}`", self.describe(value.value_type()));
				self.error(codes::UNKNOWN_MEMBER, message, self.span(index));
				return None;
			};
			let value = self.field_at(value, id, field, span);
			self.observed_field(body, value)
		})
	}

	pub(crate) fn constant_field(
		&mut self,
		body: Option<&Body>,
		operands: &[usize],
	) -> Option<Known> {
		// The code of a body asks for the file that it names when it finds nothing here.
		let path = match body.is_some() && self.compile_time.statics.is_empty() {
			true => None,
			false => self.static_path(body, operands),
		};
		let (found, read) = match path {
			Some((name, read)) => (self.static_declared(name)?, read),
			None => (self.constant_path(body, operands[0])?, 1),
		};
		let Some(mut found) = found else {
			return Some(None);
		};
		let start = self.span(operands[0]).start;
		for &field in &operands[read..] {
			let name = self.text(syntax::identifier(self.tree, field)?);
			if !self.sees_field(found.ty, name) {
				return None;
			}
			let value = Rc::new(found.field(&self.types, name)?);
			found = self.refined(value, SourceSpan::new(start, self.span(field).end));
		}
		Some(Some(found))
	}

	/// The constant that this code names, with the type that the `@if` around it leave.
	pub(crate) fn refined(&self, mut constant: Rc<Constant>, code: SourceSpan) -> Rc<Constant> {
		for refined in &self.compile_time.refined {
			let is_inside = refined.branch.start <= code.start && code.end <= refined.branch.end;
			if is_inside && refined.text == self.source(code) && refined.from == constant {
				constant = refined.to.clone();
			}
		}
		constant
	}

	/// A use of a constant: it writes a number or a text again, and shares the storage of a
	/// collection.
	pub(crate) fn constant_value(
		&mut self,
		body: &mut Body<'tree>,
		constant: &Rc<Constant>,
		span: SourceSpan,
	) -> Option<Value> {
		self.compile_time.read += 1;
		if constant.is_scalar() {
			return Some(self.literal_of(constant, span));
		}
		// The first use makes the storage.
		self.needs_program();
		let text = self.source(span);
		let init = match self.storage(text, constant) {
			Some(init) => init,
			None => {
				let init = self.shared_value(self.literal_of(constant, span), constant)?;
				let shared = self.compile_time.shared.entry(text).or_default();
				shared.push((constant.clone(), init));
				init
			}
		};
		let local = self.initialized_local(body, init, span)?;
		self.local_value(body, local, span)
	}

	fn static_value(&mut self, scope: usize, name: Name) -> Known {
		let declaration = self.compile_time.statics.get_mut(&(scope, name))?;
		let index = declaration.index;
		match std::mem::replace(&mut declaration.state, State::Reading) {
			State::Pending => {}
			State::Read(value) => {
				declaration.state = State::Read(value.clone());
				return value;
			}
			State::Reading => {
				let reading = &self.compile_time.reading;
				let first = reading.iter().position(|&other| other == name)?;
				let cycle = reading[first..].to_vec();
				for name in cycle {
					self.needs_itself(name.span());
				}
				return None;
			}
		}
		self.compile_time.reading.push(name);
		// The body of a method sees the private fields.
		let method = self.method_owner.filter(|_| self.modules.is_block(scope));
		let value = self.nested(name.span(), 1, |checker| {
			checker.in_scope(scope, |checker| {
				checker.method_owner = method;
				checker.read_static(name, index)
			})
		});
		self.compile_time.reading.pop();
		let declaration = self.compile_time.statics.get_mut(&(scope, name))?;
		declaration.state = State::Read(value.clone());
		value
	}

	fn read_static(&mut self, name: Name, index: usize) -> Known {
		let View::Static {
			type_expression,
			value,
			..
		} = syntax::view(self.tree, index)
		else {
			return None;
		};
		let written = match type_expression {
			Some(ty) => Some(self.written_type(ty, false)?),
			None => None,
		};
		let wants = written.map_or(Wants::Value, Wants::Type);
		let constant = self.computed(None, value, wants)?;
		let text = self.text(name);
		let ty = self.named_type(
			constant.ty,
			self.span(value),
			written.map(Some),
			&format!("`{text}`"),
			&format!("{text}: Integer? = none"),
		)?;
		let data = constant.data.clone();
		Some(Rc::new(Constant { ty, data }))
	}

	/// The value of an expression that the compiler computes. The names of the code around it have
	/// no value yet.
	pub(crate) fn computed(
		&mut self,
		around: Option<&Body<'tree>>,
		index: usize,
		wants: Wants,
	) -> Known {
		self.reflecting(around, &[index], |checker| {
			checker.computed_here(index, wants)
		})
	}

	fn computed_here(&mut self, index: usize, wants: Wants) -> Known {
		let key = self.constant_key(index, wants);
		if let Some(value) = self.compile_time.values.get(&key) {
			return value.clone();
		}
		let value = self.producing(key, |checker| {
			checker.once(None, |checker| checker.compute(index, wants, key))
		});
		if let Some(constant) = &value {
			self.keep_keys(constant, index);
		}
		self.compile_time.values.insert(key, value.clone());
		value
	}

	/// The same for a place that explains itself what it needs.
	pub(crate) fn constant_at(
		&mut self,
		index: usize,
		wants: Wants,
	) -> Result<Rc<Constant>, ConstantError> {
		let start = self.diagnostics.len();
		if let Some(constant) = self.computed_here(index, wants) {
			return Ok(constant);
		}
		let unknown = [codes::UNDECLARED, codes::UNKNOWN_VALUE];
		let is_unknown = |code| unknown.iter().any(|&unknown| code == Some(unknown));
		let found = &self.diagnostics[start..];
		if found.is_empty() || !found.iter().all(|error| is_unknown(error.code)) {
			return Err(ConstantError::Reported);
		}
		self.diagnostics.truncate(start);
		let key = self.constant_key(index, wants);
		self.compile_time.values.remove(&key);
		Err(ConstantError::Invalid)
	}

	/// Names the expression in every round.
	fn constant_key(&self, index: usize, wants: Wants) -> u64 {
		let expected = match wants.value() {
			Wants::Type(ty) => self.types.identity(ty),
			_ => 0,
		};
		let names = self.inspected(index).into_iter();
		let types = names.filter_map(|name| self.modules.local_type(name));
		let types: Vec<_> = types.map(|ty| self.types.identity(ty)).collect();
		let context = (self.context_identity(), types);
		identity((self.place(index), context, expected))
	}

	/// The file of an expression and its place there, which are the same in every round.
	pub(crate) fn place(&self, index: usize) -> (u64, u32, u32) {
		let span = self.span(index);
		let file = self.tree.source_map.file_index(span.start);
		let start = self.file_range(file).start;
		(
			self.modules.scope_identity(file),
			(span.start - start) as u32,
			(span.end - start) as u32,
		)
	}

	fn compute(&mut self, index: usize, wants: Wants, key: u64) -> Known {
		if let Some(constant) = self.constant_path(None, index)
			&& !matches!(wants.value(), Wants::Type(_))
		{
			return constant;
		}
		// Only the value has to fit in a range.
		if let Wants::Type(Type::Integer(range)) = wants.value()
			&& !range.base.is_wide()
		{
			let whole = Type::Integer(IntegerBase::Integer.whole(self.target));
			let constant = self.evaluate(index, Wants::Type(whole), key)?;
			if let Data::Integer(number) = constant.data {
				let (span, interval) = (self.span(index), Interval::exact(number));
				let ty = Type::Integer(range);
				let fits = self.fits(span, true, interval, ty, OffsetRule::Exact);
				return fits.then(|| Rc::new(Constant { ty, ..constant }));
			}
		}
		self.evaluate(index, wants, key).map(Rc::new)
	}

	fn evaluate(&mut self, index: usize, wants: Wants, key: u64) -> Option<Constant> {
		let mark = syntax::evaluated(self.tree, index);
		if mark.is_some()
			&& let Some(found) = self.operation(index, wants, key)
		{
			let found = found?;
			if let Wants::Type(expected) = wants.value() {
				let body = Body::new(ReturnRule::Constant);
				let mut value = self.literal_of(&found, self.span(index));
				self.goes_into(&body, &mut value, expected).then_some(())?;
			}
			return Some(found);
		}
		self.compile_time.open = mark.map(|_| index);
		let mut body = Body::new(ReturnRule::Constant);
		// An error stops the compiler there, so nothing has to handle it.
		let checked = self.covered(&mut body, Cover::Try(Type::Never), |checker, body| {
			checker.tail(body, index, wants)
		});
		self.compile_time.open = None;
		let (value, errors, _) = checked?;
		self.report_unused(&body);
		if let Some(constant) = Constant::read(&self.types, &value) {
			return Some(constant);
		}
		if let Some(holds) = self.decided(&body, &value.expression) {
			let (ty, data) = (value.value_type(), Data::Boolean(holds));
			return Some(Constant { ty, data });
		}
		let (ty, span) = (value.value_type(), value.span());
		if !self.types.is_data(ty) {
			let message = format!(
				"The compiler can only keep data, and this is {}",
				self.describe(ty)
			);
			self.error(codes::NOT_DATA, message, self.asked_at(span));
			return None;
		}
		if let Some(call) = self.unmarked_call(&value.expression, index, mark.is_some()) {
			let message = "The compiler only runs a call written with `@`: write `@` before the name of the function";
			self.error(codes::UNMARKED_CALL, message, call);
			return None;
		}
		body.errors = errors;
		self.answer(body, value, key)
	}

	/// Whether a test of texts holds, without running it: most conditions of an `@if` ask what the
	/// program is built for.
	fn decided(&self, body: &Body, test: &Expression) -> Option<bool> {
		Some(match &test.kind {
			ExpressionKind::Boolean(holds) => *holds,
			ExpressionKind::Not(test) => !self.decided(body, test)?,
			ExpressionKind::And { left, right } => {
				self.decided(body, left)? && self.decided(body, right)?
			}
			ExpressionKind::Or { left, right } => {
				self.decided(body, left)? || self.decided(body, right)?
			}
			ExpressionKind::Comparison { first, rest } => {
				let [(operator, second)] = rest.as_slice() else {
					return None;
				};
				let is_equal =
					self.constant_text(body, first)? == self.constant_text(body, second)?;
				match operator {
					ComparisonOperator::Equal => is_equal,
					ComparisonOperator::NotEqual => !is_equal,
					_ => return None,
				}
			}
			_ => return None,
		})
	}

	fn constant_text<'a>(&'a self, body: &Body, value: &'a Expression) -> Option<&'a str> {
		match &value.kind {
			ExpressionKind::String(text) => Some(text),
			ExpressionKind::Local(local) => {
				let (_, id) = body.modules.iter().find(|(read, _)| read == local)?;
				let module = Some(self.globals.module(*id)).filter(|module| module.is_constant)?;
				let shared = &self.functions[module.initializer?.0 as usize].checked;
				self.constant_text(body, shared.as_ref()?.body.block.result.as_ref()?)
			}
			_ => None,
		}
	}

	/// A call of a function of the program, written here without the mark that says when it runs.
	/// The default of a parameter stands elsewhere.
	fn unmarked_call(
		&self,
		expression: &Expression,
		index: usize,
		is_marked: bool,
	) -> Option<SourceSpan> {
		let written = self.span(index);
		let is_written = |id: FunctionId| {
			let function = self.functions.get(id.0 as usize);
			(function.and_then(|function| function.file))
				.is_some_and(|file| !self.modules.is_library(file))
		};
		let mut found = None;
		expression.any(&mut |visit| {
			if let Visit::Expression(call) = visit
				&& let ExpressionKind::Call {
					callee: Callee::Function(id),
					..
				} = call.kind
				&& (written.start..written.end).contains(&call.span.start)
				&& !(is_marked && call.span == written)
				&& is_written(id)
			{
				found = Some(call.span);
			}
			found.is_some()
		});
		found
	}

	fn answer(&mut self, body: Body<'tree>, value: Value, key: u64) -> Option<Constant> {
		let (ty, span) = (value.value_type(), value.span());
		self.answered(ty, span, key, |checker| {
			if let Some(body) = checked_body(body, value.into_block().block) {
				// Code that never gives a value still fails with its error.
				let result = if ty == Type::Never { Type::Void } else { ty };
				checker.ask(key, span, result, body);
			}
		})
	}

	/// A test written `@test`: the driver runs it, and its failure is an error at its name.
	pub(crate) fn compiled_test(
		&mut self,
		index: usize,
		written: usize,
		name: &str,
		body: checked::Body,
	) {
		let (key, span) = (self.constant_key(index, Wants::Discard), self.span(written));
		if let Some(Answer::Failure(code, message)) = self.compile_time.answers.get(&key)
			&& *code != codes::EVALUATION_LIMIT
		{
			let message = format!("The test `{name}` fails: {message}");
			self.error(codes::COMPILED_TEST, message, span);
			return;
		}
		self.answered(Type::Void, span, key, |checker| {
			checker.ask(key, span, Type::Void, body);
		});
	}

	fn ask(&mut self, key: u64, span: SourceSpan, ty: Type, body: checked::Body) {
		let function = self.generated_function("value", span, 0, ty, body);
		self.compile_time.questions.push(Question {
			key,
			function,
			span,
		});
	}

	/// What the driver gave for this question, or nothing after it asks.
	fn answered(
		&mut self,
		ty: Type,
		span: SourceSpan,
		key: u64,
		ask: impl FnOnce(&mut Self),
	) -> Option<Constant> {
		self.compile_time.is_used = true;
		match self.compile_time.answers.get(&key) {
			Some(Answer::Value(data)) => Some(Constant {
				ty,
				data: data.clone(),
			}),
			Some(Answer::Failure(code, message)) => {
				let what = match *code {
					codes::EVALUATION_ERROR => "The code that the compiler runs throws an error: ",
					codes::EVALUATION_STOP => "The code that the compiler runs stops: ",
					codes::EVALUATION_LIMIT => "The code that the compiler runs passes a limit: ",
					_ => "",
				};
				let (code, message) = (*code, format!("{what}{message}"));
				self.error(code, message, self.asked_at(span));
				None
			}
			None => {
				ask(self);
				None
			}
		}
	}

	pub(crate) fn unknown_value(&mut self, name: &str, span: SourceSpan) {
		self.error(codes::UNKNOWN_VALUE, unknown_value(name), span);
	}

	/// A call with `@`, which stands for its result. The call itself is checked in its own body.
	pub(crate) fn evaluated_call(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		wants: Wants,
	) -> Option<Value> {
		self.compile_time.is_used = true;
		let span = self.span(index);
		self.read_reflected(body, index);
		let constant = self.computed(Some(body), index, wants)?;
		if constant.ty == Type::Void {
			let nothing = ExpressionKind::Do(Block::default());
			let ran = Effects {
				has_effect: true,
				..Effects::NONE
			};
			return Some(Value::new(nothing, Type::Void, span).with(None, ran));
		}
		self.constant_value(body, &constant, span)
	}

	/// Whether something waits for a run of the compiler.
	pub(crate) fn asks(&self) -> bool {
		!self.compile_time.questions.is_empty()
			|| !self.compile_time.reads.is_empty()
			|| !self.derived.missing.is_empty()
	}

	/// Whether it waits for a file or a folder.
	pub(crate) fn asks_to_read(&self) -> bool {
		!self.compile_time.reads.is_empty()
	}

	/// Whether this call has the mark of the compiler, unless the compiler is running it.
	pub(crate) fn is_evaluated(&mut self, index: usize) -> bool {
		syntax::evaluated(self.tree, index).is_some()
			&& (self.compile_time.open.take_if(|open| *open == index)).is_none()
	}

	/// `@` only marks calls.
	pub(crate) fn check_marks(&mut self) {
		for index in syntax::misplaced_marks(self.tree) {
			self.misplaced_mark(self.span(index));
		}
	}

	/// Gives whether the name is valid.
	pub(crate) fn misplaced_mark(&mut self, span: SourceSpan) -> bool {
		let message = "`@` marks a call that the compiler runs, like `@name(…)`: a `static` value is read without it";
		self.error(codes::MISPLACED_MARK, message, span);
		false
	}

	fn needs_itself(&mut self, span: SourceSpan) {
		let is_known = |error: &fa_parser::Diagnostic| {
			error.code == Some(codes::COMPILE_TIME_CYCLE) && error.span == span
		};
		if !self.diagnostics.iter().any(is_known) {
			let message = "The compiler needs this value to compute it";
			self.error(codes::COMPILE_TIME_CYCLE, message, span);
		}
	}
}

fn unknown_value(name: &str) -> String {
	format!(
		"`{name}` is not known while compiling: use a literal, a `static` value or another `@` call"
	)
}
