//! Compile-time evaluation (advanced brief §12): what the analysis runs on
//! the interpreter (`fa-interpreter`) during its walk.
//!
//! - [`lower`]: the checked tree to the interpreter's code.
//! - [`State`]: per session, the target being compiled (the analysis is
//!   parameterized by it, D22), the lowered functions and the values of
//!   module-level values (memoized), the purity of each function.
//! - [`exact_type`]: the exact compile-time type of a value (the type of a
//!   `static`, of `@parseJson`…).
//! - [`inputs`]: the files compile-time code reads (`@readFile`,
//!   `@readDirectory`), inside the root, recorded as build inputs.
//!
//! The walk's handlers are in `check/comptime.rs`.

// The boundary of the engines (design/resolved-forms.md §5.1): no raw read of the analysis
// outside a function marked `#[expect(deprecated, reason = "raw: <family>")]`, and no stale mark.
#![deny(deprecated, unfulfilled_lint_expectations)]

pub mod host;
pub mod inputs;
mod json;
pub mod lower;
pub mod schema;

use std::sync::{Arc, Mutex};

use rustc_hash::FxHashMap;

use fa_interpreter::ir::{Arg, Expr, FnKey, Function, GlobalKey, Item, Node, Part, Place, Step};
use fa_interpreter::{Error, Value};

use crate::ids::{SymbolId, TypeId};
use crate::types::{FieldEntry, FieldFlags, FloatBits, TypeStore};

/// The targets of `architecture/packages`.
pub const TARGETS: [&str; 5] = ["web", "bun", "node", "native", "wasm"];

/// Whether a target runs JavaScript (its numbers are JavaScript's, D49).
pub fn is_js_target(target: &str) -> bool {
	matches!(target, "web" | "bun" | "node")
}

/// The value of a module-level value, while and after it is evaluated.
#[derive(Clone, Debug)]
pub enum GlobalState {
	/// Being evaluated: reading it again is a cycle.
	InProgress,
	/// Evaluated.
	Done(Result<Value, Error>),
}

/// The compile-time state of a session.
#[derive(Debug)]
pub struct State {
	/// The target the analysis is for (`bun` by default): the value of
	/// `std.build.target`, and the arithmetic of compile-time code (D49).
	pub target: String,
	/// The program is built without a C library (`native-freestanding`, a
	/// variant of `native`): what needs one doesn't exist (`AN004`).
	pub freestanding: bool,
	/// The build start, in Unix milliseconds, shared by all units.
	pub built_at: i64,
	/// Merged configuration of each dependency, keyed by mount prefix.
	pub dependencies: Arc<FxHashMap<String, Value>>,
	/// The merged configuration of the root package (none for a standalone file).
	pub configuration: Option<Value>,
	/// The lowered functions, by key.
	pub functions: FxHashMap<FnKey, Arc<Function>>,
	/// The values of module-level values, by key.
	pub globals: FxHashMap<GlobalKey, GlobalState>,
	/// The impure primitive each function may reach (`None`: pure).
	pub purity: FxHashMap<FnKey, Option<String>>,
	/// The copying local functions each function reaches, by the key of its
	/// lambda (`Lowerer::reached_closures`): filled while lowering.
	pub reached_closures: Mutex<FxHashMap<FnKey, Arc<[SymbolId]>>>,
}

impl Default for State {
	fn default() -> Self {
		Self {
			target: "bun".to_string(),
			freestanding: false,
			configuration: None,
			built_at: std::time::SystemTime::now()
				.duration_since(std::time::UNIX_EPOCH)
				.unwrap_or_default()
				.as_millis() as i64,
			dependencies: Arc::default(),
			functions: FxHashMap::default(),
			globals: FxHashMap::default(),
			purity: FxHashMap::default(),
			reached_closures: Mutex::default(),
		}
	}
}

/// The exact compile-time type of a value (advanced brief §12.2): a literal
/// type for a scalar, an object type of exact fields, an array of the union
/// of its items (widened beyond a few distinct items), a tuple of exact items.
pub fn exact_type(types: &mut TypeStore, value: &Value) -> TypeId {
	exact(types, value, 0)
}

