//! A path crosses folder and explicit namespaces until the first declaration
//! with a type. Any remaining steps are ordinary field or method access.

use fa_codebase_parser::Entry;
use fa_parser::{Name, SourceSpan};

use super::{Binding, Modules, Symbol, Unavailable};
use crate::check::Checker;
use crate::checked::FunctionId;
use crate::codes;
use crate::entry::Role;
use crate::identity::identity;
use crate::names::Home;
use crate::scopes::Body;
use crate::syntax::{self, Alias, BindingPattern, View};

#[derive(Clone, Copy)]
pub(crate) enum Reference {
	Value(Name),
	Function(FunctionId),
	Type(usize),
	/// The function `std.time.sleep`.
	Sleep,
}

/// A forward alias can hide a prelude name. Exhaust local declarations
/// and explicit paths before using the prelude or reporting missing declarations.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AliasPass {
	Declarations,
	Prelude,
	Report,
}

impl Modules<'_> {
	fn path_root(&self, name: &str, alias: Option<usize>) -> Option<Symbol> {
		self.resolve_except(name, alias)
			.or_else(|| (name == "std").then_some(Symbol::Standard))
	}

	fn namespace(&self, symbol: Symbol) -> bool {
		match symbol {
			Symbol::Refused | Symbol::Local(_) | Symbol::Unavailable(_) | Symbol::Sleep => false,
			Symbol::Folder(_) | Symbol::Standard | Symbol::Time => true,
			Symbol::Declaration(name) => self.namespaces.contains_key(&name),
		}
	}

	pub fn names_namespace(&self, text: &str) -> bool {
		self.path_root(text, None)
			.is_some_and(|symbol| self.namespace(symbol))
	}

	pub fn names_sleep(&self, text: &str) -> bool {
		self.resolve(text) == Some(Symbol::Sleep)
	}

	fn inside(&self, namespace: usize) -> bool {
		let mut scope = Some(self.current);
		while let Some(index) = scope {
			if index == namespace {
				return true;
			}
			scope = self.scopes[index].parent;
		}
		false
	}

	fn member(&self, symbol: Symbol, name: &str) -> Option<Symbol> {
		match symbol {
			Symbol::Refused | Symbol::Local(_) | Symbol::Unavailable(_) | Symbol::Sleep => None,
			Symbol::Time if name == "sleep" => Some(Symbol::Sleep),
			Symbol::Time => {
				let library = self.codebase.standard()?;
				let Entry::Folder(folder) = self.codebase.member(library, "time")? else {
					return None;
				};
				self.entry_symbol(self.codebase.member(folder, name)?)
			}
			Symbol::Standard if name == "time" => Some(Symbol::Time),
			Symbol::Standard if name == "package" => {
				let file = self.loaded[self.file()];
				self.entry_symbol(Entry::File(self.codebase.settings(file)?))
			}
			Symbol::Standard => {
				let written = self.codebase.standard();
				let written = written.and_then(|library| self.codebase.member(library, name));
				if let Some(entry) = written {
					return self.entry_symbol(entry);
				}
				let feature = match name {
					"c" => "`std.c`",
					"concurrency" => "`std.concurrency`",
					_ => return None,
				};
				Some(Symbol::Unavailable(Unavailable::Later(syntax::later(
					feature, 7,
				))))
			}
			Symbol::Folder(folder) => self.entry_symbol(self.codebase.member(folder, name)?),
			Symbol::Declaration(namespace) => {
				let scope = *self.namespaces.get(&namespace)?;
				if name.starts_with('#') && !self.inside(scope) {
					return None;
				}
				self.declared(scope, name)
			}
		}
	}
}

impl<'tree> Checker<'tree> {
	fn reference(&self, name: Name) -> Reference {
		let home = Home::Scope(self.modules.scope_of(name));
		let text = self.text(name);
		let function = self.names.function(home, text);
		let function = function.filter(|&position| self.functions[position].declaration == name);
		if let Some(position) = function {
			return Reference::Function(FunctionId(position as u32));
		}
		let declared = self.names.declared_type(home, text);
		(declared.filter(|&position| self.declared_types[position].name == name))
			.map_or(Reference::Value(name), Reference::Type)
	}

