//! The names of the module values that functions and observers can read or change. The checker asks
//! before it has checked every body, so the names come from the syntax. Another file can write
//! another name, or a path that ends with it.

use std::rc::Rc;

use fa_parser::{Name, Node, TypedSyntaxTree};
use rustc_hash::FxHashMap as HashMap;

use crate::check::Checker;
use crate::syntax::{self, Parameter};

/// The code that names a value, from the least to the most that it can do.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum NamedBy {
	/// Only observers of the top level. What they change is known where each one is declared.
	Observers,
	Functions,
}

impl Checker<'_> {
	/// The code that can designate a module value of this name, if any. Its body can use a local of
	/// the same name instead.
	pub(crate) fn named_by(&self, name: &str) -> Option<NamedBy> {
		let names = || function_names(self.tree, |name| self.text(name));
		(self.function_names.get_or_init(names)).get(name).copied()
	}
}

/// The names in the functions and in the observers of all the files, except those of their own
/// values. One that stands for another value names it too.
fn function_names<'tree>(
	tree: &'tree TypedSyntaxTree,
	text: impl Fn(Name) -> &'tree str,
) -> HashMap<&'tree str, NamedBy> {
	let mut written = Vec::new();
	let mut aliases = HashMap::<_, Vec<_>>::default();
	let files =
		(tree.nodes.iter().enumerate()).filter(|(_, node)| matches!(node, Node::Module { .. }));
	let roots = files.map(|(file, _)| (file, None::<Rc<Vec<_>>>, NamedBy::Functions));
	let mut pending: Vec<_> = roots.collect();
	while let Some((index, mut own, mut named_by)) = pending.pop() {
		match syntax::node(tree, index) {
			Node::ArrowFunction { signature, .. } => {
				let parameters = signature.parameters.iter();
				let parameters =
					parameters.filter_map(|&index| match syntax::parameter(tree, index) {
						Parameter::Typed { name, .. } | Parameter::Untyped(name) => {
							Some(text(name))
						}
						_ => None,
					});
				Rc::make_mut(own.get_or_insert_default()).extend(parameters);
				named_by = NamedBy::Functions;
			}
			Node::Watch { .. } | Node::Mount { .. } | Node::Derived { .. } if own.is_none() => {
				own.get_or_insert_default();
				named_by = NamedBy::Observers;
			}
			// The code of a component and of a task runs while the top level waits.
			Node::Component { .. } => {
				own.get_or_insert_default();
				named_by = NamedBy::Functions;
			}
			Node::Start { right }
				if matches!(
					syntax::node(tree, syntax::ungrouped(tree, *right)),
					Node::Do { .. }
				) =>
			{
				own.get_or_insert_default();
				named_by = NamedBy::Functions;
			}
			_ => {}
		}
		let path = syntax::path_names(tree, index).into_iter().map(&text);
		match &own {
			Some(own) => {
				let mut path = path.peekable();
				if path.peek().is_some_and(|root| !own.contains(root)) {
					written.extend(path.map(|name| (name, named_by)));
				}
			}
			None => {
				for (name, sources) in syntax::aliases(tree, index) {
					let known = aliases.entry(text(name)).or_default();
					known.extend(sources.into_iter().map(&text));
				}
			}
		}
		let around = own.clone();
		let mut iterated = None;
		if let Some(own) = &mut own
			&& let Node::For {
				pattern: Some(pattern),
				iterable,
				..
			} = syntax::node(tree, index)
		{
			Rc::make_mut(own).extend(syntax::binding_names(tree, *pattern).into_iter().map(&text));
			iterated = Some(*iterable);
		}
		for child in syntax::scoped_children(tree, index) {
			let own_there = if iterated == Some(child) {
				&around
			} else {
				&own
			};
			pending.push((child, own_there.clone(), named_by));
			if let Node::Let { name, .. }
			| Node::Mutable { name, .. }
			| Node::State { name, .. }
			| Node::Derived { name, .. }
			| Node::Use { name, .. } = syntax::node(tree, child)
				&& let Some(own) = &mut own
			{
				Rc::make_mut(own).push(text(*name));
			}
		}
	}
	let mut names = HashMap::default();
	while let Some((name, named_by)) = written.pop() {
		if names.get(name).copied() < Some(named_by) {
			names.insert(name, named_by);
			let sources = aliases.get(name).into_iter().flatten();
			written.extend(sources.map(|&source| (source, named_by)));
		}
	}
	names
}
