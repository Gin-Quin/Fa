//! The functions whose signature has no word for all that they change: a private value of another
//! file, or what the event handlers of a component change. A caller needs their body, and must know
//! it before any body is checked. The names in the syntax give more functions than needed, which
//! costs a check in another order. A body that finds such a change without being among them is
//! refused.

use fa_parser::{Name, Node, TypedSyntaxTree};
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

use crate::check::Checker;
use crate::syntax::{self, View};

impl Checker<'_> {
	/// Whether the function of this declaration can change what its signature can't name.
	pub(crate) fn changes_unwritten(&self, function: Name) -> bool {
		let functions = || functions_that_change(self.tree, |name| self.text(name));
		(self.changing_unwritten.get_or_init(functions)).contains(&function)
	}
}

/// What the files declare that a signature can't name.
struct Unwritten<'tree> {
	/// The values that only their file can name.
	private: HashSet<&'tree str>,
	components: HashSet<&'tree str>,
	/// What runs event handlers: `@render` and its like, and the properties that hold a function.
	handlers: HashSet<&'tree str>,
	/// The names of the types and of the module values that hold a function. A renderer keeps there
	/// the handlers that it receives.
	functions: HashSet<&'tree str>,
	/// The names of the types and of the module values that hold a task. Its end can be that of a
	/// display, which runs the cleanup functions of the components.
	tasks: HashSet<&'tree str>,
}

/// The functions that make such a change, or that name one of them through any number of others.
/// A file can write the changes of its own private values, unlike those that call its functions.
fn functions_that_change<'tree>(
	tree: &'tree TypedSyntaxTree,
	text: impl Fn(Name) -> &'tree str,
) -> HashSet<Name> {
	let unwritten = Unwritten::read(tree, &text);
	let mut found = HashSet::default();
	if unwritten.private.is_empty() && unwritten.components.is_empty() {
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
		let names = syntax::every_name(tree, index).into_iter().map(&text);
		let names: Vec<_> = names.collect();
		if unwritten.runs_handlers(tree, index, &names, &text) {
			found.insert(name);
			changing.push(text(name));
		} else if names.iter().any(|name| unwritten.private.contains(name))
			&& can_change(tree, index)
		{
			changing.push(text(name));
		}
		for used in names {
			users.entry(used).or_default().push(name);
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

impl<'tree> Unwritten<'tree> {
	fn read(tree: &'tree TypedSyntaxTree, text: impl Fn(Name) -> &'tree str) -> Self {
		let mut found = Self {
			private: HashSet::default(),
			components: HashSet::default(),
			handlers: syntax::RENDERERS.into_iter().collect(),
			functions: names_of(tree, &text, syntax::holds_function_type),
			tasks: HashSet::default(),
		};
		let files = (0..tree.nodes.len()).map(|index| syntax::module(tree, index));
		for &index in files.flatten() {
			match syntax::node(tree, index) {
				Node::Mutable { name, .. } | Node::State { name, .. } => {
					found.private.insert(text(*name));
				}
				Node::Component { name, .. } => {
					let name = name.or_else(|| syntax::export(tree, index));
					found.components.extend(name.map(&text));
				}
				_ => {}
			}
			for &statement in syntax::component(tree, index).into_iter().flatten() {
				if let View::Property {
					name,
					type_expression,
					..
				} = syntax::view(tree, statement)
					&& found.is_function_type(tree, type_expression, &text)
				{
					found.handlers.insert(text(name));
				}
			}
		}
		if !found.components.is_empty() {
			let holds = |tree: &TypedSyntaxTree, index: usize| {
				let mut names = syntax::every_name(tree, index).into_iter();
				syntax::starts_task(tree, index) || names.any(|name| text(name) == "Task")
			};
			found.tasks = names_of(tree, &text, holds);
			found.tasks.insert("Task");
		}
		found
	}

	/// Whether a function is a part of this type, or of this parameter.
	fn is_function_type(
		&self,
		tree: &TypedSyntaxTree,
		index: usize,
		text: impl Fn(Name) -> &'tree str,
	) -> bool {
		let mut names = syntax::every_name(tree, index).into_iter();
		syntax::holds_function_type(tree, index)
			|| names.any(|name| self.functions.contains(text(name)))
	}

	/// Whether the function creates an instance, calls a handler that it received, or can end a task.
	fn runs_handlers(
		&self,
		tree: &TypedSyntaxTree,
		function: usize,
		names: &[&str],
		text: impl Fn(Name) -> &'tree str,
	) -> bool {
		let receives_handlers = || {
			let signature = syntax::specialized_signature(tree, function)?;
			let result = syntax::every_name(tree, signature.result_type?);
			let gives_elements =
				(result.into_iter()).any(|name| self.components.contains(text(name)));
			let mut parameters = signature.parameters.iter();
			let receives = parameters.any(|&index| self.is_function_type(tree, index, &text));
			Some(gives_elements && receives)
		};
		let sets = [&self.handlers, &self.functions, &self.tasks];
		let is_run = |name: &&str| sets.iter().any(|set| set.contains(name));
		names.iter().any(is_run)
			|| !self.tasks.is_empty() && syntax::starts_task(tree, function)
			|| receives_handlers() == Some(true)
	}
}

/// The names of the types and of the module values that hold something, through any number of others.
fn names_of<'tree>(
	tree: &'tree TypedSyntaxTree,
	text: impl Fn(Name) -> &'tree str,
	holds: impl Fn(&TypedSyntaxTree, usize) -> bool,
) -> HashSet<&'tree str> {
	let mut found = HashSet::default();
	let mut unknown = Vec::new();
	for index in 0..tree.nodes.len() {
		if let Node::Type { expression, .. } | Node::ExportType { expression, .. } =
			syntax::node(tree, index)
		{
			let name = syntax::block_declaration(tree, index).or(syntax::export(tree, index));
			let name = text(name.expect("a type has a name"));
			if holds(tree, *expression) {
				found.insert(name);
			}
			unknown.push((name, syntax::every_name(tree, *expression)));
		}
		if let Node::Mutable { name, .. } | Node::State { name, .. } = syntax::node(tree, index) {
			let name = text(*name);
			if holds(tree, index) {
				found.insert(name);
			}
			unknown.push((name, syntax::every_name(tree, index)));
		}
		let aliases = syntax::aliases(tree, index).into_iter();
		unknown.extend(aliases.map(|(alias, sources)| (text(alias), sources)));
	}
	loop {
		let known = found.len();
		unknown.retain(|(name, parts)| {
			let holds = parts.iter().any(|&part| found.contains(text(part)));
			found.extend(holds.then_some(*name));
			!holds
		});
		if found.len() == known {
			return found;
		}
	}
}

/// Whether the signature says that the function changes something, or leaves it to the body.
fn can_change(tree: &TypedSyntaxTree, function: usize) -> bool {
	syntax::specialized_signature(tree, function).is_some_and(|signature| {
		!signature.mutations.is_empty()
			|| !signature.invalidations.is_empty()
			|| !matches!(syntax::view(tree, signature.body), View::Block(_))
	})
}
