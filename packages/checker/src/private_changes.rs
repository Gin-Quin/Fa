//! The functions that change a private value of another file. Their signature has no word for it, so
//! a caller needs their body, and must know it before any body is checked. The names in the syntax
//! give more functions than needed, which costs a check in another order.

use fa_parser::{Name, Node, TypedSyntaxTree};
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

use crate::check::Checker;
use crate::syntax::{self, View};

impl Checker<'_> {
	/// Whether the function of this declaration can change a private value of another file.
	pub(crate) fn changes_elsewhere(&self, function: Name) -> bool {
		let functions = || functions_that_change(self.tree, |name| self.text(name));
		(self.changing_elsewhere.get_or_init(functions)).contains(&function)
	}
}

/// The functions that name, through any number of other ones, a function that changes a private
/// value of its own file.
fn functions_that_change<'tree>(
	tree: &'tree TypedSyntaxTree,
	text: impl Fn(Name) -> &'tree str,
) -> HashSet<Name> {
	let private = private_values(tree, &text);
	let mut found = HashSet::default();
	if private.is_empty() {
		return found;
	}
	let mut changing = Vec::new();
	let mut users = HashMap::<_, Vec<_>>::default();
	for index in 0..tree.nodes.len() {
		for (alias, sources) in syntax::aliases(tree, index) {
			for source in sources {
				users.entry(text(source)).or_default().push(alias);
			}
		}
		let name = match syntax::node(tree, index) {
			Node::Function { name, .. } => Some(*name),
			Node::ExportFunction { .. } => syntax::export(tree, index),
			_ => None,
		};
		let Some(name) = name else {
			continue;
		};
		let mut is_direct = false;
		for used in syntax::every_name(tree, index) {
			is_direct |= private.contains(text(used));
			users.entry(text(used)).or_default().push(name);
		}
		if is_direct && can_change(tree, index) {
			changing.push(text(name));
		}
	}
	while let Some(name) = changing.pop() {
		for &user in users.get(name).into_iter().flatten() {
			if found.insert(user) {
				changing.push(text(user));
			}
		}
	}
	found
}

fn private_values<'tree>(
	tree: &'tree TypedSyntaxTree,
	text: impl Fn(Name) -> &'tree str,
) -> HashSet<&'tree str> {
	let files = (0..tree.nodes.len()).map(|index| syntax::module(tree, index));
	let statements = files.flatten().map(|&index| syntax::node(tree, index));
	let names = statements.filter_map(|statement| match statement {
		Node::Mutable { name, .. } | Node::State { name, .. } => Some(text(*name)),
		_ => None,
	});
	names.collect()
}

/// Whether the signature says that the function changes something, or leaves it to the body.
fn can_change(tree: &TypedSyntaxTree, function: usize) -> bool {
	syntax::specialized_signature(tree, function).is_some_and(|signature| {
		!signature.mutations.is_empty()
			|| !signature.invalidations.is_empty()
			|| !matches!(syntax::view(tree, signature.body), View::Block(_))
	})
}
