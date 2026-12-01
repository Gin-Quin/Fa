//! The evaluator's explicit continuation and call stacks. No Fa call,
//! default argument, callback, or expression evaluation recurses in Rust.

use std::collections::HashMap;
use std::sync::Arc;

use ethnum::I256;

use crate::callbacks::{Callback, Progress};
use crate::eval::{self, Error, Eval, Flow, Interpreter};
use crate::ir::{
	Arg, ArithOp, CompareOp, Expr, FnKey, Function, GlobalKey, Item, Node, Num, Param, Part, Place,
	Slot, Step, TypeTest,
};
use crate::references::{Key, Reference};
use crate::text::Text;
use crate::value::{Closure, Member, MemberKind, Object, Value, equals};
use crate::{builtins, memory};

enum Action {
	Eval(Node),
	Done(Eval),
	Call(Target, Vec<Option<Value>>),
}

enum Target {
	Function(FnKey),
	Value(Value),
}

struct Frame {
	generation: u64,
	function: Option<FnKey>,
	default_slots: HashMap<(FnKey, Slot), Slot>,
	code: Arc<Function>,
	locals: Vec<Value>,
}

enum Input {
	Expr(Node),
	Constant(Value),
	Spread(Node),
	Default,
	Variadic(Vec<Item>),
}

struct Gather {
	remaining: std::vec::IntoIter<Input>,
	values: Vec<Option<Value>>,
	spread: bool,
	finish: Finish,
}

