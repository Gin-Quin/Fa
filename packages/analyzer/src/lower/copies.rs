//! Copy decisions (advanced brief §6.2, §6.5, decision D15): the
//! [`Transfer`] of a value stored somewhere (a binding, a field, an item, a
//! result), so that two places never share an object or a collection that
//! one of them may change.
//!
//! A value read from a place is copied when it is stored into a mutable
//! destination (a `mutable` binding, an assignment, a field, an item), or
//! when the place itself may change later (a `mutable` root, a `for`
//! variable over a collection); otherwise the two places share it. Fresh
//! values (literals, call results) are never copied, and neither is the
//! last use of a local (`NodeFlags::MOVE`). A conditional value (`if`,
//! `when`, `catch`, `??`, `do`, a `loop` and its `break` values) is read
//! from a place when one of its branches is. A place is rooted at a local
//! symbol or at a module-level value of another file.
//!
//! Which types own memory is the backend's business (JavaScript: objects,
//! collections, tuples, unions holding them; native code: strings too):
//! [`copies`] takes the answer for the value's type.

use fa_parser::TypedSyntaxTree;

use crate::analysis::{Analysis, Callee, NodeFlags};
use crate::ids::{DeclKey, NodeId, SymbolId, TypeId};
use crate::symbols::{Resolution, SymbolKind};
use crate::syntax::{self, View};
use crate::types::{TypeKind, TypeStore};

/// How a value reaches the destination it is stored into.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum Transfer {
	/// A new value (a literal, a call result): nothing else holds it.
	Fresh,
	/// The last use of a local: the destination takes it over.
	Move,
	/// The destination needs its own value; the source stays valid.
	Copy,
	/// Both sides are immutable: no program can tell an alias from a copy.
	Share,
}

/// The root of a place: a symbol of this file, or a module-level value of
/// another file (by its declaration key).
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum PlaceRoot {
	Local(SymbolId),
	Module(DeclKey),
}

impl PlaceRoot {
	/// The symbol of a root of this file.
	pub fn local(self) -> Option<SymbolId> {
		match self {
			PlaceRoot::Local(symbol) => Some(symbol),
			PlaceRoot::Module(_) => None,
		}
	}
}

/// The root of a place expression (`a`, `a.b`, `a[i].b`), if the node
/// reads a place.
pub fn root(tree: &TypedSyntaxTree, analysis: &Analysis, n: NodeId) -> Option<PlaceRoot> {
	match syntax::view(tree, n) {
		View::Group(inner) => root(tree, analysis, inner),
		View::Name(_) => match analysis.resolution(n) {
			Resolution::Local(symbol) => Some(PlaceRoot::Local(symbol)),
			Resolution::External(key) => Some(PlaceRoot::Module(key)),
			_ => None,
		},
		View::Access { target, .. } | View::Index { target, .. } => root(tree, analysis, target),
		_ => None,
	}
}

/// The local symbol at the root of a place expression ([`root`] of this
/// file).
pub fn place_root(tree: &TypedSyntaxTree, analysis: &Analysis, n: NodeId) -> Option<SymbolId> {
	root(tree, analysis, n)?.local()
}

/// The values a conditional, a block or a loop results in: the branches of
/// an `if`, `when`, `catch` or `??`, the final expression of a block, the
/// reachable `break` values of a loop. `None` for any other node, whose
/// value is its own.
pub fn result_inputs(
	tree: &TypedSyntaxTree,
	analysis: &Analysis,
	node: NodeId,
) -> Option<Vec<NodeId>> {
	Some(match syntax::view(tree, node) {
		View::Group(inner) | View::Do(inner) | View::Try(inner) => vec![inner],
		View::If {
			then_body,
			else_body,
			..
		} => std::iter::once(then_body).chain(else_body).collect(),
		View::When { arms, .. } => arms.iter().map(|arm| arm.value).collect(),
		View::Catch {
			expression,
			handler,
			..
		} => vec![expression, handler],
		View::Fallback { operands } => operands.iter().collect(),
		View::Block { statements } => statements.last().into_iter().collect(),
		View::Loop(_) => analysis
			.loop_results
			.get(&node)
			.cloned()
			.unwrap_or_default(),
		_ => return None,
	})
}

/// [`result_inputs`] without a `??`'s operands: a `??` results in the
/// payload of one, not in the operand itself (native's returned locals and
/// references).
pub fn whole_result_inputs(
	tree: &TypedSyntaxTree,
	analysis: &Analysis,
	node: NodeId,
) -> Option<Vec<NodeId>> {
	if matches!(syntax::view(tree, node), View::Fallback { .. }) {
		return None;
	}
	result_inputs(tree, analysis, node)
}