	fn path(
		&self,
		body: Option<&Body>,
		operands: &[usize],
		alias: Option<usize>,
	) -> Result<Option<(Symbol, usize)>, Name> {
		let Some(&first) = operands.first() else {
			return Ok(None);
		};
		let Some(start) = syntax::identifier(self.tree, first) else {
			return Ok(None);
		};
		let text = self.text(start);
		if body.is_some_and(|b| b.lookup(text).is_some()) {
			return Ok(None);
		}
		let mut symbol = match self.modules.path_root(text, alias) {
			None | Some(Symbol::Local(_)) => return Ok(None),
			Some(symbol) => symbol,
		};
		for (index, &operand) in operands.iter().enumerate().skip(1) {
			if !self.modules.namespace(symbol) {
				return Ok(Some((symbol, index)));
			}
			let Some(name) = syntax::identifier(self.tree, operand) else {
				return Ok(None);
			};
			let text = self.text(name);
			symbol = self.modules.member(symbol, text).ok_or(name)?;
		}
		Ok(Some((symbol, operands.len())))
	}

	fn missing_member(&mut self, name: Name) {
		let text = self.text(name);
		let (code, message) = if text.starts_with('#') {
			(
				codes::PRIVATE_NAMESPACE_MEMBER,
				format!("The member `{text}` is private to its namespace"),
			)
		} else {
			(
				codes::UNDECLARED,
				format!("This namespace has no member named `{text}`"),
			)
		};
		self.error(code, message, name.span());
	}

	/// A missing first component can suggest a path, but must never cause a
	/// module to be loaded. A preceding local may still supply a block alias.
	fn unbound_root(&self, body: Option<&Body>, index: usize) -> Option<Name> {
		let name = match syntax::view(self.tree, index) {
			View::Access(operands) => syntax::identifier(self.tree, *operands.first()?)?,
			View::Name(name) => name,
			_ => return None,
		};
		let text = self.text(name);
		(!body.is_some_and(|body| body.lookup(text).is_some())
			&& !self.modules.has_binding(text)
			&& crate::check::prelude_level(text).is_none()
			&& self.bound_type(text).is_none())
		.then_some(name)
	}

	pub(crate) fn suggest_type_path(&mut self, index: usize) -> bool {
		self.unbound_root(None, index)
			.is_some_and(|name| self.suggest_module(self.text(name), name.span()))
	}

	pub(crate) fn unknown_alias_source(&mut self, body: Option<&Body>, index: usize) -> bool {
		let Some(name) = self.unbound_root(body, index) else {
			return false;
		};
		let text = self.text(name);
		if !self.suggest_module(text, name.span()) {
			self.error(
				codes::UNDECLARED,
				format!("`{text}` is not declared"),
				name.span(),
			);
		}
		true
	}

	fn unavailable(&mut self, feature: Unavailable, span: SourceSpan) {
		match feature {
			Unavailable::Later(feature) => self.later(feature, span),
			Unavailable::OnPage(file) => {
				let module = &self.modules.codebase.files[file].module;
				let message = format!(
					"A page has no `std.{}`: use another target",
					module.replace('/', ".")
				);
				self.error(codes::UNAVAILABLE_ON_PAGE, message, span);
			}
		}
	}

	fn refuse_path(&mut self, feature: Unavailable, operands: &[usize], len: usize) {
		let span = SourceSpan::new(
			self.span(operands[0]).start,
			self.span(operands[len - 1]).end,
		);
		self.unavailable(feature, span);
	}

