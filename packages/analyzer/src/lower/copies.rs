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

use crate::analysis::{Analysis, NodeFlags};
use crate::ids::{DeclKey, NodeId, SymbolId};
use crate::symbols::{Resolution, SymbolKind};
use crate::syntax::{self, View};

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
	let View::Access { target, .. } = syntax::view(tree, callee) else {
		return None;
	};
	let path = crate::builtins::get(id).path;
	let (owner, method) = path.split_once('#')?;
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

/// Whether the place at a root may change later: [`is_mutable_place`], or
/// an `export mutable` value of another file.
pub fn is_mutable_root(analysis: &Analysis, root: PlaceRoot) -> bool {
	match root {
		PlaceRoot::Local(symbol) => is_mutable_place(analysis, symbol),
		PlaceRoot::Module(key) => analysis.mutable_imports.contains(&key),
	}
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
	let mut borrowed = value;
	while let View::Try(inner) | View::Group(inner) = syntax::view(tree, borrowed) {
		borrowed = inner;
	}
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
}