fn unwrap_value(tree: &TypedSyntaxTree, mut node: NodeId) -> NodeId {
	while let View::Group(inner) | View::Try(inner) = syntax::view(tree, node) {
		node = inner;
	}
	node
}

/// Follow a provided item back through lookups and reference returns.
/// A temporary at this root belongs to the providing block.
pub fn provider_owner(
	tree: &TypedSyntaxTree,
	analysis: &Analysis,
	types: &TypeStore,
	mut value: NodeId,
) -> NodeId {
	loop {
		let node = unwrap_value(tree, value);
		let target = match syntax::view(tree, node) {
			View::Index { target, .. } => Some(target),
			View::Access { target, .. } if !is_temporary(tree, analysis, types, node) => {
				Some(target)
			}
			_ => super::calls::reference_owner_argument(tree, analysis, types, node),
		};
		let Some(target) = target else { return value };
		value = target;
	}
}

/// Whether a value, its groups and `try` stripped (a `try` of a place is
/// the place), is a conditional, a block, a loop or `do`: a value of its
/// own, never a place a call is lent.
pub fn is_value_form(tree: &TypedSyntaxTree, analysis: &Analysis, node: NodeId) -> bool {
	result_inputs(tree, analysis, unwrap_value(tree, node)).is_some()
}

/// The root of the place a value may be read from: [`root`] of a name,
/// the place of the target of an access, an index or an optional access,
/// or for a conditional value, the place of one of its branches (a loop's
/// `break` values), a mutable one first.
pub fn value_place_root(
	tree: &TypedSyntaxTree,
	analysis: &Analysis,
	n: NodeId,
) -> Option<PlaceRoot> {
	let branches = match (result_inputs(tree, analysis, n), syntax::view(tree, n)) {
		(Some(branches), _) => branches,
		// `a.b`, `a[i]`, `a?.b`, `(a ?? b).c`: a part of the target's place
		(
			None,
			View::Access { target, .. }
			| View::Index { target, .. }
			| View::OptionalAccess { target, .. },
		) => vec![target],
		// `items.get(0)`, `scores.values()`: elements of the receiver's place
		(None, View::Call { .. }) => vec![element_view(tree, analysis, n)?.0],
		(None, _) => return root(tree, analysis, n),
	};
	let roots: Vec<PlaceRoot> = branches
		.into_iter()
		.filter_map(|branch| value_place_root(tree, analysis, branch))
		.collect();
	roots
		.iter()
		.copied()
		.find(|&root| is_mutable_root(analysis, root))
		.or(roots.first().copied())
}

/// A built-in call whose result holds elements of its receiver as they are
/// stored, not copies, where a collection holds its elements by reference
/// (JavaScript): one element (`items.get(0)`, `scores.get(name)`,
/// `find`), or a new collection of them (`filter`, `values`, `keys`, the
/// non-in-place `sort` and `reverse`, set operations). Returns the node the
/// receiver is read from (its place root is the receiver's) and whether the
/// result is a collection of elements.
pub fn element_view(
	tree: &TypedSyntaxTree,
	analysis: &Analysis,
	n: NodeId,
) -> Option<(NodeId, bool)> {
	let View::Call { callee, .. } = syntax::view(tree, n) else {
		return None;
	};
	let crate::analysis::Callee::Builtin(id) = analysis.call(n)?.callee else {
		return None;
	};
	let path = crate::builtins::get(id).path;
	let (owner, method) = path.split_once('#')?;
	let target = match syntax::view(tree, callee) {
		View::Access { target, .. } => target,
		View::OptionalAccess { target, .. } if matches!(method, "get" | "find") => target,
		_ => return None,
	};
	if !matches!(
		owner,
		"Array"
			| "GrowingArray"
			| "Map"
			| "GrowingMap"
			| "Set"
			| "GrowingSet"
			| "Pool"
			| "GrowingPool"
			| "Columnar"
			| "OrderedColumnar"
			| "Iterator"
	) {
		return None;
	}
	match method {
		"get" | "find" => Some((target, false)),
		"filter" | "values" | "keys" | "sort" | "reverse" | "union" | "intersection"
		| "difference" | "firstValues" | "toArray" => Some((target, true)),
		_ => None,
	}
}