	/// The outer option distinguishes a diagnostic from an ordinary local access.
	pub fn qualified(
		&mut self,
		body: Option<&Body>,
		operands: &[usize],
	) -> Option<Option<(Reference, usize)>> {
		let Some(&first) = operands.first() else {
			return Some(None);
		};
		if let Some(owner) = self.applied_owner(body, first) {
			let (ty, len) = self.nested_path(owner, operands, 1, false);
			return Some(Some((Reference::Type(ty), len)));
		}
		let Some(name) = syntax::identifier(self.tree, first) else {
			return Some(None);
		};
		let text = self.text(name);
		if body.is_some_and(|body| body.lookup(text).is_some()) {
			return Some(None);
		}
		if self.modules.refused(text) {
			return None;
		}
		if !self.modules.names_namespace(text) {
			if let Some(owner) = self.declared_type(text) {
				let (ty, len) = self.nested_path(owner, operands, 1, text == "Self");
				if len > 1 {
					return Some(Some((Reference::Type(ty), len)));
				}
			}
			return Some(None);
		}
		let path = match self.path(body, operands, None) {
			Ok(path) => path,
			Err(name) => {
				self.missing_member(name);
				return None;
			}
		};
		let Some((symbol, len)) = path else {
			return Some(None);
		};
		if let Symbol::Unavailable(feature) = symbol {
			self.refuse_path(feature, operands, len);
			return None;
		}
		if symbol == Symbol::Refused {
			return None;
		}
		if symbol == Symbol::Sleep {
			return Some(Some((Reference::Sleep, len)));
		}
		if let Symbol::Declaration(declaration) = symbol
			&& !self.modules.namespace(symbol)
		{
			let reference = self.reference(declaration);
			if let Reference::Type(owner) = reference {
				let (ty, len) = self.nested_path(owner, operands, len, false);
				return Some(Some((Reference::Type(ty), len)));
			}
			return Some(Some((reference, len)));
		}
		self.error(
			codes::TYPE_VALUE_CONTEXT,
			"A namespace has no value. Select one of its members",
			self.span(operands[len - 1]),
		);
		None
	}

	/// Consume the nested types after a module or type name. A remaining
	/// suffix can be an enumeration member, function, or ordinary field.
	pub(crate) fn nested_path(
		&self,
		mut owner: usize,
		operands: &[usize],
		mut len: usize,
		mut lexical: bool,
	) -> (usize, usize) {
		while let Some(&index) = operands.get(len)
			&& let Some(name) = syntax::identifier(self.tree, index)
		{
			let text = self.text(name);
			let next = self.nested_type(owner, text).or_else(|| {
				if lexical {
					self.declared_type(text)
						.filter(|&id| self.declared_types[id].parent.is_some())
				} else {
					None
				}
			});
			let Some(next) = next else { break };
			owner = next;
			len += 1;
			lexical = false;
		}
		(owner, len)
	}

	/// The declaration that a path starts with, and how many names it takes.
	pub(crate) fn static_path(
		&self,
		body: Option<&Body>,
		operands: &[usize],
	) -> Option<(Name, usize)> {
		match self.path(body, operands, None).ok()?? {
			(Symbol::Declaration(name), len) => Some((name, len)),
			_ => None,
		}
	}

	pub fn referenced_declaration(&self, body: Option<&Body>, index: usize) -> Option<Name> {
		let single = [syntax::ungrouped(self.tree, index)];
		let operands = match syntax::view(self.tree, index) {
			View::Access(operands) => operands,
			View::Name(_) => &single,
			_ => return None,
		};
		self.referenced_path(body, operands).flatten()
	}

	/// A declaration names a candidate directly. A longer path can
	/// name a nested type. A folder or invalid path cannot name either.
	pub fn referenced_path(&self, body: Option<&Body>, operands: &[usize]) -> Option<Option<Name>> {
		match self.path(body, operands, None).ok()? {
			Some((Symbol::Declaration(name), len)) if len == operands.len() => Some(Some(name)),
			Some((
				Symbol::Folder(_)
				| Symbol::Standard
				| Symbol::Time
				| Symbol::Sleep
				| Symbol::Unavailable(_),
				_,
			)) => None,
			_ => Some(None),
		}
	}

	pub fn referenced_function(&self, body: &Body, index: usize) -> Option<FunctionId> {
		let name = self.referenced_declaration(Some(body), index)?;
		match self.reference(name) {
			Reference::Function(id) => Some(id),
			_ => None,
		}
	}

	pub fn is_alias(&self, index: usize) -> bool {
		self.modules.resolved_aliases.contains(&index)
	}