fn exact(types: &mut TypeStore, value: &Value, depth: u32) -> TypeId {
	if depth > 32 {
		return TypeId::UNKNOWN;
	}
	match value {
		Value::None => TypeId::NONE,
		Value::Boolean(value) => types.bool_literal(*value),
		Value::Integer(value) => types.int_literal(*value),
		Value::Float(value) => types.float_literal(FloatBits::F64, *value),
		Value::Percentage(_) => TypeId::PERCENTAGE,
		// a long text is not interned twice (its literal type would copy it)
		Value::String(text) if text.len() > MAX_LITERAL_TEXT => TypeId::STRING,
		Value::String(text) => match text.as_str() {
			Some(text) => types.string_literal(text),
			None => TypeId::STRING,
		},
		Value::Bytes(_) => TypeId::BYTES,
		Value::Array(items) => {
			let item = join(types, items, depth);
			types.array(item)
		}
		Value::Pool(pool) => {
			let values: Vec<_> = pool.values().cloned().collect();
			let item = join(types, &values, depth);
			types.collection(crate::types::CollKind::Pool, item, TypeId::NONE)
		}
		Value::Set(items) => {
			let item = join(types, items, depth);
			types.collection(crate::types::CollKind::Set, item, TypeId::NONE)
		}
		Value::Map(entries) => {
			let keys: Vec<Value> = entries.iter().map(|(key, _)| key.clone()).collect();
			let values: Vec<Value> = entries.iter().map(|(_, value)| value.clone()).collect();
			let key = join(types, &keys, depth);
			let value = join(types, &values, depth);
			types.collection(crate::types::CollKind::Map, value, key)
		}
		Value::Tuple(items) => {
			let items: Vec<TypeId> = items
				.iter()
				.map(|item| exact(types, item, depth + 1))
				.collect();
			types.tuple(&items)
		}
		Value::Object(object) => {
			let mut fields: Vec<FieldEntry> = object
				.fields
				.iter()
				.map(|(name, value)| FieldEntry {
					name: types.syms.intern(name),
					ty: exact(types, value, depth + 1),
					flags: FieldFlags::empty(),
				})
				.collect();
			fields.sort_by(|a, b| types.syms.resolve(a.name).cmp(types.syms.resolve(b.name)));
			types.object(&fields, None)
		}
		Value::Range { .. } => TypeId::RANGE,
		Value::Member(_) | Value::Function(_) | Value::Reference(_) => TypeId::UNKNOWN,
	}
}

/// The longest text whose exact type is its literal type (a longer one is a `String`).
const MAX_LITERAL_TEXT: usize = 64 << 10;

/// The union of the exact types of items; their widened types beyond 8.
fn join(types: &mut TypeStore, items: &[Value], depth: u32) -> TypeId {
	if items.is_empty() {
		return TypeId::NEVER;
	}
	let mut members: Vec<TypeId> = Vec::new();
	let mut widened = false;
	for item in items {
		// once widened, the literal types of the other items are not interned
		// (an array of a million numbers would add a million types)
		let ty = if widened {
			widened_exact(types, item, depth + 1)
		} else {
			exact(types, item, depth + 1)
		};
		if !members.contains(&ty) {
			members.push(ty);
			if !widened && members.len() > 8 {
				widened = true;
				let mut kept: Vec<TypeId> = Vec::new();
				for member in members {
					let ty = types.widen(member);
					if !kept.contains(&ty) {
						kept.push(ty);
					}
				}
				members = kept;
			}
		}
	}
	if members.len() == 1 {
		return members[0];
	}
	types.union(&members)
}

/// The widened exact type of a value, without interning its literal type.
fn widened_exact(types: &mut TypeStore, value: &Value, depth: u32) -> TypeId {
	match value {
		Value::Boolean(_) => TypeId::BOOLEAN,
		Value::Integer(_) => TypeId::of_storage(crate::types::IntStorage::Default),
		Value::Float(_) => TypeId::FLOAT,
		Value::String(_) => TypeId::STRING,
		other => {
			let ty = exact(types, other, depth);
			types.widen(ty)
		}
	}
}

/// The first impure primitive the expression `root` of `nodes` may reach,
/// through the functions it names (`functions` lowers one; `memo` keeps each
/// answer).
pub fn impurity(
	nodes: &[Expr],
	root: Node,
	functions: &mut dyn FnMut(FnKey) -> Option<Option<String>>,
) -> Option<String> {
	let mut found = None;
	visit(nodes, root, &mut |expr| {
		if found.is_some() {
			return;
		}
		match expr {
			Expr::Impure(what) => found = Some(what.to_string()),
			Expr::Function(key) | Expr::CallFunction(key, _) => {
				if let Some(Some(what)) = functions(*key) {
					found = Some(what);
				}
			}
			Expr::Closure { function, .. } => {
				if let Some(Some(what)) = functions(*function) {
					found = Some(what);
				}
			}
			_ => {}
		}
	});
	found
}