/// Whether an operand is owned by the statement computing it (a temporary:
/// dropped at the end of its statement unless an owner takes it), rather
/// than borrowed from a place: a literal; a kept `start`; a call of a function of the
/// program not returning a reference; a built-in that makes or hands over its
/// result (a task join, `pop`, `take`, a channel's `tryReceive`, `reduce`, a collection's
/// `map`, an iterator's `toArray` and `find`); an awaited value (but a call
/// returning a reference); a field, group or `try` of a temporary;
/// a conditional, a block or a loop each of whose
/// results is one (a branch that leaves has none).
pub fn is_temporary(
	tree: &TypedSyntaxTree,
	analysis: &Analysis,
	types: &TypeStore,
	n: NodeId,
) -> bool {
	if let Some(inputs) = result_inputs(tree, analysis, n) {
		let mut results =
			(inputs.into_iter()).filter(|&input| analysis.type_of(input) != TypeId::NEVER);
		return results
			.next()
			.is_some_and(|first| is_temporary(tree, analysis, types, first))
			&& results.all(|input| is_temporary(tree, analysis, types, input));
	}
	match syntax::view(tree, n) {
		View::Access { target, members } => {
			is_temporary(tree, analysis, types, target)
				&& members
					.iter()
					.all(|member| matches!(analysis.resolution(member), Resolution::Field(..)))
		}
		View::Await(inner) => !matches!(syntax::view(tree, Analysis::ungroup(tree, inner)),
			View::Call { callee, .. } if returns_reference(analysis, types, callee)),
		View::Call { callee, .. } => match analysis.call(n).map(|call| call.callee) {
			Some(Callee::Builtin(id)) => {
				let path = crate::builtins::get(id).path;
				path.ends_with("#pop")
					|| path.ends_with("#take")
					|| path == "Channel#tryReceive"
					|| matches!(path, "Task.all" | "Task.any" | "Task.settled")
					|| path.ends_with("#reduce")
					|| (path.ends_with("#map") && path != "Iterator#map")
					|| matches!(path, "Iterator#toArray" | "Iterator#find")
			}
			Some(Callee::Conversion(_)) | None => false,
			Some(_) => !returns_reference(analysis, types, callee),
		},
		View::TypedObject { .. }
		| View::Object { .. }
		| View::Tuple { .. }
		| View::Array { .. }
		| View::None => true,
		View::Start(_) => !analysis.starts.get(&n).is_some_and(|start| start.detached),
		_ => false,
	}
}

/// Whether a callee's function type returns a reference.
fn returns_reference(analysis: &Analysis, types: &TypeStore, callee: NodeId) -> bool {
	let ty = analysis
		.optional_results
		.get(&callee)
		.copied()
		.unwrap_or_else(|| analysis.type_of(callee));
	matches!(types.kind(ty),
		TypeKind::Function(signature) if types.sig(signature).reference.is_some())
}

/// Whether the values of an iterator are those a `map` of its chain makes,
/// through `filter`, `firstValues` and the locals naming a chain (a local
/// that can be reassigned may hold another chain: not known).
pub fn made_by_map(tree: &TypedSyntaxTree, analysis: &Analysis, n: NodeId) -> bool {
	match syntax::view(tree, n) {
		View::Group(inner) | View::Try(inner) => made_by_map(tree, analysis, inner),
		View::Name(_) => match analysis.resolution(n) {
			Resolution::Local(symbol) if !is_reassignable(analysis, symbol) => matches!(
				syntax::view(tree, analysis.symbols.symbol(symbol).decl_node),
				View::Declaration { value: Some(value), .. } if made_by_map(tree, analysis, value)
			),
			_ => false,
		},
		View::Call { callee, .. } => {
			let Some(Callee::Builtin(id)) = analysis.call(n).map(|call| call.callee) else {
				return false;
			};
			match (crate::builtins::get(id).path, syntax::view(tree, callee)) {
				("Iterator#map", _) => true,
				("Iterator#filter" | "Iterator#firstValues", View::Access { target, members })
					if members.len() == 1 =>
				{
					made_by_map(tree, analysis, target)
				}
				_ => false,
			}
		}
		_ => false,
	}
}

/// Whether a symbol may be assigned or reseated after its declaration
/// (`mutable`, `mutable use`, `state`).
pub fn is_reassignable(analysis: &Analysis, symbol: SymbolId) -> bool {
	matches!(
		analysis.symbols.symbol(symbol).kind,
		SymbolKind::Mutable | SymbolKind::MutableUse | SymbolKind::Reactive
	)
}