	/// Declare aliases only after file exports and namespace tables exist.
	/// The right-hand side can refer to an outer name with the same spelling.
	pub(crate) fn resolve_aliases(&mut self) {
		let pending = std::mem::take(&mut self.modules.aliases);
		self.aliases_in(pending, None);
	}

	fn aliases_in(&mut self, mut pending: Vec<(usize, usize)>, body: Option<&Body>) {
		for &(scope, index) in &pending {
			if let Some((alias, _)) = syntax::alias(self.tree, index) {
				for name in self.alias_names(alias) {
					let text = self.text(name);
					self.modules.scopes[scope].alias_names.insert(text, index);
				}
			}
		}
		for pass in [AliasPass::Declarations, AliasPass::Prelude] {
			while !pending.is_empty() {
				let before = pending.len();
				pending.retain(|&(scope, index)| {
					self.modules.current = scope;
					!self.bind_alias(index, body, pass)
				});
				if before == pending.len() {
					break;
				}
			}
		}
		// Once namespace aliases have settled, a suffix below a value
		// designates storage. Register it before reporting missing members
		// so another alias can select it, even in a different file.
		if body.is_none() {
			pending.retain(|&(scope, index)| {
				self.modules.current = scope;
				let Some((alias, source)) = syntax::alias(self.tree, index) else { return true };
				let single = [syntax::ungrouped(self.tree, source)];
				let operands = match syntax::view(self.tree, source) {
					View::Access(operands) => operands,
					View::Name(_) => &single,
					_ => &[],
				};
				if !operands.is_empty() && !matches!(
					self.path(None, operands, Some(index)),
					Ok(Some((Symbol::Declaration(name), _))) if !self.modules.namespace(Symbol::Declaration(name)) && matches!(self.reference(name), Reference::Value(_))
				) {
					return true;
				}
				let required = self.modules.scopes[scope].parent.is_some()
					|| self.modules.role() != Role::Standalone;
				self.register_reference(index, self.alias_names(alias), required);
				false
			});
		}
		// An `@if` or an `@for` that waits can still declare what these name.
		if body.is_none() && !self.modules.pending.is_empty() {
			self.modules.aliases = pending;
			return;
		}
		for (scope, index) in pending {
			self.modules.current = scope;
			if !self.bind_alias(index, body, AliasPass::Report)
				&& body.is_none()
				&& let Some((alias, _)) = syntax::alias(self.tree, index)
			{
				let required = self.modules.scopes[scope].parent.is_some()
					|| self.modules.role() != Role::Standalone;
				self.register_reference(index, self.alias_names(alias), required);
			}
		}
	}

	fn bind_alias(&mut self, index: usize, body: Option<&Body>, pass: AliasPass) -> bool {
		self.modules.crossed.replace(Some(Vec::new()));
		let is_bound = self.read_alias(index, body, pass);
		self.modules.crossed.take();
		is_bound
	}