enum Finish {
	Arguments(Target),
	Builtin(&'static str),
	Mutate(&'static str, Place),
	BorrowBuiltin(&'static str, Place),
	Array,
	Pool,
	Set,
	Map,
	Tuple,
	Object(Vec<Arc<str>>),
	Template,
	Range(bool),
	Place(Place, PlaceAction),
}

enum PlaceAction {
	Read,
	Borrow(bool),
	BorrowBuiltin(&'static str, Vec<Value>),
	Write(Value),
	Mutate(&'static str, Vec<Value>),
}

type ResolvedPlace = Reference;

enum Binary {
	Arith(ArithOp, Num),
	Equals(bool),
	Compare(CompareOp),
	IsIn(bool),
	Index,
}

enum Unary {
	Dereference,
	Negate(Num),
	Convert(Num),
	Not,
	Boolean,
	Is(TypeTest, bool),
	MemberData,
	Member(Arc<str>, MemberKind),
	Field(Arc<str>, bool),
	Assert(Arc<str>),
	Let(Slot),
	Break,
	Return,
	Throw,
}

enum Iteration {
	Borrowed {
		owner: Arc<Reference>,
		keys: Vec<Value>,
		position: usize,
	},
	Utf8 {
		text: Text,
		offset: usize,
		buffer: [u8; 4],
		position: usize,
		length: usize,
	},
	Text {
		text: Text,
		offset: usize,
	},
	Bytes {
		bytes: Arc<Vec<u8>>,
		offset: usize,
	},
	Range {
		current: I256,
		end: Option<I256>,
		inclusive: bool,
		finished: bool,
	},
	Values {
		values: Arc<Vec<Value>>,
		position: usize,
	},
}

struct For {
	item: Option<Slot>,
	index: Option<Slot>,
	position: i64,
	values: Iteration,
	body: Node,
}

enum CallbackFinish {
	Value,
	Mutate(ResolvedPlace),
	Borrow(ResolvedPlace),
}

enum Continuation {
	Block(std::vec::IntoIter<Node>),
	If(Node, Option<Node>),
	Unary(Unary),
	BinaryLeft(Binary, Node),
	BinaryRight(Binary, Value),
	ShortCircuit {
		right: Node,
		short: bool,
	},
	Fallback(Node),
	Callee(Vec<Arg>),
	Gather(Gather),
	Assign(Place),
	Loop(Node),
	WhileCondition(Node, Node),
	WhileBody(Node, Node),
	ForIterable(Option<Slot>, Option<Slot>, Node, bool),
	ForBody(For),
	Catch(Option<Slot>, Node),
	Function,
	Default {
		arguments: std::vec::IntoIter<Option<Value>>,
		parameter: usize,
		slot: Slot,
	},
	Callback(Box<Callback>, CallbackFinish),
}

pub(crate) struct Machine<'i, 'h> {
	interpreter: &'i mut Interpreter<'h>,
	frames: Vec<Frame>,
	globals: HashMap<GlobalKey, Slot>,
	next_generation: u64,
	stack: Vec<Continuation>,
}

impl<'i, 'h> Machine<'i, 'h> {
	pub fn evaluate(interpreter: &'i mut Interpreter<'h>, code: Arc<Function>) -> Eval {
		let body = code.body;
		Self::new(interpreter, code)?.run(Action::Eval(body))
	}

	pub fn call(
		interpreter: &'i mut Interpreter<'h>,
		callee: Value,
		arguments: Vec<Option<Value>>,
	) -> Result<Value, Error> {
		let code = Arc::default();
		Self::new(interpreter, code)?
			.run(Action::Call(Target::Value(callee), arguments))
			.map_err(Error::from)
	}

	pub fn builtin(
		interpreter: &'i mut Interpreter<'h>,
		path: &str,
		arguments: Vec<Value>,
	) -> Result<Value, Error> {
		let code = Arc::default();
		let mut machine = Self::new(interpreter, code)?;
		let action = machine
			.start_callback(path, arguments, CallbackFinish::Value)
			.unwrap_or_else(|flow| Action::Done(Err(flow)));
		machine.run(action).map_err(Error::from)
	}

	fn new(interpreter: &'i mut Interpreter<'h>, code: Arc<Function>) -> Result<Self, Error> {
		interpreter.reserve(memory::values_size(code.slots as usize))?;
		let locals = vec![Value::None; code.slots as usize];
		Ok(Self {
			interpreter,
			globals: HashMap::new(),
			frames: vec![Frame {
				code,
				locals,
				generation: 0,
				function: None,
				default_slots: HashMap::new(),
			}],
			next_generation: 1,
			stack: Vec::new(),
		})
	}

	fn run(mut self, mut action: Action) -> Eval {
		loop {
			let next = match action {
				Action::Eval(node) => self.enter(node),
				Action::Call(target, arguments) => self.call_function(target, arguments),
				Action::Done(result) => {
					let Some(continuation) = self.stack.pop() else {
						// Public evaluation returns data, never a handle into frames
						// that are about to be destroyed.
						return match result {
							Ok(value) => self.read_value(value).map_err(Flow::from),
							Err(Flow::Return(value)) => self.read_value(value).map_err(Flow::from),
							other => other,
						};
					};
					self.resume(continuation, result)
				}
			};
			action = next.unwrap_or_else(|flow| Action::Done(Err(flow)));
		}
	}

	fn frame(&self) -> &Frame {
		self.frames.last().expect("an evaluation frame")
	}
	fn locals(&mut self) -> &mut Vec<Value> {
		&mut self.frames.last_mut().expect("an evaluation frame").locals
	}
	fn done(value: Value) -> Result<Action, Flow> {
		Ok(Action::Done(Ok(value)))
	}
	fn evaluate_after(&mut self, node: Node, continuation: Continuation) -> Result<Action, Flow> {
		self.stack.push(continuation);
		Ok(Action::Eval(node))
	}

	fn enter(&mut self, node: Node) -> Result<Action, Flow> {
		self.interpreter.step()?;
		// The Arc keeps this immutable code alive while calls below may ask
		// the host to prepare another function.
		let code = Arc::clone(&self.frame().code);
		match &code.nodes[node] {
			Expr::Const(value) => Self::done(value.clone()),
			Expr::Local(slot) => {
				Self::done(self.read_value(self.frame().locals[*slot as usize].clone())?)
			}
			Expr::Global(key) => Self::done(self.interpreter.host.global(*key)?),
			Expr::BorrowGlobal(key) => {
				let slot = if let Some(&slot) = self.globals.get(key) {
					slot
				} else {
					let value = self.interpreter.host.global(*key)?;
					self.interpreter.reserve(memory::values_size(1))?;
					let slot = self.frames[0].locals.len() as Slot;
					self.frames[0].locals.push(value);
					self.globals.insert(*key, slot);
					slot
				};
				Self::done(Value::Reference(Arc::new(Reference {
					frame: 0,
					generation: 0,
					slot,
					keys: Vec::new(),
				})))
			}
			Expr::Function(function) => Self::done(Value::Function(Arc::new(Closure {
				function: *function,
				captured: Vec::new(),
				bound: Vec::new(),
			}))),
			Expr::Closure {
				function,
				captures,
				borrowed,
			} => {
				let mut captured = Vec::with_capacity(captures.len());
				for &slot in captures {
					captured.push(if *borrowed {
						Value::Reference(Arc::new(self.slot_reference(slot)))
					} else {
						self.read_value(self.frame().locals[slot as usize].clone())?
					});
				}
				Self::done(Value::Function(Arc::new(Closure {
					function: *function,
					captured,
					bound: Vec::new(),
				})))
			}
			Expr::Let(slot, value) => {
				self.evaluate_after(*value, Continuation::Unary(Unary::Let(*slot)))
			}
			Expr::Assign(place, value) => {
				self.evaluate_after(*value, Continuation::Assign(place.clone()))
			}
			Expr::Read(place) => self.place(place.clone(), PlaceAction::Read),
			Expr::Borrow(place, optional) => {
				self.place(place.clone(), PlaceAction::Borrow(*optional))
			}
			Expr::Dereference(value) => {
				self.evaluate_after(*value, Continuation::Unary(Unary::Dereference))
			}
			Expr::Block(nodes) => {
				let mut nodes = nodes.clone().into_iter();
				match nodes.next() {
					Some(node) => self.evaluate_after(node, Continuation::Block(nodes)),
					None => Self::done(Value::None),
				}
			}
			Expr::If(condition, then, otherwise) => {
				self.evaluate_after(*condition, Continuation::If(*then, *otherwise))
			}
			Expr::Loop(body) => self.evaluate_after(*body, Continuation::Loop(*body)),
			Expr::While(condition, body) => {
				self.evaluate_after(*condition, Continuation::WhileCondition(*condition, *body))
			}
			Expr::For {
				utf8,
				item,
				index,
				iterable,
				body,
			} => self.evaluate_after(
				*iterable,
				Continuation::ForIterable(*item, *index, *body, *utf8),
			),
			Expr::Break(value) => match value {
				Some(value) => self.evaluate_after(*value, Continuation::Unary(Unary::Break)),
				None => Err(Flow::Break(Value::None)),
			},
			Expr::Continue => Err(Flow::Continue),
			Expr::Return(value) => match value {
				Some(value) => self.evaluate_after(*value, Continuation::Unary(Unary::Return)),
				None => Err(Flow::Return(Value::None)),
			},
			Expr::Throw(value) => self.evaluate_after(*value, Continuation::Unary(Unary::Throw)),
			Expr::Catch {
				body,
				slot,
				handler,
			} => self.evaluate_after(*body, Continuation::Catch(*slot, *handler)),
			Expr::Assert(condition, text) => self.evaluate_after(
				*condition,
				Continuation::Unary(Unary::Assert(Arc::clone(text))),
			),
			Expr::Arith(op, num, left, right) => {
				self.binary(Binary::Arith(*op, *num), *left, *right)
			}
			Expr::Negate(num, value) => {
				self.evaluate_after(*value, Continuation::Unary(Unary::Negate(*num)))
			}
			Expr::Convert(num, value) => {
				self.evaluate_after(*value, Continuation::Unary(Unary::Convert(*num)))
			}
			Expr::Equals(left, right, negated) => {
				self.binary(Binary::Equals(*negated), *left, *right)
			}
			Expr::Compare(op, left, right) => self.binary(Binary::Compare(*op), *left, *right),
			Expr::And(left, right) => self.evaluate_after(
				*left,
				Continuation::ShortCircuit {
					right: *right,
					short: false,
				},
			),
			Expr::Or(left, right) => self.evaluate_after(
				*left,
				Continuation::ShortCircuit {
					right: *right,
					short: true,
				},
			),
			Expr::Not(value) => self.evaluate_after(*value, Continuation::Unary(Unary::Not)),
			Expr::Fallback(left, right) => {
				self.evaluate_after(*left, Continuation::Fallback(*right))
			}
			Expr::Is(value, test, negated) => self.evaluate_after(
				*value,
				Continuation::Unary(Unary::Is(test.clone(), *negated)),
			),
			Expr::IsIn(value, collection, negated) => {
				self.binary(Binary::IsIn(*negated), *value, *collection)
			}
			Expr::Call(callee, arguments) => {
				self.evaluate_after(*callee, Continuation::Callee(arguments.clone()))
			}
			Expr::CallFunction(key, arguments) => {
				self.arguments(Target::Function(*key), arguments.clone())
			}
			Expr::Builtin(path, arguments) => self.gather(
				arguments.iter().map(|&node| Input::Expr(node)).collect(),
				Finish::Builtin(path),
			),
			Expr::Mutate(path, place, arguments) => self.gather(
				arguments.iter().map(|&node| Input::Expr(node)).collect(),
				Finish::Mutate(path, place.clone()),
			),
			Expr::BorrowBuiltin(path, place, arguments) => self.gather(
				arguments.iter().map(|&node| Input::Expr(node)).collect(),
				Finish::BorrowBuiltin(path, place.clone()),
			),
			Expr::Array(items) => self.gather_items(items.clone(), Finish::Array),
			Expr::Pool(items) => self.gather_items(items.clone(), Finish::Pool),
			Expr::Set(items) => self.gather_items(items.clone(), Finish::Set),
			Expr::Map(items) => self.gather_items(items.clone(), Finish::Map),
			Expr::Tuple(nodes) => self.gather(
				nodes.iter().map(|&node| Input::Expr(node)).collect(),
				Finish::Tuple,
			),
			Expr::Object(fields) => self.gather(
				fields.iter().map(|(_, node)| Input::Expr(*node)).collect(),
				Finish::Object(fields.iter().map(|(name, _)| Arc::clone(name)).collect()),
			),
			Expr::Member { name, kind, data } => match data {
				Some(data) => self.evaluate_after(
					*data,
					Continuation::Unary(Unary::Member(Arc::clone(name), *kind)),
				),
				None => Self::done(Value::Member(Arc::new(Member {
					name: Arc::clone(name),
					kind: *kind,
					data: None,
				}))),
			},
			Expr::MemberData(value) => {
				self.evaluate_after(*value, Continuation::Unary(Unary::MemberData))
			}
			Expr::Field(value, name, optional) => self.evaluate_after(
				*value,
				Continuation::Unary(Unary::Field(Arc::clone(name), *optional)),
			),
			Expr::Index(value, index) => self.binary(Binary::Index, *value, *index),
			Expr::Range(start, end, inclusive) => {
				let start = start
					.map(Input::Expr)
					.unwrap_or(Input::Constant(Value::None));
				let end = end.map(Input::Expr).unwrap_or(Input::Constant(Value::None));
				self.gather(vec![start, end], Finish::Range(*inclusive))
			}
			Expr::Template(parts) => self.gather(
				parts
					.iter()
					.map(|part| match part {
						Part::Text(text) => {
							Input::Constant(Value::String(Text::from(Arc::clone(text))))
						}
						Part::Value(node) => Input::Expr(*node),
					})
					.collect(),
				Finish::Template,
			),
			Expr::Impure(what) => Err(Error::Impure(what.to_string()).into()),
			Expr::Unsupported(what) => Err(Error::Unsupported(what.to_string()).into()),
		}
	}

	fn binary(&mut self, op: Binary, left: Node, right: Node) -> Result<Action, Flow> {
		self.evaluate_after(left, Continuation::BinaryLeft(op, right))
	}

	fn arguments(&mut self, target: Target, arguments: Vec<Arg>) -> Result<Action, Flow> {
		self.gather(
			arguments
				.into_iter()
				.map(|argument| match argument {
					Arg::Value(value) => Input::Expr(value),
					Arg::Default => Input::Default,
					Arg::Variadic(items) => Input::Variadic(items),
				})
				.collect(),
			Finish::Arguments(target),
		)
	}

	fn gather_items(&mut self, items: Vec<Item>, finish: Finish) -> Result<Action, Flow> {
		self.gather(
			items
				.into_iter()
				.map(|item| match item {
					Item::One(node) => Input::Expr(node),
					Item::Spread(node) => Input::Spread(node),
				})
				.collect(),
			finish,
		)
	}

	fn gather(&mut self, inputs: Vec<Input>, finish: Finish) -> Result<Action, Flow> {
		let values = Vec::with_capacity(inputs.len());
		self.gather_next(Gather {
			remaining: inputs.into_iter(),
			values,
			spread: false,
			finish,
		})
	}

	fn gather_next(&mut self, mut gather: Gather) -> Result<Action, Flow> {
		while let Some(input) = gather.remaining.next() {
			match input {
				Input::Constant(value) => gather.values.push(Some(value)),
				Input::Default => gather.values.push(None),
				Input::Expr(node) | Input::Spread(node) => {
					gather.spread = matches!(input, Input::Spread(_));
					return self.evaluate_after(node, Continuation::Gather(gather));
				}
				Input::Variadic(items) => {
					gather.spread = false;
					self.stack.push(Continuation::Gather(gather));
					return self.gather_items(items, Finish::Array);
				}
			}
		}
		self.finish(gather.finish, gather.values)
	}

	fn place(&mut self, place: Place, action: PlaceAction) -> Result<Action, Flow> {
		let inputs = place
			.steps
			.iter()
			.filter_map(|step| match step {
				Step::Index(node) | Step::Key(node) => Some(Input::Expr(*node)),
				_ => None,
			})
			.collect();
		self.gather(inputs, Finish::Place(place, action))
	}

	fn finish(&mut self, finish: Finish, values: Vec<Option<Value>>) -> Result<Action, Flow> {
		if let Finish::Arguments(target) = finish {
			return Ok(Action::Call(target, values));
		}
		let values: Vec<Value> = values
			.into_iter()
			.map(|value| value.expect("a supplied value"))
			.collect();
		match finish {
			Finish::Arguments(_) => unreachable!(),
			Finish::Array => Self::done(Value::Array(Arc::new(values))),
			Finish::Pool => Self::done(Value::Pool(Arc::new(crate::value::Pool::new(values)))),
			Finish::Tuple => Self::done(Value::Tuple(Arc::new(values))),
			Finish::Set => {
				let mut set = Vec::new();
				for value in values {
					if !crate::value::set_contains(&set, &value) {
						set.push(value);
					}
				}
				Self::done(Value::Set(Arc::new(set)))
			}
			Finish::Map => {
				let mut entries = Vec::new();
				for value in values {
					let (key, value) = builtins::pair(value)?;
					builtins::map_insert(&mut entries, key, value);
				}
				Self::done(Value::Map(Arc::new(entries)))
			}
			Finish::Object(names) => Self::done(Value::Object(Arc::new(Object {
				fields: names.into_iter().zip(values).collect(),
			}))),
			Finish::Template => {
				for value in &values {
					if !matches!(value, Value::String(_)) {
						self.interpreter.reserve_text(value.text_size())?;
					}
				}
				let pieces: Vec<Text> = values
					.into_iter()
					.map(|value| match value {
						Value::String(text) => text,
						other => other.to_text_value(),
					})
					.collect();
				let bytes = pieces
					.iter()
					.fold(0usize, |n, p| n.saturating_add(p.utf8_len()));
				let units = pieces.iter().fold(0usize, |n, p| n.saturating_add(p.len()));
				self.interpreter.reserve_text(bytes)?;
				if pieces.iter().any(|p| !p.is_well_formed()) {
					self.interpreter.reserve(units.saturating_mul(10))?;
				}
				Self::done(Value::String(Text::concat(&pieces)))
			}
			Finish::Range(inclusive) => {
				let mut values = values.into_iter();
				Self::done(Value::Range {
					start: range_bound(values.next().expect("a start"))?,
					end: range_bound(values.next().expect("an end"))?,
					inclusive,
				})
			}
			Finish::Builtin(path) => {
				if Callback::handles(path) {
					self.start_callback(path, values, CallbackFinish::Value)
				} else {
					Self::done(builtins::call(self.interpreter, path, values)?)
				}
			}
			Finish::Mutate(path, place) => self.place(place, PlaceAction::Mutate(path, values)),
			Finish::BorrowBuiltin(path, place) => {
				self.place(place, PlaceAction::BorrowBuiltin(path, values))
			}
			Finish::Place(place, action) => {
				let absent = place.steps.is_empty()
					&& matches!(self.frame().locals[place.slot as usize], Value::None);
				let resolved = self.resolve_place(place, values)?;
				match action {
					PlaceAction::Read => Self::done(self.read_reference(&resolved)?),
					PlaceAction::Borrow(optional) => {
						if optional && absent {
							return Self::done(Value::None);
						}
						match self.read_reference(&resolved) {
							Ok(_) => Self::done(Value::Reference(Arc::new(resolved))),
							Err(Error::Thrown(_)) if optional => Self::done(Value::None),
							Err(error) => Err(error.into()),
						}
					}
					PlaceAction::BorrowBuiltin(path, arguments) => {
						self.borrow_builtin(path, resolved, arguments)
					}
					PlaceAction::Write(value) => {
						self.update_reference(&resolved, |slot, _| {
							*slot = value;
							Ok(())
						})?;
						Self::done(Value::None)
					}
					PlaceAction::Mutate(path, mut arguments) if Callback::mutating(path) => {
						arguments.insert(0, self.read_reference(&resolved)?);
						self.start_callback(path, arguments, CallbackFinish::Mutate(resolved))
					}
					PlaceAction::Mutate(path, arguments) => {
						Self::done(self.update_reference(&resolved, |receiver, interpreter| {
							builtins::mutate(interpreter, path, receiver, arguments)
						})?)
					}
				}
			}
		}
	}

	/// Preflight copy-on-write and borrowed-slice buffers before changing a
	/// place. Parent copies make their owned children shared as well.
	fn reserve_edit(&self, place: &ResolvedPlace) -> Result<(), Error> {
		let mut current = &self.frames[place.frame].locals[place.slot as usize];
		let mut shared = false;
		let mut view: Option<(usize, usize)> = None;
		let mut bytes = 0usize;
		for step in &place.keys {
			while let Value::Member(member) = current {
				shared |= Arc::strong_count(member) > 1;
				let Some(data) = &member.data else {
					break;
				};
				current = data;
			}
			match (current, step) {
				(Value::Object(object), Key::Field(name)) => {
					if shared || Arc::strong_count(object) > 1 {
						bytes = bytes.saturating_add(
							object
								.fields
								.len()
								.saturating_mul(std::mem::size_of::<(Arc<str>, Value)>()),
						);
						shared = true;
					}
					let Some(field) = object.get(name) else {
						break;
					};
					current = field;
				}
				(Value::Array(items) | Value::Tuple(items), Key::Index(key)) => {
					let (start, length) = view.unwrap_or((0, items.len()));
					if shared || Arc::strong_count(items) > 1 {
						bytes = bytes.saturating_add(memory::values_size(length));
						shared = true;
					}
					if let Value::Range {
						start: from,
						end,
						inclusive,
					} = key
					{
						let (from, to) = builtins::slice_bounds(*from, *end, *inclusive, length)?;
						bytes = bytes.saturating_add(memory::values_size(to - from));
						view = Some((start + from, to - from));
						shared = true;
					} else if let Some(index) = key.as_int() {
						current = &items[start + builtins::position(index, length)?];
						view = None;
					} else {
						break;
					}
				}
				(Value::Bytes(data), Key::Index(key)) => {
					let (start, length) = view.unwrap_or((0, data.len()));
					if view.is_none() && (shared || Arc::strong_count(data) > 1) {
						bytes = bytes.saturating_add(data.len());
					}
					if let Value::Range {
						start: from,
						end,
						inclusive,
					} = key
					{
						let (from, to) = builtins::slice_bounds(*from, *end, *inclusive, length)?;
						bytes = bytes.saturating_add(to - from);
						view = Some((start + from, to - from));
					} else {
						break;
					}
				}
				_ => break,
			}
		}
		self.interpreter.reserve(bytes)
	}

	fn slot_reference(&self, slot: Slot) -> Reference {
		if let Value::Reference(reference) = &self.frame().locals[slot as usize] {
			return (**reference).clone();
		}
		Reference {
			frame: self.frames.len() - 1,
			generation: self.frame().generation,
			slot,
			keys: Vec::new(),
		}
	}

	fn canonical_reference(&self, reference: &Reference) -> Result<Reference, Error> {
		let mut reference = reference.clone();
		loop {
			let frame = self
				.frames
				.get(reference.frame)
				.filter(|frame| frame.generation == reference.generation)
				.ok_or_else(|| {
					Error::Stop("a compile-time reference outlived its collection".into())
				})?;
			let Some(Value::Reference(parent)) = frame.locals.get(reference.slot as usize) else {
				return Ok(reference);
			};
			let mut keys = parent.keys.clone();
			keys.extend(reference.keys);
			reference = (**parent).clone();
			reference.keys = keys;
		}
	}

	fn read_value(&self, value: Value) -> Result<Value, Error> {
		match value {
			Value::Reference(reference) => self.read_reference(&reference),
			value => Ok(value),
		}
	}

	fn read_reference(&self, reference: &Reference) -> Result<Value, Error> {
		let reference = self.canonical_reference(reference)?;
		let mut value = self.frames[reference.frame]
			.locals
			.get(reference.slot as usize)
			.cloned()
			.ok_or_else(|| Error::Stop("an invalid compile-time reference slot".into()))?;
		for key in &reference.keys {
			value = match key {
				Key::Field(name) => builtins::field(&value, name)?,
				Key::Index(index) => {
					self.interpreter
						.reserve(builtins::index_size(&value, index)?)?;
					builtins::index(&value, index)?
				}
			};
		}
		Ok(value)
	}

	fn update_reference<R>(
		&mut self,
		reference: &Reference,
		f: impl FnOnce(&mut Value, &mut Interpreter<'h>) -> Result<R, Error>,
	) -> Result<R, Error> {
		let reference = self.canonical_reference(reference)?;
		self.reserve_edit(&reference)?;
		let value = self.frames[reference.frame]
			.locals
			.get_mut(reference.slot as usize)
			.ok_or_else(|| Error::Stop("an invalid compile-time reference slot".into()))?;
		Self::edit_keys(value, &reference.keys, self.interpreter, f)
	}

	fn resolve_place(&mut self, place: Place, keys: Vec<Value>) -> Result<Reference, Flow> {
		let mut resolved = self.slot_reference(place.slot);
		let mut keys = keys.into_iter();
		for step in place.steps {
			let key = match step {
				Step::Field(name) => Key::Field(name),
				Step::Key(_) => {
					let key = keys.next().expect("an evaluated field path");
					let path = key
						.as_str()
						.ok_or_else(|| Error::Stop("expected a checked field path".into()))?;
					self.interpreter.reserve(
						path.len().saturating_add(
							path.split('.')
								.count()
								.saturating_mul(std::mem::size_of::<Key>()),
						),
					)?;
					for name in path.split('.') {
						resolved = resolved.child(Key::Field(Arc::from(name)));
					}
					continue;
				}
				Step::Index(_) => {
					let mut key = keys.next().expect("an evaluated index");
					if let Some(index) = key.as_int().filter(|index| *index < I256::ZERO)
						&& let Some(items) = self.read_reference(&resolved)?.items()
					{
						key = Value::Integer(index + I256::from(items.len() as u64));
					}
					Key::Index(key)
				}
			};
			resolved = resolved.child(key);
		}
		Ok(resolved)
	}

	fn borrow_builtin(
		&mut self,
		path: &'static str,
		collection: Reference,
		arguments: Vec<Value>,
	) -> Result<Action, Flow> {
		match path {
			"Array#find" | "Set#find" | "Pool#find" | "Columnar#find" | "OrderedColumnar#find" => {
				let value = self.read_reference(&collection)?;
				let keys: Vec<_> = if let Value::Pool(pool) = &value {
					pool.slots
						.iter()
						.enumerate()
						.filter_map(|(index, value)| {
							value.as_ref().map(|_| Value::int(index as i64))
						})
						.collect()
				} else {
					(0..builtins::count(&value).unwrap_or(0))
						.map(|index| Value::int(index as i64))
						.collect()
				};
				let items = keys
					.into_iter()
					.map(|key| Value::Reference(Arc::new(collection.child(Key::Index(key)))))
					.collect();
				let mut values = vec![Value::Array(Arc::new(items))];
				values.extend(arguments);
				self.start_callback(
					"Array#findIndex",
					values,
					CallbackFinish::Borrow(collection),
				)
			}
			"Pool#add" | "Columnar#add" | "OrderedColumnar#add" => {
				let index = match self.read_reference(&collection)? {
					Value::Pool(pool) => pool.slots.len(),
					other => other.items().map_or(0, <[Value]>::len),
				};
				self.update_reference(&collection, |receiver, interpreter| {
					builtins::mutate(interpreter, path, receiver, arguments)
				})?;
				Self::done(Value::Reference(Arc::new(
					collection.child(Key::Index(Value::int(index as i64))),
				)))
			}
			"Array#get" | "OrderedColumnar#get" | "Map#get" | "Map#getOrInsert" => {
				let key = arguments
					.first()
					.cloned()
					.ok_or_else(|| Error::Stop("a reference lookup needs a key".into()))?;
				if path == "Map#getOrInsert" {
					self.update_reference(&collection, |receiver, interpreter| {
						builtins::mutate(interpreter, path, receiver, arguments)
					})?;
				}
				let key = match (key.as_int(), self.read_reference(&collection)?) {
					(Some(index), Value::Array(items)) if index < I256::ZERO => {
						Value::Integer(index + I256::from(items.len() as u64))
					}
					_ => key,
				};
				let reference = collection.child(Key::Index(key));
				match self.read_reference(&reference) {
					Ok(_) => Self::done(Value::Reference(Arc::new(reference))),
					Err(Error::Thrown(_)) if path != "Map#getOrInsert" => Self::done(Value::None),
					Err(error) => Err(error.into()),
				}
			}
			_ => Err(Error::Unsupported(format!("a reference from `{path}`")).into()),
		}
	}

	fn edit_keys<R>(
		current: &mut Value,
		keys: &[Key],
		interpreter: &mut Interpreter<'h>,
		action: impl FnOnce(&mut Value, &mut Interpreter<'h>) -> Result<R, Error>,
	) -> Result<R, Error> {
		let Some((key, rest)) = keys.split_first() else {
			return action(current, interpreter);
		};
		match key {
			Key::Field(name) => Self::edit_keys(
				builtins::field_mut(current, name).map_err(Error::from)?,
				rest,
				interpreter,
				action,
			),
			Key::Index(key)
				if matches!(current, Value::Bytes(_)) || matches!(key, Value::Range { .. }) =>
			{
				let mut selected = builtins::index(current, key)?;
				let result = Self::edit_keys(&mut selected, rest, interpreter, action)?;
				builtins::set_index(current, key, selected)?;
				Ok(result)
			}
			Key::Index(key) => Self::edit_keys(
				builtins::index_mut(current, key.clone()).map_err(Error::from)?,
				rest,
				interpreter,
				action,
			),
		}
	}

	fn call_function(
		&mut self,
		target: Target,
		mut arguments: Vec<Option<Value>>,
	) -> Result<Action, Flow> {
		let (key, captured, bound) = match target {
			Target::Function(key) => (key, Vec::new(), Vec::new()),
			Target::Value(Value::Function(closure)) => (
				closure.function,
				closure.captured.clone(),
				closure.bound.clone(),
			),
			Target::Value(other) => {
				return Err(Error::Stop(format!("`{}` is not a function", other.to_text())).into());
			}
		};
		let code = self.interpreter.code(key)?;
		if !bound.is_empty() {
			let mut given = arguments.into_iter();
			arguments = (0..code.params.len())
				.map(
					|index| match bound.iter().find(|(bound, _)| *bound == index) {
						Some((_, value)) => Some(value.clone()),
						None => given.next().flatten(),
					},
				)
				.collect();
		}
		// Host callbacks and bound arguments also need caller-lived storage
		// when a borrowed result is read after the callee has returned.
		for (param, value) in code.params.iter().zip(&mut arguments) {
			if let Some(given) = value.take() {
				*value =
					Some(self.argument_storage(self.frames.len() - 1, key, param.slot, given)?);
			}
		}
		if self.interpreter.depth >= self.interpreter.limits.depth {
			return Err(Error::Depth(self.interpreter.limits.depth).into());
		}
		self.interpreter
			.reserve(memory::values_size(code.slots as usize))?;
		self.interpreter.depth += 1;
		let mut locals = vec![Value::None; code.slots as usize];
		for (&slot, value) in code.captures.iter().zip(captured) {
			locals[slot as usize] = value;
		}
		let generation = self.next_generation;
		self.next_generation += 1;
		self.frames.push(Frame {
			code,
			locals,
			generation,
			function: Some(key),
			default_slots: HashMap::new(),
		});
		self.stack.push(Continuation::Function);
		self.parameters(arguments.into_iter(), 0)
	}

	fn parameters(
		&mut self,
		mut arguments: std::vec::IntoIter<Option<Value>>,
		mut index: usize,
	) -> Result<Action, Flow> {
		while let Some(&Param { slot, default }) = self.frame().code.params.get(index) {
			match (arguments.next().flatten(), default) {
				(Some(value), _) => self.locals()[slot as usize] = value,
				(None, Some(default)) => {
					return self.evaluate_after(
						default,
						Continuation::Default {
							arguments,
							parameter: index + 1,
							slot,
						},
					);
				}
				(None, None) => self.locals()[slot as usize] = Value::None,
			}
			index += 1;
		}
		Ok(Action::Eval(self.frame().code.body))
	}

	fn start_callback(
		&mut self,
		path: &str,
		arguments: Vec<Value>,
		finish: CallbackFinish,
	) -> Result<Action, Flow> {
		if path == "Json.parse"
			&& let Some(input) = arguments.first()
		{
			let length = match input {
				Value::Bytes(b) => b.len(),
				Value::String(t) => t.utf8_len(),
				_ => 0,
			};
			self.interpreter.reserve(length.saturating_mul(64))?;
		}
		if path != "Json.parse"
			&& let Some(receiver) = arguments.first()
		{
			self.interpreter
				.reserve(builtins::iteration_size(receiver))?;
		}
		self.callback(Callback::new(path, arguments)?, None, finish)
	}

	/// Defaults are evaluated in the callee, but owned argument storage lives
	/// through the caller's read of a borrowed result. Reuse one slot per
	/// default entry instead of retaining a frame or allocating on each call.
	fn default_argument(&mut self, parameter: Slot, value: Value) -> Result<Value, Error> {
		if matches!(value, Value::None | Value::Reference(_)) || self.frames.len() < 2 {
			return Ok(value);
		}
		let function = self.frame().function.expect("a function default");
		let caller_index = self.frames.len() - 2;
		self.argument_storage(caller_index, function, parameter, value)
	}

	fn argument_storage(
		&mut self,
		caller_index: usize,
		function: FnKey,
		parameter: Slot,
		value: Value,
	) -> Result<Value, Error> {
		if matches!(value, Value::None | Value::Reference(_)) {
			return Ok(value);
		}
		let caller = &mut self.frames[caller_index];
		let key = (function, parameter);
		let slot = if let Some(&slot) = caller.default_slots.get(&key) {
			slot
		} else {
			self.interpreter.reserve(memory::values_size(1))?;
			let slot = caller.locals.len() as Slot;
			caller.locals.push(Value::None);
			caller.default_slots.insert(key, slot);
			slot
		};
		caller.locals[slot as usize] = value;
		Ok(Value::Reference(Arc::new(Reference {
			frame: caller_index,
			generation: caller.generation,
			slot,
			keys: Vec::new(),
		})))
	}

	fn callback(
		&mut self,
		callback: Box<Callback>,
		value: Option<Value>,
		finish: CallbackFinish,
	) -> Result<Action, Flow> {
		match callback.advance(value, self.interpreter)? {
			Progress::Call {
				function,
				arguments,
				next,
			} => {
				self.stack.push(Continuation::Callback(next, finish));
				Ok(Action::Call(
					Target::Value(function),
					arguments.into_iter().map(Some).collect(),
				))
			}
			Progress::Done(value) => match finish {
				CallbackFinish::Value => Self::done(value),
				CallbackFinish::Borrow(collection) => {
					if matches!(value, Value::None) {
						Self::done(Value::None)
					} else {
						let value = if let Value::Pool(pool) = self.read_reference(&collection)? {
							let position = value
								.as_int()
								.and_then(|index| usize::try_from(index).ok())
								.ok_or_else(|| {
									Error::Stop("a find result needs an element position".into())
								})?;
							let slot = pool
								.slots
								.iter()
								.enumerate()
								.filter(|(_, value)| value.is_some())
								.nth(position)
								.map(|(slot, _)| slot)
								.ok_or_else(|| {
									Error::Stop("the found element no longer exists".into())
								})?;
							Value::int(slot as i64)
						} else {
							value
						};
						Self::done(Value::Reference(Arc::new(
							collection.child(Key::Index(value)),
						)))
					}
				}
				CallbackFinish::Mutate(place) => {
					self.update_reference(&place, |slot, _| {
						*slot = value;
						Ok(())
					})?;
					Self::done(Value::None)
				}
			},
		}
	}

	fn resume(&mut self, continuation: Continuation, result: Eval) -> Result<Action, Flow> {
		// Only these boundaries intercept control flow. Every other pending
		// operation propagates it without performing another side effect.
		match continuation {
			Continuation::Function => {
				self.frames.pop().expect("the called frame");
				self.interpreter.depth -= 1;
				match result {
					Ok(value) | Err(Flow::Return(value)) => Self::done(value),
					Err(Flow::Break(_) | Flow::Continue) => Self::done(Value::None),
					Err(flow) => Err(flow),
				}
			}
			Continuation::Default {
				arguments,
				parameter,
				slot,
			} => {
				let value = match result {
					Ok(value) => value,
					Err(Flow::Error(error)) => return Err(error.into()),
					Err(_) => Value::None,
				};
				let value = self.default_argument(slot, value)?;
				self.locals()[slot as usize] = value;
				self.parameters(arguments, parameter)
			}
			Continuation::Loop(body) => match result {
				Ok(_) | Err(Flow::Continue) => self.evaluate_after(body, Continuation::Loop(body)),
				Err(Flow::Break(value)) => Self::done(value),
				Err(flow) => Err(flow),
			},
			Continuation::WhileBody(condition, body) => match result {
				Ok(_) | Err(Flow::Continue) => {
					self.evaluate_after(condition, Continuation::WhileCondition(condition, body))
				}
				Err(Flow::Break(_)) => Self::done(Value::None),
				Err(flow) => Err(flow),
			},
			Continuation::ForBody(state) => match result {
				Ok(_) | Err(Flow::Continue) => self.for_next(state),
				Err(Flow::Break(_)) => Self::done(Value::None),
				Err(flow) => Err(flow),
			},
			Continuation::Catch(slot, handler) => match result {
				Err(Flow::Error(Error::Thrown(error))) => {
					if let Some(slot) = slot {
						self.locals()[slot as usize] = error;
					}
					Ok(Action::Eval(handler))
				}
				other => Ok(Action::Done(other)),
			},
			other => {
				let value = result?;
				match other {
					Continuation::Block(mut nodes) => match nodes.next() {
						Some(node) => self.evaluate_after(node, Continuation::Block(nodes)),
						None => Self::done(value),
					},
					Continuation::If(then, otherwise) => match boolean(value)? {
						true => Ok(Action::Eval(then)),
						false => match otherwise {
							Some(node) => Ok(Action::Eval(node)),
							None => Self::done(Value::None),
						},
					},
					Continuation::Unary(op) => self.unary(op, value),
					Continuation::BinaryLeft(op, right) => {
						self.evaluate_after(right, Continuation::BinaryRight(op, value))
					}
					Continuation::BinaryRight(op, left) => self.binary_result(op, left, value),
					Continuation::ShortCircuit { right, short } => {
						if boolean(value)? == short {
							Self::done(Value::Boolean(short))
						} else {
							self.evaluate_after(right, Continuation::Unary(Unary::Boolean))
						}
					}
					Continuation::Fallback(right) => {
						if matches!(value, Value::None) {
							Ok(Action::Eval(right))
						} else {
							Self::done(value)
						}
					}
					Continuation::Callee(arguments) => {
						self.arguments(Target::Value(value), arguments)
					}
					Continuation::Gather(mut gather) => {
						if gather.spread {
							self.interpreter.reserve(
								memory::values_size(gather.values.len())
									.saturating_add(builtins::iteration_size(&value)),
							)?;
							gather
								.values
								.extend(builtins::iterate(&value)?.into_iter().map(Some));
						} else {
							gather.values.push(Some(value));
						}
						self.gather_next(gather)
					}
					Continuation::Assign(place) => self.place(place, PlaceAction::Write(value)),
					Continuation::WhileCondition(condition, body) => {
						if boolean(value)? {
							self.evaluate_after(body, Continuation::WhileBody(condition, body))
						} else {
							Self::done(Value::None)
						}
					}
					Continuation::ForIterable(item, index, body, utf8) => {
						let values = match value {
							Value::Reference(owner) => {
								let value = self.read_reference(&owner)?;
								let keys = match &value {
									Value::Pool(pool) => pool
										.slots
										.iter()
										.enumerate()
										.filter_map(|(index, value)| {
											value.as_ref().map(|_| Value::int(index as i64))
										})
										.collect(),
									_ => (0..builtins::count(&value).unwrap_or(0))
										.map(|index| Value::int(index as i64))
										.collect(),
								};
								Iteration::Borrowed {
									owner,
									keys,
									position: 0,
								}
							}
							Value::String(text) if utf8 => Iteration::Utf8 {
								text,
								offset: 0,
								buffer: [0; 4],
								position: 0,
								length: 0,
							},
							Value::Range {
								start,
								end,
								inclusive,
							} => Iteration::Range {
								current: start.ok_or_else(|| {
									Error::Stop("a range without a start can't be iterated".into())
								})?,
								end,
								inclusive,
								finished: false,
							},
							Value::Array(values) | Value::Set(values) | Value::Tuple(values) => {
								Iteration::Values {
									values,
									position: 0,
								}
							}
							Value::String(text) => Iteration::Text { text, offset: 0 },
							Value::Bytes(bytes) => Iteration::Bytes { bytes, offset: 0 },
							other => Iteration::Values {
								values: Arc::new(builtins::iterate(&other)?),
								position: 0,
							},
						};
						self.for_next(For {
							item,
							index,
							position: 0,
							values,
							body,
						})
					}
					Continuation::Callback(callback, finish) => {
						let value = self.read_value(value)?;
						self.callback(callback, Some(value), finish)
					}
					_ => unreachable!("handled control boundary"),
				}
			}
		}
	}

	fn unary(&mut self, op: Unary, value: Value) -> Result<Action, Flow> {
		let result = match op {
			Unary::Dereference => self.read_value(value)?,
			Unary::Negate(num) => eval::negate(num, &value)?,
			Unary::Convert(num) => eval::convert(num, &value)?,
			Unary::Not => Value::Boolean(!boolean(value)?),
			Unary::Boolean => Value::Boolean(boolean(value)?),
			Unary::Is(test, negated) => {
				Value::Boolean(crate::types::test(&test, &value) != negated)
			}
			Unary::MemberData => match value {
				Value::Member(member) => member.data.clone().unwrap_or(Value::None),
				other => other,
			},
			Unary::Member(name, kind) => Value::Member(Arc::new(Member {
				name,
				kind,
				data: Some(value),
			})),
			Unary::Field(name, optional) => {
				if optional && matches!(value, Value::None) {
					Value::None
				} else {
					builtins::field(&value, &name)?
				}
			}
			Unary::Assert(text) => {
				if !boolean(value)? {
					return Err(Error::Stop(format!("assertion failed: {text}")).into());
				}
				Value::None
			}
			Unary::Let(slot) => {
				self.locals()[slot as usize] = value;
				Value::None
			}
			Unary::Break => return Err(Flow::Break(value)),
			Unary::Return => return Err(Flow::Return(value)),
			Unary::Throw => return Err(Error::Thrown(value).into()),
		};
		Self::done(result)
	}

	fn binary_result(&mut self, op: Binary, left: Value, right: Value) -> Result<Action, Flow> {
		Self::done(match op {
			Binary::Arith(op, num) => eval::arith(op, num, &left, &right)?,
			Binary::Equals(negated) => Value::Boolean(equals(&left, &right) != negated),
			Binary::Compare(op) => Value::Boolean(eval::compare(op, &left, &right)?),
			Binary::IsIn(negated) => Value::Boolean(builtins::includes(&right, &left)? != negated),
			Binary::Index => {
				self.interpreter
					.reserve(builtins::index_size(&left, &right)?)?;
				builtins::index(&left, &right)?
			}
		})
	}

	fn for_next(&mut self, mut state: For) -> Result<Action, Flow> {
		let mut width = 1;
		let value = match &mut state.values {
			Iteration::Borrowed {
				owner,
				keys,
				position,
			} => {
				let Some(key) = keys.get(*position) else {
					return Self::done(Value::None);
				};
				*position += 1;
				Value::Reference(Arc::new(owner.child(Key::Index(key.clone()))))
			}
			Iteration::Utf8 {
				text,
				offset,
				buffer,
				position,
				length,
			} => {
				if *position == *length {
					let Some(code) = text.next_scalar(offset) else {
						return Self::done(Value::None);
					};
					*length = char::from_u32(code)
						.unwrap_or(char::REPLACEMENT_CHARACTER)
						.encode_utf8(buffer)
						.len();
					*position = 0;
				}
				let value = Value::int(i64::from(buffer[*position]));
				*position += 1;
				value
			}
			Iteration::Text { text, offset } => match text.next_point(offset) {
				Some((text, units)) => {
					width = units as i64;
					Value::String(text)
				}
				None => return Self::done(Value::None),
			},
			Iteration::Bytes { bytes, offset } => match bytes.get(*offset) {
				Some(byte) => {
					*offset += 1;
					Value::int(i64::from(*byte))
				}
				None => return Self::done(Value::None),
			},
			Iteration::Values { values, position } => match values.get(*position) {
				Some(value) => {
					*position += 1;
					value.clone()
				}
				None => return Self::done(Value::None),
			},
			Iteration::Range {
				current,
				end,
				inclusive,
				finished,
			} => {
				if *finished
					|| end.is_some_and(|end| {
						if *inclusive {
							*current > end
						} else {
							*current >= end
						}
					}) {
					return Self::done(Value::None);
				}
				let value = Value::Integer(*current);
				match current.checked_add(I256::ONE) {
					Some(next) => *current = next,
					None => *finished = true,
				};
				value
			}
		};
		if let Some(slot) = state.item {
			self.locals()[slot as usize] = value;
		}
		if let Some(slot) = state.index {
			self.locals()[slot as usize] = Value::int(state.position);
		}
		state.position += width;
		self.evaluate_after(state.body, Continuation::ForBody(state))
	}
}

fn boolean(value: Value) -> Result<bool, Error> {
	match value {
		Value::Boolean(value) => Ok(value),
		other => Err(Error::Stop(format!(
			"a condition must be a `Boolean`, not `{}`",
			other.to_text()
		))),
	}
}

fn range_bound(value: Value) -> Result<Option<I256>, Error> {
	match value {
		Value::Integer(value) => Ok(Some(value)),
		Value::None => Ok(None),
		other => Err(Error::Stop(format!(
			"a range bound must be an integer, not `{}`",
			other.to_text()
		))),
	}
}