/// Whether the place rooted at a symbol may change later: a reassignable
/// symbol, or a `for` variable designating an item of a collection.
pub fn is_mutable_place(analysis: &Analysis, root: SymbolId) -> bool {
	is_reassignable(analysis, root)
		|| matches!(
			analysis.symbols.symbol(root).kind,
			SymbolKind::LoopVariable { copy: false }
		)
}

/// Whether `symbol` is a parameter its function declares `mutates`: the
/// place it was given may change while the function runs.
pub fn is_mutated_param(analysis: &Analysis, types: &TypeStore, symbol: SymbolId) -> bool {
	let Some(info) = analysis
		.param_function(symbol)
		.and_then(|function| analysis.function(function))
	else {
		return false;
	};
	let index = info.params.iter().position(|param| param.symbol == symbol);
	index
		.zip(info.sig)
		.is_some_and(|(index, sig)| types.param_mutated(types.sig(sig), index))
}

/// Whether the place at a root may change later: [`is_mutable_place`], or
/// an `export mutable` value of another file.
pub fn is_mutable_root(analysis: &Analysis, root: PlaceRoot) -> bool {
	match root {
		PlaceRoot::Local(symbol) => is_mutable_place(analysis, symbol),
		PlaceRoot::Module(key) => analysis.mutable_imports.contains(&key),
	}
}

/// A structural conversion into storage. An argument can have a coercion
/// to the selected union member even when the call merely borrows it.
pub fn stored_projection(tree: &TypedSyntaxTree, analysis: &Analysis, node: NodeId) -> bool {
	analysis.coercion(node).is_some()
		&& (analysis.union_member(node).is_none()
			|| analysis.has_flags(unwrap_value(tree, node), NodeFlags::CONSUMED))
}

/// Whether the read at a node is an exclusive last use of a local, in a copy
/// position (`NodeFlags::MOVE`, parentheses skipped): valid on every engine,
/// including JavaScript (never set on a shared binding or `read_later`).
pub fn is_move(tree: &TypedSyntaxTree, analysis: &Analysis, n: NodeId) -> bool {
	let mut n = n;
	while let View::Group(inner) = syntax::view(tree, n) {
		n = inner;
	}
	analysis.has_flags(n, NodeFlags::MOVE)
}

/// Whether a backend with independent per-binding storage (LLVM: native, wasm,
/// freestanding) may move this read (`NodeFlags::MOVE | NodeFlags::STORAGE_MOVE`,
/// parentheses skipped): no borrowing later reader and no later control-flow
/// event reads the binding's own storage.
pub fn is_storage_move(tree: &TypedSyntaxTree, analysis: &Analysis, n: NodeId) -> bool {
	let mut n = n;
	while let View::Group(inner) = syntax::view(tree, n) {
		n = inner;
	}
	analysis
		.flags_of(n)
		.intersects(NodeFlags::MOVE | NodeFlags::STORAGE_MOVE)
}

/// Whether JavaScript may share `symbol`'s backing object with another binding
/// or closure (through `Transfer::Share`, an escaping capture, a `when ... as`
/// alias or a thrown value): JavaScript must copy before mutating or returning
/// it as fresh.
pub fn is_shared(analysis: &Analysis, symbol: SymbolId) -> bool {
	analysis.shared_bindings.contains(&symbol)
}

/// The transfer of a value stored into a destination
/// (`destination_mutable`: a `mutable` binding, an assignment, a field or
/// an item).
pub fn transfer(
	tree: &TypedSyntaxTree,
	analysis: &Analysis,
	value: NodeId,
	destination_mutable: bool,
) -> Transfer {
	if is_move(tree, analysis, value) {
		return Transfer::Move;
	}
	let borrowed = unwrap_value(tree, value);
	if matches!(syntax::view(tree, borrowed), View::Call { .. })
		&& analysis.has_flags(borrowed, NodeFlags::PLACE)
	{
		return Transfer::Copy;
	}
	match value_place_root(tree, analysis, value) {
		None => Transfer::Fresh,
		Some(root) if destination_mutable || is_mutable_root(analysis, root) => Transfer::Copy,
		Some(_) => Transfer::Share,
	}
}