	fn read_alias(&mut self, index: usize, body: Option<&Body>, pass: AliasPass) -> bool {
		let report = pass == AliasPass::Report;
		let Some((alias, right)) = syntax::alias(self.tree, index) else {
			return false;
		};
		let single = [syntax::ungrouped(self.tree, right)];
		let operands = match syntax::view(self.tree, right) {
			View::Access(operands) => operands,
			View::Name(_) => &single,
			_ => return false,
		};
		let symbol = match self.path(body, operands, Some(index)) {
			Ok(Some((
				Symbol::Standard | Symbol::Time | Symbol::Sleep | Symbol::Unavailable(_),
				_,
			))) if pass == AliasPass::Declarations => {
				return false;
			}
			Ok(Some((symbol @ (Symbol::Unavailable(_) | Symbol::Refused), len))) => {
				if let Symbol::Unavailable(feature) = symbol {
					self.refuse_path(feature, operands, len);
				}
				self.refused_alias(alias);
				self.modules.resolved_aliases.insert(index);
				return true;
			}
			// Block locals are available only when we reach the statement.
			Ok(None)
				if report
					&& body.is_none()
					&& !syntax::identifier(self.tree, operands[0]).is_some_and(|name| {
						self.modules.scopes[self.modules.current]
							.alias_names
							.contains_key(self.text(name))
					})
					&& self.unknown_alias_source(None, right) =>
			{
				self.refused_alias(alias);
				self.modules.resolved_aliases.insert(index);
				return true;
			}
			Ok(Some((symbol, len))) if len == operands.len() => symbol,
			Err(name) if report => {
				self.missing_member(name);
				self.refused_alias(alias);
				self.modules.resolved_aliases.insert(index);
				return true;
			}
			_ => return false,
		};
		if let Symbol::Declaration(name) = symbol
			&& !self.modules.namespace(symbol)
			&& !self.generic_declaration(name)
			&& matches!(self.reference(name), Reference::Value(_))
			&& !self.modules.is_member(name)
			&& self.tree.source_map.file_index(name.start as usize) == self.modules.file()
			&& self.modules.exported() != Some(name)
		{
			return false;
		}
		match alias {
			Alias::Name(name) => self.alias_symbol(name, self.crossing(symbol)),
			Alias::Pattern(pattern) if self.modules.namespace(symbol) => {
				let mut bindings = Vec::new();
				if !self.alias_members(pattern, symbol, report, &mut bindings) {
					return false;
				}
				for (name, binding) in bindings {
					self.alias_symbol(name, binding);
				}
			}
			_ => return false,
		}
		self.modules.resolved_aliases.insert(index);
		true
	}

	fn alias_names(&self, alias: Alias) -> Vec<Name> {
		match alias {
			Alias::Name(name) => vec![name],
			Alias::Pattern(pattern) => syntax::binding_names(self.tree, pattern),
		}
	}

	/// Uses of a refused alias should not give further missing-name errors.
	fn refused_alias(&mut self, alias: Alias) {
		for name in self.alias_names(alias) {
			self.alias_symbol(name, Symbol::Refused.into());
		}
	}

	/// The symbol with the files that its path crossed.
	fn crossing(&self, symbol: Symbol) -> Binding {
		let files = self.modules.crossed.borrow().clone();
		Binding {
			symbol,
			files: files.unwrap_or_default(),
		}
	}

	fn alias_symbol(&mut self, name: Name, binding: Binding) {
		// The alias has its own visibility. The symbol it names keeps
		// the declaration scope used to check its definition.
		let owner = self.modules.current;
		if self.modules.scopes[owner].block.is_none() {
			self.modules.owners.insert(name, owner);
		}
		self.valid_name(name);
		self.check_binding(name);
		let text = self.text(name);
		let scope = &mut self.modules.scopes[self.modules.current];
		if scope.names.insert(text, binding).is_some() {
			self.error(
				codes::DECLARED_TWICE,
				format!("`{text}` is already declared in this scope"),
				name.span(),
			);
		}
	}

	/// Resolve a whole pattern before binding any name. A later alias can
	/// supply a missing member, including one in a nested pattern.
	fn alias_members(
		&mut self,
		pattern: usize,
		symbol: Symbol,
		report: bool,
		bindings: &mut Vec<(Name, Binding)>,
	) -> bool {
		let span = self.span(pattern);
		let BindingPattern::Object(fields, None) = syntax::binding_pattern(self.tree, pattern)
		else {
			if !report {
				return false;
			}
			self.error(
				codes::TYPE_MISMATCH,
				"Select namespace members by name",
				span,
			);
			return true;
		};
		let crossed = self.modules.crossed.borrow().clone();
		for field in fields {
			self.modules.crossed.replace(crossed.clone());
			let text = self.text(field.name);
			let member = match self.modules.member(symbol, text) {
				Some(member) => member,
				None if !report => return false,
				None => {
					self.missing_member(field.name);
					Symbol::Refused
				}
			};
			if !report
				&& (matches!(member, Symbol::Unavailable(_) | Symbol::Refused)
					|| field.default.is_some())
			{
				return false;
			}
			if matches!(member, Symbol::Unavailable(_) | Symbol::Refused) {
				if let Symbol::Unavailable(feature) = member {
					self.unavailable(feature, field.name.span());
				}
				let alias = field
					.nested
					.map(Alias::Pattern)
					.unwrap_or_else(|| Alias::Name(field.alias.unwrap_or(field.name)));
				self.refused_alias(alias);
			} else if let Some(default) = field.default {
				self.error(
					codes::TYPE_MISMATCH,
					"An alias needs no default",
					self.span(default),
				);
			} else if let Some(nested) = field.nested {
				if self.nested(span, 1, |checker| {
					Some(checker.alias_members(nested, member, report, bindings))
				}) == Some(false)
				{
					return false;
				}
			} else {
				bindings.push((field.alias.unwrap_or(field.name), self.crossing(member)));
			}
		}
		true
	}