/// Visits every expression reached from `root`, before its children (a node
/// reached twice is visited twice; a node no expression reaches is not).
pub fn visit(nodes: &[Expr], root: Node, f: &mut dyn FnMut(&Expr)) {
	let expr = &nodes[root];
	f(expr);
	let mut each = |children: &mut dyn Iterator<Item = Node>| {
		for child in children {
			visit(nodes, child, f);
		}
	};
	let item = |item: &Item| match item {
		Item::One(value) | Item::Spread(value) => *value,
	};
	match expr {
		Expr::Const(_)
		| Expr::Local(_)
		| Expr::Global(_)
		| Expr::BorrowGlobal(_)
		| Expr::Function(_)
		| Expr::Closure { .. }
		| Expr::Continue
		| Expr::Impure(_)
		| Expr::Unsupported(_) => {}
		Expr::Let(_, value)
		| Expr::Loop(value)
		| Expr::Throw(value)
		| Expr::Assert(value, _)
		| Expr::Negate(_, value)
		| Expr::Convert(_, value)
		| Expr::Not(value)
		| Expr::Is(value, ..)
		| Expr::MemberData(value)
		| Expr::Field(value, ..)
		| Expr::Dereference(value) => each(&mut std::iter::once(*value)),
		Expr::Assign(target, value) => each(&mut place(target).chain([*value])),
		Expr::Read(target) | Expr::Borrow(target, _) => each(&mut place(target)),
		Expr::Block(values) | Expr::Tuple(values) | Expr::Builtin(_, values) => {
			each(&mut values.iter().copied())
		}
		Expr::Mutate(_, target, values) | Expr::BorrowBuiltin(_, target, values) => {
			each(&mut place(target).chain(values.iter().copied()))
		}
		Expr::If(condition, then, otherwise) => {
			each(&mut [*condition, *then].into_iter().chain(*otherwise))
		}
		Expr::While(a, b)
		| Expr::Arith(_, _, a, b)
		| Expr::Equals(a, b, _)
		| Expr::Compare(_, a, b)
		| Expr::And(a, b)
		| Expr::Or(a, b)
		| Expr::Fallback(a, b)
		| Expr::IsIn(a, b, _)
		| Expr::Index(a, b)
		| Expr::For {
			iterable: a,
			body: b,
			..
		}
		| Expr::Catch {
			body: a,
			handler: b,
			..
		} => each(&mut [*a, *b].into_iter()),
		Expr::Break(value) | Expr::Return(value) => each(&mut value.iter().copied()),
		Expr::Call(callee, arguments) => {
			each(&mut std::iter::once(*callee).chain(arguments.iter().flat_map(argument)))
		}
		Expr::CallFunction(_, arguments) => each(&mut arguments.iter().flat_map(argument)),
		Expr::Array(values) | Expr::Pool(values) | Expr::Set(values) | Expr::Map(values) => {
			each(&mut values.iter().map(item))
		}
		Expr::Object(fields) => each(&mut fields.iter().map(|(_, value)| *value)),
		Expr::Member { data, .. } => each(&mut data.iter().copied()),
		Expr::Range(start, end, _) => each(&mut start.iter().chain(end).copied()),
		Expr::Template(parts) => each(&mut parts.iter().filter_map(|part| match part {
			Part::Value(value) => Some(*value),
			Part::Text(_) => None,
		})),
	}
}

/// The index expressions of a place (not the checked paths of `Step::Key`).
fn place(place: &Place) -> impl Iterator<Item = Node> + '_ {
	place.steps.iter().filter_map(|step| match step {
		Step::Index(index) => Some(*index),
		_ => None,
	})
}

/// The expressions filling one parameter at a call.
fn argument(argument: &Arg) -> Vec<Node> {
	match argument {
		Arg::Value(value) => vec![*value],
		Arg::Default => Vec::new(),
		Arg::Variadic(items) => items
			.iter()
			.map(|item| match item {
				Item::One(value) | Item::Spread(value) => *value,
			})
			.collect(),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn exact_types_of_values() {
		let mut types = TypeStore::new();
		let value = Value::object(vec![
			("port", Value::int(8080)),
			("debug", Value::Boolean(false)),
		]);
		let ty = exact_type(&mut types, &value);
		assert_eq!(types.display(ty), "{ debug: false, port: 8080 }");
		let fruits = Value::array(vec![Value::string("apple"), Value::string("banana")]);
		let ty = exact_type(&mut types, &fruits);
		assert!(
			types.display(ty).starts_with("Array<"),
			"{}",
			types.display(ty)
		);
		assert!(is_js_target("bun") && !is_js_target("native"));
	}

	#[test]
	fn the_exact_type_of_a_large_array_adds_few_types() {
		let mut types = TypeStore::new();
		let before = types.len();
		let numbers = Value::array((0..100_000).map(Value::int).collect());
		let ty = exact_type(&mut types, &numbers);
		assert_eq!(types.display(ty), "Array<Integer>");
		let texts = Value::array((0..1_000).map(|n| Value::string(&n.to_string())).collect());
		let ty = exact_type(&mut types, &texts);
		assert_eq!(types.display(ty), "Array<String>");
		assert!(types.len() - before < 100, "{} types", types.len() - before);
		// a long text is a `String`, not a literal type holding a copy of it
		let long = Value::string(&"a".repeat(MAX_LITERAL_TEXT + 1));
		assert_eq!(exact_type(&mut types, &long), TypeId::STRING);
	}
}