/// Whether a value stored into a destination must be copied: its
/// [`transfer`] is a copy, and `owns_memory` says that values of its type
/// own memory on the target.
pub fn copies(
	tree: &TypedSyntaxTree,
	analysis: &Analysis,
	value: NodeId,
	destination_mutable: bool,
	owns_memory: bool,
) -> bool {
	owns_memory && transfer(tree, analysis, value, destination_mutable) == Transfer::Copy
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Whether the value of the last declaration of a source is copied.
	fn copied(source: &str) -> bool {
		let (session, file) = crate::analyze_source(source);
		let tree = session.tree(file);
		let analysis = session.analysis(file);
		let (value, mutable) = (0..tree.nodes.len())
			.rev()
			.map(NodeId::new)
			.find_map(|n| match syntax::view(tree, n) {
				View::Declaration {
					value: Some(value),
					kind,
					..
				} => Some((value, kind == syntax::BindingKind::Mutable)),
				_ => None,
			})
			.expect("a declaration");
		copies(tree, analysis, value, mutable, true)
	}

	/// The transfer of the value of the last declaration of a source.
	fn transfer_of_last_declaration(source: &str) -> Transfer {
		let (session, file) = crate::analyze_source(source);
		let tree = session.tree(file);
		let analysis = session.analysis(file);
		let (value, mutable) = (0..tree.nodes.len())
			.rev()
			.map(NodeId::new)
			.find_map(|n| match syntax::view(tree, n) {
				View::Declaration {
					value: Some(value),
					kind,
					..
				} => Some((value, kind == syntax::BindingKind::Mutable)),
				_ => None,
			})
			.expect("a declaration");
		transfer(tree, analysis, value, mutable)
	}

	#[test]
	fn each_stored_value_has_one_transfer() {
		assert_eq!(
			transfer_of_last_declaration("mutable b = [1, 2]\nb.push(3)\nconsole.log(b)\n"),
			Transfer::Fresh
		);
		assert_eq!(
			transfer_of_last_declaration(
				"function f = () => {\n\tlet a = [1]\n\tmutable b = a\n\tb.push(2)\n\tconsole.log(b)\n}\nf()\n"
			),
			Transfer::Move
		);
		assert_eq!(
			transfer_of_last_declaration(
				"let a = [1]\nmutable b = a\nb.push(2)\nconsole.log(a, b)\n"
			),
			Transfer::Copy
		);
		assert_eq!(
			transfer_of_last_declaration("let a = [1]\nlet b = a\nconsole.log(a, b)\n"),
			Transfer::Share
		);
		// a loop's `break` value is read from the place it names
		assert_eq!(
			transfer_of_last_declaration(
				"let a = [1]\nmutable b = loop { break a }\nb.push(2)\nconsole.log(a, b)\n"
			),
			Transfer::Copy
		);
	}

	#[test]
	fn places_are_copied_fresh_values_and_moves_are_not() {
		// read again after the copy: a copy
		assert!(copied(
			"let a = [1, 2]\nmutable b = a\nb.push(3)\nconsole.log(a, b)\n"
		));
		// a fresh value
		assert!(!copied("mutable b = [1, 2]\nb.push(3)\nconsole.log(b)\n"));
		// two immutable sides
		assert!(!copied("let a = [1, 2]\nlet b = a\nconsole.log(a, b)\n"));
		// a conditional value with a branch read from a mutable place
		assert!(copied(
			"mutable a = [1]\nlet c = true\nlet b = if c { a } else { [2] }\na.push(2)\nconsole.log(a, b)\n"
		));
	}

	#[test]
	fn the_last_use_of_a_local_is_moved() {
		let source = "function f = () => {\n\tmutable a = [1, 2]\n\ta.push(3)\n\tmutable b = a\n\tb.push(4)\n\tconsole.log(b)\n}\nf()\n";
		let (session, file) = crate::analyze_source(source);
		let tree = session.tree(file);
		let analysis = session.analysis(file);
		let moved = (0..tree.nodes.len())
			.map(NodeId::new)
			.any(|n| is_move(tree, analysis, n));
		assert!(moved, "the read of `a` in `mutable b = a` is a move");
	}
	#[test]
	fn explicit_copy_is_fresh_and_preserves_type_and_length() {
		let source = "let original = [1, 2]\nmutable duplicate = copy original\nconsole.log(original[0], duplicate[1])\n";
		let (session, file) = crate::analyze_source(source);
		assert!(
			session.diagnostics(file).is_empty(),
			"{:?}",
			session.diagnostics(file)
		);
		let tree = session.tree(file);
		let analysis = session.analysis(file);
		let mut found = false;
		for index in 0..tree.nodes.len() {
			let node = NodeId::new(index);
			if let View::Copy(inner) = syntax::view(tree, node) {
				found = true;
				assert_eq!(analysis.type_of(node), analysis.type_of(inner));
				assert!(!is_move(tree, analysis, inner));
				assert!(!copies(tree, analysis, node, true, true));
				assert!(place_root(tree, analysis, node).is_none());
			}
			if let View::Index { .. } = syntax::view(tree, node) {
				assert!(!analysis.has_flags(node, NodeFlags::INDEX_CHECK));
			}
		}
		assert!(found);
	}

	/// Collects `(is_move, is_storage_move, is_shared_symbol)` for every `View::Name`
	/// matching `target_name` inside the analyzed source.
	fn name_flags(source: &str, target_name: &str) -> Vec<(bool, bool, bool)> {
		let (session, file) = crate::analyze_source(source);
		let errors: Vec<_> = session
			.diagnostics(file)
			.iter()
			.filter(|d| d.severity == crate::Severity::Error)
			.collect();
		assert!(errors.is_empty(), "{errors:?}");
		let tree = session.tree(file);
		let analysis = session.analysis(file);
		let mut out = Vec::new();
		for index in 0..tree.nodes.len() {
			let node = NodeId::new(index);
			if let View::Name(name) = syntax::view(tree, node)
				&& tree.name(name) == target_name
				&& let Resolution::Local(symbol) = analysis.resolution(node)
			{
				out.push((
					is_move(tree, analysis, node),
					is_storage_move(tree, analysis, node),
					is_shared(analysis, symbol),
				));
			}
		}
		out
	}

	#[test]
	fn share_then_move_preserves_js_copy_and_grants_storage_move() {
		// Direct share-then-move: `values` shared with `saved` is NOT a JS `MOVE`,
		// IS a native `STORAGE_MOVE`, and both `values` and `saved` are marked shared.
		let source = "function f = () => {\n\tlet values = [1, 2]\n\tlet saved = values\n\tmutable changed = values\n\tchanged.push(3)\n\tconsole.log(saved, changed)\n}\nf()\n";
		let uses = name_flags(source, "values");
		assert_eq!(uses.len(), 2);
		assert_eq!(uses[0], (false, false, true)); // `let saved = values`
		assert_eq!(uses[1], (false, true, true)); // `mutable changed = values`

		// Transitive 3-hop chain (`a -> b -> c`, `a` stays live): `c` inherits `shared`.
		let chain = "function f = () => {\n\tlet a = [1, 2]\n\tlet b = a\n\tlet c = b\n\tmutable d = c\n\td.push(3)\n\tconsole.log(a, d)\n}\nf()\n";
		let c_uses = name_flags(chain, "c");
		assert_eq!(c_uses, vec![(false, true, true)]);

		// Pure exclusive dead chain (`a -> b -> c`, nothing else reads `a` or `b`):
		// neither `a` nor `b` is shared, so both JS `MOVE` and native `STORAGE_MOVE` apply.
		let exclusive = "function f = () => {\n\tlet a = [1, 2]\n\tlet b = a\n\tmutable c = b\n\tc.push(3)\n\tconsole.log(c)\n}\nf()\n";
		assert_eq!(name_flags(exclusive, "a"), vec![(true, true, false)]);
		assert_eq!(name_flags(exclusive, "b"), vec![(true, true, false)]);
	}

	#[test]
	fn recovered_categories_grant_expected_move_flags() {
		// 1. Recursive `Rec` type
		let rec = "type Node = { label: String, children: Array<Node> }\nfunction f = () => {\n\tlet leaf = Node { label = \"a\", children = [] }\n\tmutable moved = leaf\n\tconsole.log(moved.label)\n}\nf()\n";
		assert_eq!(name_flags(rec, "leaf"), vec![(true, true, false)]);

		// 2. Map literal entry value
		let map = "function f = () => {\n\tlet values = [1, 2]\n\tlet table: Map<String, Array<Integer>> = [(\"k\", values)]\n\tconsole.log(table.size)\n}\nf()\n";
		assert_eq!(name_flags(map, "values"), vec![(true, true, false)]);

		// 3. Bytes standalone dead local
		let bytes = "function f = () throws Utf8Error => {\n\tlet raw = Bytes.filled(64, 97)\n\tlet text = try String.fromUtf8(raw)\n\tconsole.log(text)\n}\ntry f()\n";
		assert_eq!(name_flags(bytes, "raw"), vec![(true, true, false)]);

		// 4. Pattern binding from fresh RHS vs from live immutable place
		let pat_fresh = "type Box = { items: Array<Integer> }\nfunction f = () => {\n\tlet { items } = Box { items = [1, 2] }\n\tmutable changed = items\n\tchanged.push(3)\n\tconsole.log(changed)\n}\nf()\n";
		assert_eq!(name_flags(pat_fresh, "items"), vec![(true, true, false)]);

		let pat_shared = "type Box = { items: Array<Integer> }\nfunction f = () => {\n\tlet box = Box { items = [1, 2] }\n\tlet { items } = box\n\tmutable changed = items\n\tchanged.push(3)\n\tconsole.log(box.items, changed)\n}\nf()\n";
		assert_eq!(name_flags(pat_shared, "items"), vec![(false, true, true)]);

		// 5. Escaping lambda vs borrowing local function through `use` alias
		let escaping = "function f = () => {\n\tlet source = [1, 2]\n\tmutable readers: GrowingArray<() => Integer> = []\n\treaders.push(() => source.length)\n\tmutable changed = source\n\tchanged.push(3)\n\tconsole.log(readers[0](), changed)\n}\nf()\n";
		let uses = name_flags(escaping, "source");
		assert_eq!(uses.last().copied(), Some((false, true, true)));

		let direct_alias = "function f = () => {\n\tlet source = Bytes.from([1, 2])\n\tuse alias = source\n\tfunction size = () => alias.length\n\tmutable changed = source\n\tconsole.log(size(), changed.length)\n}\nf()\n";
		let uses = name_flags(direct_alias, "source");
		assert_eq!(uses.last().copied(), Some((false, false, false)));

		let escaping_alias = "function f = () => {\n\tlet source = [1, 2]\n\tuse alias = source\n\tmutable readers: GrowingArray<() => Integer> = []\n\treaders.push(() => alias.length)\n\tmutable changed = source\n\tchanged.push(3)\n\tconsole.log(readers[0](), changed)\n}\nf()\n";
		let uses = name_flags(escaping_alias, "source");
		assert_eq!(uses.last().copied(), Some((false, true, true)));

		// 6. Unstored `??`: STORAGE_MOVE only (never logical MOVE)
		let fallback = "function f = (flag: Boolean): Integer => {\n\tlet present: Array<Integer>? = if flag { [1, 2] } else { none }\n\t(present ?? [0]).length\n}\nconsole.log(f(true))\n";
		assert_eq!(name_flags(fallback, "present"), vec![(false, true, false)]);

		// 7. Scalar-loaded earlier arg vs non-scalar earlier arg vs spread/element_view
		let scalar_arg = "function pair = (len: Integer, text: String) => console.log(len, text)\nfunction f = () throws Utf8Error => {\n\tlet bytes = Bytes.filled(40, 97)\n\tpair(bytes.length, try String.fromUtf8(bytes))\n}\ntry f()\n";
		let uses = name_flags(scalar_arg, "bytes");
		assert_eq!(uses.len(), 2);
		assert_eq!(uses[1], (true, true, false));

		let held_arg = "function f = () => {\n\tlet h = [1, 2]\n\tconsole.log(h, [h])\n}\nf()\n";
		let uses = name_flags(held_arg, "h");
		assert_eq!(uses.len(), 2);
		assert_eq!(uses[1], (false, false, false));

		let elem_arg = "function take = (x: Array<Integer>?, ys: Array<Array<Integer>>) => console.log(x, ys.length)\nfunction f = () => {\n\tlet xs = [[1, 2]]\n\ttake(xs.get(0), xs)\n}\nf()\n";
		let uses = name_flags(elem_arg, "xs");
		assert_eq!(uses.len(), 2);
		assert_eq!(uses[1], (false, false, false));

		// Boxed scalar unions (`Integer | Boolean`, `Int32 | Float64`) are NOT loaded scalars:
		// earlier field/index reads of them must keep the owner borrowed across later arguments.
		let boxed_union_arg = "type Holder = { value: Integer | Boolean }\nfunction f = (input: Integer | Boolean) => {\n\tlet h = Holder { value = input }\n\tconsole.log(h.value, do {\n\t\tmutable moved = h\n\t\tmoved.value = true\n\t\tmoved.value\n\t})\n}\nf(123)\n";
		let uses = name_flags(boxed_union_arg, "h");
		assert_eq!(uses.len(), 2);
		assert_eq!(uses[1], (false, false, false));

		let mixed_float_union_arg = "type Pair = { value: Float64 | Boolean }\nfunction f = (input: Float64 | Boolean) => {\n\tlet p = Pair { value = input }\n\tconsole.log(p.value, do {\n\t\tmutable moved = p\n\t\tmoved.value = true\n\t\tmoved.value\n\t})\n}\nf(1.5)\n";
		let uses = name_flags(mixed_float_union_arg, "p");
		assert_eq!(uses.len(), 2);
		assert_eq!(uses[1], (false, false, false));

		// 8. `when ... as` tracks subject owner root: live binding blocks both moves,
		//    dead binding allows moves, escaping lambda on binding shares subject.
		let when_live = "type Box = { items: Array<Integer> }\nfunction f = () => {\n\tlet box = Box { items = [1, 2] }\n\twhen box is { Box as { items } => {\n\t\tmutable changed = box\n\t\tchanged.items.push(3)\n\t\tconsole.log(items.length, changed.items.length)\n\t} }\n}\nf()\n";
		assert_eq!(
			name_flags(when_live, "box").last().copied(),
			Some((false, false, false))
		);

		let when_dead = "type Box = { items: Array<Integer> }\nfunction f = () => {\n\tlet box = Box { items = [1, 2] }\n\twhen box is { Box as { items } => {\n\t\tlet n = items.length\n\t\tmutable changed = box\n\t\tchanged.items.push(n)\n\t\tconsole.log(changed.items.length)\n\t} }\n}\nf()\n";
		assert_eq!(
			name_flags(when_dead, "box").last().copied(),
			Some((true, true, false))
		);

		let when_escaping = "type Box = { items: Array<Integer> }\nfunction f = () => {\n\tlet box = Box { items = [1, 2] }\n\tmutable readers: GrowingArray<() => Integer> = []\n\twhen box is { Box as whole => {\n\t\treaders.push(() => whole.items.length)\n\t\tmutable changed = box\n\t\tchanged.items.push(3)\n\t\tconsole.log(readers[0](), changed.items.length)\n\t} }\n}\nf()\n";
		assert_eq!(
			name_flags(when_escaping, "box").last().copied(),
			Some((false, true, true))
		);
		// a binding of the field `box.items` is a reference into the local
		// `box` the escaping closure doesn't copy (`MEM004`)
		let field_escaping = when_escaping
			.replace("Box as whole", "Box as { items }")
			.replace("whole.items", "items");
		let (session, file) = crate::analyze_source(&field_escaping);
		let codes: Vec<_> = (session.diagnostics(file).iter())
			.map(|diagnostic| diagnostic.code.id)
			.collect();
		assert_eq!(codes, ["MEM004"]);
	}

	/// Whether the value of the last declaration of a source is a temporary.
	fn last_declaration_is_temporary(source: &str) -> bool {
		let (session, file) = crate::analyze_source(source);
		let tree = session.tree(file);
		let analysis = session.analysis(file);
		let value = (0..tree.nodes.len())
			.rev()
			.map(NodeId::new)
			.find_map(|n| match syntax::view(tree, n) {
				View::Declaration {
					value: Some(value), ..
				} => Some(value),
				_ => None,
			})
			.expect("a declaration");
		is_temporary(tree, analysis, session.types(), value)
	}

	#[test]
	fn an_operand_is_a_temporary_or_borrowed() {
		let prelude = "type Item = { value: Integer }\nfunction make = (value: Integer): Item => Item { value }\nlet items = [make(1)]\nfunction first = (items: Array<Item>): Item in items throws IndexError => try items[0]\nlet pick: async (items: Array<Item>) => Item in items throws IndexError = first\nlet task = start make(9)\nmutable channel = std.concurrency.Channel<Item> { capacity = 1 }\n";
		for (value, temporary) in [
			("make(2)", true),
			("make(2).value", true),
			("(try first(items)).value", false),
			("Item { value = 3 }", true),
			("[make(4)]", true),
			("(make(5))", true),
			("items.map((item) => make(item.value))", true),
			("items.get(0)", false),
			("items", false),
			("if items.length > 0 { make(6) } else { make(7) }", true),
			(
				"if items.length > 0 { make(6) } else { items.get(0) ?? make(7) }",
				false,
			),
			("items.get(0) ?? make(8)", false),
			("if items.length > 0 { make(8) } else { none }", true),
			("if items.length > 0 { items } else { none }", false),
			("await task", true),
			("Task.all([task])", true),
			("Task.any([task])", true),
			("Task.settled([task])", true),
			("task", false),
			("channel.tryReceive()", true),
			("try await pick(items)", false),
			("try await (pick(items))", false),
			(
				"items.reduce((last, item) => make(last.value + item.value), make(0))",
				true,
			),
		] {
			let source = format!("{prelude}let value = {value}\nconsole.log(value, items)\n");
			assert_eq!(last_declaration_is_temporary(&source), temporary, "{value}");
		}
	}
}