	/// Types, predicates and aliases in a block have lexical scope and do not allocate runtime locals.
	pub fn with_declarations<T>(
		&mut self,
		body: &mut Body<'tree>,
		statements: &[usize],
		check: impl FnOnce(&mut Self, &mut Body<'tree>) -> T,
	) -> T {
		let Some(&first) = statements.iter().find(|&&index| {
			syntax::alias(self.tree, index).is_some()
				|| syntax::block_declaration(self.tree, index).is_some()
		}) else {
			return check(self, body);
		};
		let saved = self.modules.current;
		let is_declaration = |&index: &usize| syntax::block_declaration(self.tree, index).is_some();
		let declarations: Vec<_> = statements.iter().copied().filter(is_declaration).collect();
		let mut around = Vec::new();
		let mut types = Vec::new();
		for &index in &declarations {
			types.extend(self.read_reflected(body, index));
			around.extend(self.locals_around(body, index));
		}
		let key = identity((self.context_identity(), types));
		let key = (self.caller, first, key);
		if let Some(&scope) = self.modules.blocks.get(&key) {
			self.modules.current = scope;
		} else {
			let bounds = SourceSpan::new(
				self.span(statements[0]).start,
				self.span(statements[statements.len() - 1]).end,
			);
			let identity = self.generated_identity();
			let bindings = self.generics.active.clone();
			let scope = self.modules.block(bounds, identity, bindings);
			self.modules.blocks.insert(key, scope);
			self.modules.current = scope;
			self.once(None, |checker| {
				let first_type = checker.declared_types.len();
				let first_function = checker.functions.len();
				for &index in statements {
					if let Some(name) = syntax::block_declaration(checker.tree, index) {
						checker.bind_declaration(name);
						checker.declare_functions(&[index]);
						if let View::Static { .. } = syntax::view(checker.tree, index) {
							checker.declare_static(scope, name, index);
						}
					}
				}
				let pending = statements
					.iter()
					.copied()
					.filter(|&index| syntax::alias(checker.tree, index).is_some())
					.map(|index| (scope, index))
					.collect();
				checker.aliases_in(pending, Some(body));
				// These statements declare some of their names later.
				let later = checker.declared_names(statements).into_iter();
				let later = later.map(|name| (name, None));
				checker.modules.see_locals(around.into_iter().chain(later));
				checker.check_declarations(first_type, first_function);
				checker.check_bodies(first_function);
				let is_waiting = |&index: &usize| {
					let mut names = checker.inspected(index).into_iter();
					names.any(|name| checker.modules.waits_for(name))
				};
				if !declarations.iter().any(is_waiting) {
					checker.check_statics(|_, declared| declared == scope);
				}
			});
		}
		body.hide_outer(self.modules.names_of(self.modules.current));
		let result = check(self, body);
		for &index in statements {
			let names = if let Some(name) = syntax::block_declaration(self.tree, index) {
				vec![name]
			} else if self.is_alias(index) {
				match syntax::alias(self.tree, index) {
					Some((alias, _)) => self.alias_names(alias),
					None => continue,
				}
			} else {
				continue;
			};
			for name in names {
				if let Some(local) = body.in_innermost_scope(self.text(name)) {
					body.mark_read(local);
					self.error(
						codes::DECLARED_TWICE,
						format!("`{}` is already declared in this scope", self.text(name)),
						name.span(),
					);
				}
			}
		}
		self.modules.current = saved;
		result
	}
}
