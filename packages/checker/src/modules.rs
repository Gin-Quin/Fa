//! A declaration is identified by its source name, including the file offset.
//! Each file has its own table. Looking through the folder tree only exposes
//! the one declaration whose name is supplied by the file.

use std::collections::HashMap;
use std::path::Path;

use fa_codebase_parser::{Codebase, Entry, FileKind, Root};
use fa_parser::{Name, TypedSyntaxTree};

use crate::check::{Checker, is_test_file};
use crate::codes;
use crate::entry::Role;
use crate::syntax::{self, View};

#[derive(Default)]
struct Scope<'tree> {
	names: HashMap<&'tree str, Name>,
}

pub struct Modules<'tree> {
	codebase: Option<&'tree Codebase>,
	single: &'tree str,
	exports: Vec<Option<Name>>,
	scopes: Vec<Scope<'tree>>,
	owners: HashMap<Name, usize>,
	current: usize,
}

impl<'tree> Modules<'tree> {
	pub fn single(file: &'tree str) -> Self {
		Self {
			codebase: None,
			single: file,
			exports: vec![None],
			scopes: vec![Scope::default()],
			owners: HashMap::new(),
			current: 0,
		}
	}

	pub fn project(codebase: &'tree Codebase) -> Self {
		Self {
			codebase: Some(codebase),
			exports: vec![None; codebase.files.len()],
			scopes: codebase.files.iter().map(|_| Scope::default()).collect(),
			..Self::single("")
		}
	}

	pub fn name(&self, tree: &'tree TypedSyntaxTree, name: Name) -> &'tree str {
		let file = tree.source_map.file_index(name.start as usize);
		if self.exports[file] != Some(name) {
			return tree.name(name);
		}
		if let Some(codebase) = self.codebase {
			return &codebase.files[file].name;
		}
		Path::new(self.single)
			.file_stem()
			.and_then(|name| name.to_str())
			.unwrap_or("main")
	}

	pub fn role(&self) -> Role {
		let Some(codebase) = self.codebase else {
			return Role::Standalone;
		};
		let file = &codebase.files[self.current];
		match file.kind {
			FileKind::Program if file.root == Root::Application => Role::Application,
			FileKind::Program => Role::Standalone,
			FileKind::Configuration(_) => Role::Configuration,
			_ => Role::Module,
		}
	}

	pub fn exported(&self) -> Option<Name> {
		self.exports[self.current]
	}

	pub fn is_test(&self) -> bool {
		match self.codebase {
			Some(codebase) => codebase.files[self.current].kind == FileKind::Test,
			None => is_test_file(self.single),
		}
	}

	pub fn owns(&self, name: Name) -> bool {
		self.owners.get(&name) == Some(&self.current)
	}

	pub fn lookup(&self, name: &str) -> Option<Name> {
		if let Some(&declaration) = self.scopes[self.current].names.get(name) {
			return Some(declaration);
		}
		match self.codebase?.lookup(self.current, name)? {
			Entry::File(file) => self.exports[file],
			Entry::Folder(_) => None,
		}
	}

	fn bind(&mut self, text: &'tree str, declaration: Name) {
		self.owners.insert(declaration, self.current);
		self.scopes[self.current]
			.names
			.entry(text)
			.or_insert(declaration);
	}
}

impl<'tree> Checker<'tree> {
	pub fn declare_modules(&mut self, roots: &[usize], entry: usize) {
		let project = self.modules.codebase;
		if let Some(project) = project {
			for diagnostic in &project.diagnostics {
				if diagnostic.file == entry
					&& diagnostic.code == "MOD001"
					&& project.files[entry].kind == FileKind::Program
				{
					continue;
				}
				self.error(
					diagnostic.code,
					&diagnostic.message,
					self.span(roots[diagnostic.file]),
				);
			}
		}
		for (file, &root) in roots.iter().enumerate() {
			self.modules.current = file;
			let statements = syntax::module(self.tree, root);
			let module =
				project.is_some_and(|project| project.files[file].kind == FileKind::Module);
			self.declare_scope(
				statements,
				module || matches!(self.modules.role(), Role::Application | Role::Configuration),
			);
			if module && self.modules.exports[file].is_none() {
				self.error(codes::EXPORT_COUNT, "This module needs one export. Write `export = value`, `export function = …` or `export type = …`", self.span(root));
			}
		}
		self.modules.current = entry;
	}

	fn declare_scope(&mut self, statements: &'tree [usize], module: bool) {
		for &index in statements {
			if let Some(name) = syntax::export(self.tree, index) {
				let file = self.modules.current;
				if self.modules.exports[file].is_some() {
					self.error(
						codes::EXPORT_COUNT,
						"This file already has an export. Group related declarations in an exported namespace",
						name.span(),
					);
					continue;
				}
				self.modules.exports[file] = Some(name);
			}
			let name = match syntax::view(self.tree, index) {
				View::Function { name, .. }
				| View::TypeDeclaration { name, .. }
				| View::Declaration { name, .. }
				| View::Later(_, Some(name)) => name,
				_ => {
					if module {
						self.error(
							codes::MODULE_STATEMENT,
							"Only declarations belong in a module. Put this statement inside a function",
							self.span(index),
						);
					}
					continue;
				}
			};
			self.modules.bind(self.text(name), name);
			if let View::Declaration { kind, .. } = syntax::view(self.tree, index) {
				let required = module || syntax::export(self.tree, index).is_some();
				self.globals.register(name, index, kind, required);
			}
		}
		self.declare_functions(statements);
	}

	pub fn duplicate_declaration(&self, text: &str) -> bool {
		self.functions.iter().any(|entry| {
			entry.owner.is_none() && self.modules.owns(entry.declaration) && entry.name == text
		}) || self
			.declared_types
			.iter()
			.any(|ty| self.modules.owns(ty.name) && self.text(ty.name) == text)
	}

	/// Re-evaluate a field default among the declarations where it was written.
	pub fn in_source<T>(&mut self, index: usize, f: impl FnOnce(&mut Self) -> T) -> T {
		let file = self.tree.source_map.file_index(self.span(index).start);
		let saved = std::mem::replace(&mut self.modules.current, file);
		let result = f(self);
		self.modules.current = saved;
		result
	}

	/// A dependency may need its own signature or body checked immediately.
	pub fn in_declaration<T>(&mut self, name: Name, f: impl FnOnce(&mut Self) -> T) -> T {
		let saved = self.modules.current;
		let method = self.method_owner.take();
		if let Some(&owner) = self.modules.owners.get(&name) {
			self.modules.current = owner;
		}
		let result = f(self);
		self.modules.current = saved;
		self.method_owner = method;
		result
	}

	/// Keep source names when possible and disambiguate duplicate file-local helpers.
	pub fn function_label(&self, index: usize) -> String {
		let name = self.functions[index].name;
		if !fa_codebase_parser::codebase::is_identifier(name)
			|| self.functions[..index]
				.iter()
				.any(|function| function.name == name)
		{
			format!("%function{index}")
		} else {
			name.to_owned()
		}
	}
}
