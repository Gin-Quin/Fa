//! The declarations by their place and their name, so that no lookup walks the whole program.

use rustc_hash::FxHashMap as HashMap;

use crate::check::Checker;
use crate::checked::Type;
use crate::generics::Template;

/// What holds a declaration: a type, or the scope of a file, a namespace or a block.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Home {
	Type(usize),
	Scope(usize),
}

impl Home {
	pub fn new(owner: Option<usize>, scope: usize) -> Self {
		owner.map_or(Self::Scope(scope), Self::Type)
	}
}

/// The first declaration of each kind. Another one with its name is an error, or an instance
/// of the same generic declaration.
#[derive(Default)]
pub(crate) struct Names<'tree> {
	functions: HashMap<(Home, &'tree str), usize>,
	types: HashMap<(Home, &'tree str), usize>,
	templates: HashMap<(Home, &'tree str), Template<'tree>>,
	/// The declaration of each named union and enumeration.
	owners: HashMap<Type, usize>,
}

impl<'tree> Names<'tree> {
	pub fn add_function(&mut self, home: Home, name: &'tree str, function: usize) {
		self.functions.entry((home, name)).or_insert(function);
	}

	pub fn add_type(&mut self, home: Home, name: &'tree str, position: usize) {
		self.types.entry((home, name)).or_insert(position);
	}

	pub fn add_template(&mut self, name: &'tree str, template: Template<'tree>) {
		let home = Home::new(template.owner, template.scope);
		self.templates.entry((home, name)).or_insert(template);
	}

	pub fn add_owner(&mut self, ty: Type, position: usize) {
		self.owners.entry(ty).or_insert(position);
	}

	pub fn function(&self, home: Home, name: &str) -> Option<usize> {
		self.functions.get(&(home, name)).copied()
	}

	pub fn declared_type(&self, home: Home, name: &str) -> Option<usize> {
		self.types.get(&(home, name)).copied()
	}

	pub fn template(&self, home: Home, name: &str) -> Option<Template<'tree>> {
		self.templates.get(&(home, name)).copied()
	}

	/// Follow an alias back to the type which owns a union's or enumeration's methods.
	pub fn owner(&self, ty: Type) -> Option<usize> {
		self.owners.get(&ty).copied()
	}

	pub fn has_templates(&self) -> bool {
		!self.templates.is_empty()
	}

	pub fn templates(&self) -> impl Iterator<Item = &Template<'tree>> {
		self.templates.values()
	}
}

impl Checker<'_> {
	/// Whether this type, or the current scope, already declares this name.
	pub(crate) fn is_declared(&self, owner: Option<usize>, name: &str) -> bool {
		let home = Home::new(owner, self.modules.current);
		self.names.function(home, name).is_some()
			|| self.names.declared_type(home, name).is_some()
			|| self.names.template(home, name).is_some()
	}
}
