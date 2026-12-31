//! A declaration is identified by its source name, including the file offset.
//! Each file has its own table. Looking through the folder tree only exposes
//! the one declaration whose name is supplied by the file.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

use fa_codebase_parser::{
	Codebase, Entry, FileKind, FolderId, PLATFORM_RENDERER, Root, ScanDiagnostic, SourceFile,
};
use fa_parser::{Name, ParsedFiles, SourceMap, SourceSpan, TypedSyntaxTree};

use crate::check::Checker;
use crate::checked::{Target, Type};
use crate::codes;
use crate::components::Renderer;
use crate::destructuring;
use crate::entry::Role;
use crate::generics::Bindings;
use crate::identity::identity;
use crate::scopes::LocalKind;
use crate::syntax::{self, View};

mod paths;
pub(crate) use paths::Reference;

/// The file of the standard library that manages the instances on the display.
pub(crate) const DISPLAY_MANAGER: &str = "ui/Element.display";

/// The parts of the standard library that need a system.
const WITHOUT_PAGE: &[&str] = &[
	"fs/File.fa",
	"fs/Directory.fa",
	"http/Server.fa",
	"process/Process.fa",
];
/// The part that needs several threads with the same memory.
const ONLY_NATIVE: &str = "parallel/";

/// Whether the target lacks this file of the standard library.
fn is_missing(codebase: &Codebase, target: Target, file: usize) -> bool {
	let path = codebase.files[file].path.as_str();
	let is_missing = match target {
		Target::Native => false,
		Target::Bun => path.starts_with(ONLY_NATIVE),
		Target::Web => path.starts_with(ONLY_NATIVE) || WITHOUT_PAGE.contains(&path),
	};
	is_missing && codebase.is_standard(file)
}

/// The files that the paths of these ones name. The check asks for each file that it misses and starts
/// again: the driver loads these ones first.
pub fn named_files(
	files: &ParsedFiles,
	codebase: &Codebase,
	loaded: &[usize],
	target: Target,
) -> BTreeSet<usize> {
	let tree = &files.tree;
	let mut named = BTreeSet::new();
	for (&file, &root) in loaded.iter().zip(&files.roots) {
		if target != Target::Native {
			named.extend(codebase.platform(file));
		}
		// The folders that the names of the file designate.
		let mut folders = HashMap::default();
		for (alias, path) in syntax::paths(tree, root, target) {
			let names: Vec<_> = path.iter().map(|&name| tree.name(name)).collect();
			let mut entry = match names[..] {
				["std", "package", ..] => codebase.settings(file).map(Entry::File),
				["std", ..] => codebase.standard().map(Entry::Folder),
				// A name of its own can be the one of a value of the file.
				[name] if alias.is_none() => codebase.prelude(name),
				[first, ..] => {
					let folder = folders.get(first).copied().map(Entry::Folder);
					folder.or_else(|| codebase.lookup(file, first))
				}
				[] => None,
			};
			let mut names = names.into_iter().skip(1);
			while let Some(Entry::Folder(folder)) = entry
				&& let Some(name) = names.next()
			{
				entry = codebase.member(folder, name);
			}
			match entry {
				Some(Entry::File(file)) if !is_missing(codebase, target, file) => {
					named.insert(file);
				}
				Some(Entry::Folder(folder)) => {
					folders.extend(alias.map(|alias| (tree.name(alias), folder)));
				}
				_ => {}
			}
		}
	}
	named
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Symbol {
	Declaration(Name),
	Folder(FolderId),
	Standard,
	/// The namespace `std.time`.
	Time,
	/// The function `std.time.sleep`.
	Sleep,
	/// A file of the library that needs what a page does not have, by its position in the codebase.
	Missing(usize),
	/// A recognized declaration whose feature is unavailable in this compiler.
	Refused,
	/// A name of the code around a constant: only its type is known, once it is declared.
	Local(Option<Type>),
}

/// What a name of a scope designates.
#[derive(Clone)]
struct Binding {
	symbol: Symbol,
	/// The files that the path of an alias crosses. Whoever uses the alias needs them.
	files: Vec<usize>,
}

impl From<Symbol> for Binding {
	fn from(symbol: Symbol) -> Self {
		Self {
			symbol,
			files: Vec::new(),
		}
	}
}

#[derive(Default)]
struct Scope<'tree> {
	/// It names the scope in every compilation: see [`crate::identity`].
	identity: u64,
	file: usize,
	parent: Option<usize>,
	bounds: Option<SourceSpan>,
	/// Each specialization has its own block even when the names have
	/// the same source spans. An alias still resolves to its original site.
	block: Option<Box<Block>>,
	names: HashMap<&'tree str, Binding>,
	/// Names the turns of the `@for` around the scope, or zero.
	turn: u64,
	/// Whether it holds the names of a turn.
	is_turn: bool,
	/// A forward alias hides an outer declaration until its target is known.
	alias_names: HashMap<&'tree str, usize>,
}

struct Block {
	declarations: Vec<Name>,
	bindings: Bindings,
}

/// If neither entry of a collision was loaded, point at the first file
/// to use their namespace. Other programs can have unrelated name tables.
#[derive(Default)]
struct Conflicts<'tree> {
	first_user: Cell<Option<usize>>,
	issues: Vec<&'tree ScanDiagnostic>,
}

pub struct Modules<'tree> {
	codebase: &'tree Codebase,
	/// Sorted codebase indices of parsed sources. A namespace can expose a
	/// dependency file before the driver has read it.
	loaded: &'tree [usize],
	requested: &'tree [Cell<bool>],
	conflicts: BTreeMap<FolderId, Conflicts<'tree>>,
	exports: Vec<Option<Name>>,
	scopes: Vec<Scope<'tree>>,
	owners: HashMap<Name, usize>,
	pub(crate) current: usize,
	namespaces: HashMap<Name, usize>,
	resolved_aliases: HashSet<usize>,
	aliases: Vec<(usize, usize)>,
	/// The `@if` and `@for` around declarations that wait for their constant: the scope that receives
	/// the declarations, the place in the source, and whether only declarations belong there.
	pub(crate) pending: VecDeque<(usize, usize, bool)>,
	target: Target,
	/// A loop may enter a lexical scope repeatedly during checking. Each
	/// specialization of its enclosing function needs its own declarations.
	blocks: HashMap<(Option<usize>, usize, u64), usize>,
	/// The files that each file uses.
	uses: RefCell<HashMap<(usize, usize), Use>>,
	/// The files that the path of the alias being declared crosses.
	crossed: RefCell<Option<Vec<usize>>>,
	/// Whether the code being checked is the body of a function that infers nothing.
	pub(crate) hidden: bool,
}

/// How a file uses another one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Use {
	/// What the file promises to others can depend on it.
	pub promises: bool,
	/// Its own code contains some of the other: a generic body or a default argument.
	pub copies: bool,
}

impl Use {
	pub fn with(self, other: Self) -> Self {
		Self {
			promises: self.promises || other.promises,
			copies: self.copies || other.copies,
		}
	}
}

/// Whether this file can be that of a renderer.
pub(crate) fn is_renderer(codebase: &Codebase, file: usize) -> bool {
	["render", PLATFORM_RENDERER].contains(&codebase.files[file].name.as_str())
}

impl<'tree> Modules<'tree> {
	pub fn project(
		codebase: &'tree Codebase,
		loaded: &'tree [usize],
		requested: &'tree [Cell<bool>],
		sources: &SourceMap,
		target: Target,
	) -> Self {
		Self {
			codebase,
			loaded,
			requested,
			conflicts: BTreeMap::new(),
			exports: vec![None; loaded.len()],
			scopes: (0..loaded.len())
				.map(|file| Scope {
					identity: identity(sources.file_name(file)),
					file,
					..Scope::default()
				})
				.collect(),
			owners: HashMap::default(),
			current: 0,
			namespaces: HashMap::default(),
			resolved_aliases: HashSet::default(),
			aliases: Vec::new(),
			pending: VecDeque::new(),
			target,
			blocks: HashMap::default(),
			uses: RefCell::default(),
			crossed: RefCell::default(),
			hidden: false,
		}
	}

	pub(crate) fn codebase(&self) -> &'tree Codebase {
		self.codebase
	}

	pub(crate) fn is_block(&self, scope: usize) -> bool {
		self.scopes[scope].block.is_some()
	}

	/// The file of the current scope, outside of any function.
	pub(crate) fn declaring_file(&self) -> Option<usize> {
		(!self.is_block(self.current)).then(|| self.file())
	}

	/// Notes that one file uses another one.
	pub(crate) fn note_use(&self, file: usize, used: usize, how: Use) {
		if file != used {
			let mut uses = self.uses.borrow_mut();
			let known = uses.entry((file, used)).or_default();
			*known = known.with(how);
		}
	}

	/// Notes that the current file needs another one. Declaring an alias promises nothing: its
	/// uses do.
	fn cross(&self, file: usize) {
		let mut crossed = self.crossed.borrow_mut();
		let how = Use {
			promises: !self.hidden && crossed.is_none(),
			copies: false,
		};
		self.note_use(self.file(), file, how);
		if let Some(files) = &mut *crossed {
			files.push(file);
		}
	}

	pub(crate) fn uses(&self) -> Vec<(usize, usize, Use)> {
		let uses = self.uses.borrow();
		uses.iter()
			.map(|(&(file, used), &how)| (file, used, how))
			.collect()
	}

	pub fn name(&self, tree: &'tree TypedSyntaxTree, name: Name) -> &'tree str {
		let text = tree.name(name);
		if text != "export" {
			return text;
		}
		let file = tree.source_map.file_index(name.start as usize);
		if self.exports[file] != Some(name) {
			return text;
		}
		&self.codebase.files[self.loaded[file]].name
	}

	fn source(&self) -> &'tree SourceFile {
		self.loaded_file(self.file())
	}

	pub fn is_foreign(&self, file: usize) -> bool {
		self.path(file).ends_with(".foreign.fa")
	}

	pub fn in_configuration(&self) -> bool {
		matches!(self.source().root, Root::Package | Root::Workspace)
	}

	pub fn role(&self) -> Role {
		let file = self.source();
		match file.kind {
			FileKind::Program if file.root == Root::Application => Role::Application,
			FileKind::Program => Role::Standalone,
			FileKind::Configuration(_) => Role::Configuration,
			_ => Role::Module,
		}
	}

	pub fn exported(&self) -> Option<Name> {
		self.exports[self.file()]
	}

	pub fn is_test(&self) -> bool {
		self.source().kind == FileKind::Test
	}

	pub fn scope_of(&self, name: Name) -> usize {
		if let Some(&scope) = self.owners.get(&name) {
			return scope;
		}
		let mut scope = self.current;
		while let Some(block) = &self.scopes[scope].block {
			if block.declarations.contains(&name) {
				return scope;
			}
			let Some(parent) = self.scopes[scope].parent else {
				break;
			};
			scope = parent;
		}
		self.current
	}

	pub(crate) fn scope_identity(&self, scope: usize) -> u64 {
		self.scopes[scope].identity
	}

	pub fn owns(&self, name: Name) -> bool {
		self.owners.get(&name) == Some(&self.current)
	}

	pub(crate) fn file(&self) -> usize {
		self.file_of(self.current)
	}

	pub(crate) fn file_of(&self, scope: usize) -> usize {
		self.scopes[scope].file
	}

	fn visit_folder(&self, folder: FolderId) {
		if let Some(conflicts) = self.conflicts.get(&folder)
			&& conflicts.first_user.get().is_none()
		{
			conflicts.first_user.set(Some(self.file()));
		}
	}

	/// Whether no name has asked for a file that is not loaded.
	pub(crate) fn is_complete(&self) -> bool {
		!self.requested.iter().any(Cell::get)
	}

	/// The position of a file that the current one needs, or `None` after asking for it.
	pub(crate) fn needed(&self, file: usize) -> Option<usize> {
		let Ok(index) = self.loaded.binary_search(&file) else {
			self.requested[file].set(true);
			return None;
		};
		self.cross(index);
		Some(index)
	}

	fn entry_symbol(&self, entry: Entry) -> Option<Symbol> {
		match entry {
			Entry::File(file) if is_missing(self.codebase, self.target, file) => {
				Some(Symbol::Missing(file))
			}
			Entry::File(file) => {
				let index = self.needed(file)?;
				self.exports[index].map(Symbol::Declaration)
			}
			Entry::Folder(folder) => {
				self.visit_folder(folder);
				Some(Symbol::Folder(folder))
			}
		}
	}

	/// The name of a renderer that this file can give, and the folder of its files.
	pub(crate) fn renderer(&self, file: usize) -> Option<(&'tree str, FolderId)> {
		let file = self.loaded[file];
		let folder = self.codebase.files[file].folder;
		let name = &self.codebase.folders[folder.index()].name;
		(is_renderer(self.codebase, file) && !name.is_empty()).then_some((name, folder))
	}

	/// Whether a scope is a part of what displays the components: the files of the renderer beside
	/// `render.fa`, and the one of the library that manages the instances.
	pub(crate) fn displays(&self, scope: usize, renderer: &Renderer) -> bool {
		let file = &self.codebase.files[self.loaded[self.file_of(scope)]];
		let implements = file.kind == FileKind::Implementation;
		let suffix = file.name.split_once('.').map(|(_, suffix)| suffix);
		file.folder == renderer.folder && self.file_of(scope) != renderer.file
			|| implements && suffix == Some(renderer.name)
			|| implements && file.module == DISPLAY_MANAGER
	}

	/// What the file that manages the instances on the display exports.
	pub(crate) fn display_manager(&self) -> Option<Name> {
		let mut files = self.codebase.files.iter();
		let file = files.position(|file| {
			file.kind == FileKind::Implementation && file.module == DISPLAY_MANAGER
		})?;
		match self.entry_symbol(Entry::File(file))? {
			Symbol::Declaration(name) => Some(name),
			_ => None,
		}
	}

	/// The scope of an exported namespace.
	pub(crate) fn namespace_scope(&self, name: Name) -> Option<usize> {
		self.namespaces.get(&name).copied()
	}

	/// What a file of the standard library exports, given its path there.
	pub(crate) fn standard_export(&self, path: &[&str]) -> Option<Name> {
		let mut entry = Entry::Folder(self.codebase.standard()?);
		for &name in path {
			let Entry::Folder(folder) = entry else {
				return None;
			};
			entry = *self.codebase.folders[folder.index()].entries.get(name)?;
		}
		match self.entry_symbol(entry)? {
			Symbol::Declaration(name) => Some(name),
			_ => None,
		}
	}

	/// Whether this scope is that of a file of the standard library, given its path there.
	pub(crate) fn is_standard(&self, scope: usize, module: &str) -> bool {
		let file = self.loaded[self.file_of(scope)];
		self.scopes[scope].parent.is_none()
			&& self.codebase.is_standard(file)
			&& self.codebase.files[file].module == module
	}

	/// The file that implements a primitive: it is beside the primitive or with the renderer.
	pub(crate) fn implementation(
		&self,
		scope: usize,
		primitive: &str,
		renderer: &Renderer,
	) -> Option<usize> {
		let beside = self.codebase.files[self.loaded[self.file_of(scope)]].folder;
		let mut name = format!("{primitive}.{}", renderer.name);
		if self.is_platform(renderer.file) {
			name.push_str(".js");
		}
		[beside, renderer.folder].into_iter().find_map(|folder| {
			let folder = &self.codebase.folders[folder.index()];
			folder.implementations.get(&name).copied()
		})
	}

	/// The file that holds the functions of the platform for the current one.
	pub(crate) fn platform(&self) -> Option<usize> {
		self.needed(self.codebase.platform(self.position(self.file()))?)
	}

	/// The scope of the functions that the compiler writes, once one was asked.
	pub(crate) fn derived_scope(&self) -> Option<usize> {
		self.loaded.binary_search(&self.codebase.derived()?).ok()
	}

	/// The scope of the file that maintains the links of the relations, once it is loaded.
	pub(crate) fn relations_scope(&self) -> Option<usize> {
		self.needed(self.codebase.relations()?)
	}

	/// Whether a loaded file is one of the standard library.
	pub(crate) fn is_library(&self, file: usize) -> bool {
		self.codebase.is_standard(self.loaded[file])
	}

	/// Whether a loaded file is written in the language of a platform.
	pub(crate) fn is_platform(&self, file: usize) -> bool {
		self.loaded_file(file).kind == FileKind::Platform
	}

	pub(crate) fn path(&self, file: usize) -> &'tree str {
		&self.loaded_file(file).path
	}

	/// What a loaded file exports.
	pub(crate) fn exported_by(&self, file: usize) -> Option<Name> {
		self.exports[file]
	}

	pub(crate) fn loaded_file(&self, file: usize) -> &'tree SourceFile {
		&self.codebase.files[self.loaded[file]]
	}

	/// What a scope declares under this name. An alias counts as the path that it stands for.
	fn declared(&self, scope: usize, name: &str) -> Option<Symbol> {
		let binding = self.scopes[scope].names.get(name)?;
		for &file in &binding.files {
			self.cross(file);
		}
		Some(binding.symbol)
	}

	fn resolve(&self, name: &str) -> Option<Symbol> {
		self.resolve_except(name, None)
	}

	fn resolve_except(&self, name: &str, alias: Option<usize>) -> Option<Symbol> {
		let mut scope = Some(self.current);
		while let Some(index) = scope {
			if let Some(symbol) = self.declared(index, name) {
				return Some(symbol);
			}
			if let Some(&declaration) = self.scopes[index].alias_names.get(name)
				&& Some(declaration) != alias
			{
				return None;
			}
			scope = self.scopes[index].parent;
		}
		let entry = self.codebase.lookup(self.loaded[self.file()], name);
		self.entry_symbol(entry.or_else(|| self.codebase.prelude(name))?)
	}

	/// The declaration of the library for this name of the prelude.
	pub(crate) fn prelude(&self, name: &str) -> Option<Name> {
		match self.entry_symbol(self.codebase.prelude(name)?)? {
			Symbol::Declaration(name) => Some(name),
			_ => None,
		}
	}

	/// A spelling offered in a diagnostic must never request the file.
	pub fn suggested_path(&self, name: &str) -> Option<String> {
		self.codebase.suggested_path(self.loaded[self.file()], name)
	}

	pub fn has_binding(&self, name: &str) -> bool {
		self.resolve(name).is_some()
	}

	pub fn refused(&self, name: &str) -> bool {
		self.resolve(name) == Some(Symbol::Refused)
	}

	/// Whether what this name designates is declared around a generic parameter, or nowhere.
	pub(crate) fn is_around(&self, name: &str, parameter: Name) -> bool {
		let mut scopes =
			std::iter::successors(Some(self.current), |&scope| self.scopes[scope].parent);
		let scope = scopes.find(|&scope| self.scopes[scope].names.contains_key(name));
		let bounds = scope.and_then(|scope| self.scopes[scope].bounds);
		bounds.is_none_or(|bounds| (bounds.start..bounds.end).contains(&parameter.span().start))
	}

	/// Whether the name has a value that only exists when the program runs.
	pub(crate) fn is_local(&self, name: &str) -> bool {
		matches!(self.resolve(name), Some(Symbol::Local(_)))
	}

	/// The type of a name that has a value when the program runs.
	pub(crate) fn local_type(&self, name: &str) -> Option<Type> {
		match self.resolve(name)? {
			Symbol::Local(ty) => ty,
			_ => None,
		}
	}

	/// Adds the names of the code around a constant to the current scope.
	pub(crate) fn see_locals(&mut self, locals: impl Iterator<Item = (&'tree str, Option<Type>)>) {
		for (text, ty) in locals {
			let scope = &mut self.scopes[self.current];
			if !scope.alias_names.contains_key(text) {
				(scope.names.entry(text)).or_insert(Symbol::Local(ty).into());
			}
		}
	}

	/// Whether the current block still has to declare the name.
	pub(crate) fn waits_for(&self, name: &str) -> bool {
		let found = self.scopes[self.current].names.get(name);
		found.is_some_and(|name| name.symbol == Symbol::Local(None))
	}

	/// Gives its type to a value that the current block declares, and says whether it is new. The
	/// constants that inspect it are then others.
	pub(crate) fn declare_local(&mut self, name: &str, ty: Option<Type>) -> bool {
		let scope = &mut self.scopes[self.current];
		match scope.names.get_mut(name) {
			Some(Binding {
				symbol: Symbol::Local(known),
				..
			}) => std::mem::replace(known, ty) != ty,
			_ => false,
		}
	}

	pub(crate) fn change_turn(&mut self, types: &[u64]) {
		let scope = &mut self.scopes[self.current];
		scope.turn = identity((scope.turn, types));
	}

	pub fn lookup(&self, name: &str) -> Option<Name> {
		match self.resolve(name)? {
			Symbol::Declaration(name) => Some(name),
			_ => None,
		}
	}

	pub fn is_member(&self, name: Name) -> bool {
		self.owners
			.get(&name)
			.is_some_and(|&owner| self.scopes[owner].bounds.is_some())
	}

	/// Whether this file can name a value. The private values of another file have no name here.
	pub fn can_name(&self, name: Name) -> bool {
		let file = self.file_of(self.scope_of(name));
		file == self.file() || self.is_member(name) || self.exports[file] == Some(name)
	}

	pub fn can_write(&self, name: Name) -> bool {
		!self.is_member(name) || self.scopes[self.owners[&name]].file == self.file()
	}

	/// The turns of the `@for` around the code: each one checks the same nodes again.
	pub(crate) fn turn(&self) -> u64 {
		self.scopes[self.current].turn
	}

	/// The position in the codebase of a loaded file.
	pub(crate) fn position(&self, file: usize) -> usize {
		self.loaded[file]
	}

	/// A scope inside a body, with the generic arguments of the code around it.
	fn block(&mut self, bounds: SourceSpan, identity: u64, bindings: Bindings) -> usize {
		let scope = self.child(Some(bounds), identity);
		self.scopes[scope].block = Some(Box::new(Block {
			declarations: Vec::new(),
			bindings,
		}));
		scope
	}

	/// The scope of one turn of an `@for`, and whether it is new.
	pub(crate) fn turn_scope(
		&mut self,
		(caller, body): (Option<usize>, usize),
		bounds: SourceSpan,
		(turn, bindings): (u64, Bindings),
	) -> (usize, bool) {
		if let Some(&scope) = self.blocks.get(&(caller, body, turn)) {
			return (scope, false);
		}
		let scope = self.block(bounds, turn, bindings);
		self.scopes[scope].turn = turn;
		self.scopes[scope].is_turn = true;
		self.blocks.insert((caller, body, turn), scope);
		(scope, true)
	}

	/// Enters a scope that only adds the names of the code around a constant.
	pub(crate) fn see(
		&mut self,
		bounds: SourceSpan,
		bindings: Bindings,
		locals: impl Iterator<Item = (&'tree str, Option<Type>)>,
	) {
		self.current = self.block(bounds, self.scope_identity(self.current), bindings);
		self.see_locals(locals);
	}

	/// The names that the `@for` around the code declare for each turn, with their scopes.
	pub(crate) fn turn_names(&self) -> impl Iterator<Item = (usize, Name)> {
		let scopes = std::iter::successors(Some(self.current), |&scope| self.scopes[scope].parent);
		let turns = scopes.filter(|&scope| self.scopes[scope].is_turn);
		turns.flat_map(|scope| {
			let names = self.scopes[scope].names.values();
			names.filter_map(move |name| match name.symbol {
				Symbol::Declaration(name) => Some((scope, name)),
				_ => None,
			})
		})
	}

	pub(crate) fn names_of(&self, scope: usize) -> impl Iterator<Item = &'tree str> {
		let names = self.scopes[scope].names.iter();
		let declared = names.filter(|(_, name)| !matches!(name.symbol, Symbol::Local(_)));
		declared.map(|(&name, _)| name)
	}

	fn child(&mut self, bounds: Option<SourceSpan>, identity: u64) -> usize {
		let scope = self.scopes.len();
		self.scopes.push(Scope {
			identity,
			file: self.file(),
			parent: Some(self.current),
			bounds,
			turn: self.turn(),
			..Scope::default()
		});
		scope
	}

	pub(crate) fn bind(&mut self, text: &'tree str, declaration: Name) {
		if let Some(block) = &mut self.scopes[self.current].block {
			block.declarations.push(declaration);
		} else {
			self.owners.insert(declaration, self.current);
		}
		self.scopes[self.current]
			.names
			.entry(text)
			.or_insert(Symbol::Declaration(declaration).into());
	}
}

impl<'tree> Checker<'tree> {
	pub fn declare_modules(&mut self, roots: &[usize], entry: usize) {
		let project = self.modules.codebase;
		for diagnostic in &project.diagnostics {
			let loaded = self.modules.loaded;
			let Ok(index) = loaded.binary_search(&diagnostic.file) else {
				if let Some((folder, other)) = diagnostic.conflict
					&& diagnostic.file < other
					&& loaded.binary_search(&other).is_err()
				{
					self.modules
						.conflicts
						.entry(folder)
						.or_default()
						.issues
						.push(diagnostic);
				}
				continue;
			};
			if index == entry
				&& diagnostic.code == "MOD001"
				&& project.files[diagnostic.file].kind == FileKind::Program
			{
				continue;
			}
			self.error(
				diagnostic.code,
				&diagnostic.message,
				self.span(roots[index]),
			);
		}
		for (file, &root) in roots.iter().enumerate() {
			self.modules.current = file;
			self.modules.visit_folder(self.modules.source().folder);
			let statements = syntax::module(self.tree, root);
			let module = self.modules.source().kind.is_module();
			self.declare_scope(
				statements,
				module || matches!(self.modules.role(), Role::Application | Role::Configuration),
			);
		}
		self.resolve_aliases();
		self.declare_pending();
		for (file, &root) in roots.iter().enumerate() {
			if self.modules.loaded_file(file).kind.is_module()
				&& self.modules.exports[file].is_none()
			{
				self.error(
					codes::EXPORT_COUNT,
					"This module needs one export. Write `export = value`, `export function = …` or `export type = …`",
					self.span(root),
				);
			}
		}
		self.declare_renderers(roots);
		self.modules.current = entry;
		self.declare_root(roots[entry]);
		self.declare_adapters();
		self.modules.current = entry;
	}

	pub fn report_folder_conflicts(&mut self, roots: &[usize]) {
		for conflicts in std::mem::take(&mut self.modules.conflicts).into_values() {
			if let Some(file) = conflicts.first_user.get() {
				for issue in conflicts.issues {
					self.error(issue.code, &issue.message, self.span(roots[file]));
				}
			}
		}
	}

	pub(crate) fn declare_scope(&mut self, statements: &'tree [usize], module: bool) {
		for &index in statements {
			if let Some(name) = syntax::export(self.tree, index) {
				let file = self.modules.file();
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
			if let Some((name, members)) = syntax::namespace(self.tree, index) {
				let parent = self.modules.current;
				self.bind_declaration(name);
				self.valid_name(name);
				let span = self.span(index);
				let child = (self.modules).child(
					Some(span),
					identity((self.modules.scopes[parent].identity, self.text(name))),
				);
				self.modules.namespaces.insert(name, child);
				self.modules.current = child;
				self.nested(span, 1, |checker| {
					checker.declare_scope(members, true);
					Some(())
				});
				self.modules.current = parent;
				continue;
			}
			if syntax::alias(self.tree, index).is_some() {
				self.modules.aliases.push((self.modules.current, index));
				continue;
			}
			let scope = &self.modules.scopes[self.modules.current];
			let is_member = scope.parent.is_some() && scope.turn == 0;
			let name = match syntax::view(self.tree, index) {
				View::Test { .. } if self.modules.is_test() => continue,
				View::Watch if is_member => {
					self.error(
						codes::SHARED_STATE,
						"A `watch` block belongs to its file: declare it outside the namespace",
						self.span(index),
					);
					continue;
				}
				View::Watch if module => {
					// The entry starts its own blocks, among its statements.
					if self.modules.source().kind.is_module() {
						(self.globals.watched).push((self.modules.current, index));
					}
					continue;
				}
				View::StaticIf { .. } => {
					self.modules
						.pending
						.push_back((self.modules.current, index, module));
					continue;
				}
				View::StaticFor(source) if module => {
					let is_known = self.modules.turn() != 0 || self.repeats(source.body);
					if is_known && self.modules.source().kind.is_module() {
						self.modules
							.pending
							.push_back((self.modules.current, index, module));
					}
					continue;
				}
				// Only the entry's top-level statements are visited again.
				// A namespace or a sibling file can contain a refused declaration
				// that nobody reads, or that a later alias would otherwise hide.
				View::Use { name, .. } => {
					self.register_reference(index, vec![name], module);
					continue;
				}
				View::Destructuring { kind, pattern, .. }
					if let Some(kind) = destructuring::declaration_kind(kind) =>
				{
					let mut names = syntax::binding_names(self.tree, pattern);
					let mut seen = HashSet::default();
					// The pattern checker reports repeated names at their binding.
					names.retain(|&name| seen.insert(self.text(name)));
					for &name in &names {
						self.bind_declaration(name);
						self.globals.register(name, index, kind, module);
					}
					if names.is_empty() && module {
						self.globals
							.empty_patterns
							.insert(index, self.modules.current);
					} else {
						self.globals.patterns.insert(index, names);
					}
					continue;
				}
				View::Destructuring { pattern, .. } if module => {
					self.register_reference(index, syntax::binding_names(self.tree, pattern), true);
					continue;
				}
				View::Static { name, .. } => {
					self.declare_static(self.modules.current, name, index);
					name
				}
				View::Function { name, .. }
				| View::TypeDeclaration { name, .. }
				| View::Declaration { name, .. } => name,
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
			self.bind_declaration(name);
			if let View::Declaration { kind, .. } = syntax::view(self.tree, index) {
				if is_member && kind.is_reactive() {
					self.error(
						codes::SHARED_STATE,
						"A reactive value belongs to its file: declare it outside the namespace, and give functions that read or change it",
						name.span(),
					);
				}
				let required = module || syntax::export(self.tree, index).is_some();
				self.globals.register(name, index, kind, required);
			}
		}
		self.declare_functions(statements);
	}

	/// Whether a file can repeat this code: it declares nothing that has a name.
	fn repeats(&mut self, index: usize) -> bool {
		let (code, message) = match syntax::view(self.tree, index) {
			View::Watch => return true,
			View::Test { .. } if self.modules.is_test() => return true,
			View::Block(statements) => {
				// Each one is reported.
				let refused = statements.iter().filter(|&&index| !self.repeats(index));
				return refused.count() == 0;
			}
			View::StaticFor(source) => return self.repeats(source.body),
			View::StaticIf {
				then_body,
				else_body,
				..
			} => {
				let is_repeated = self.repeats(then_body);
				return else_body.is_none_or(|index| self.repeats(index)) && is_repeated;
			}
			View::Function { .. }
			| View::TypeDeclaration { .. }
			| View::Declaration { .. }
			| View::Destructuring { .. }
			| View::Static { .. }
			| View::Use { .. } => (
				codes::REPEATED_DECLARATION,
				"An `@for` of a file would declare this name once for each item: only `watch` blocks and tests can repeat",
			),
			_ => (
				codes::MODULE_STATEMENT,
				"Only declarations belong in a module. Put this statement inside a function",
			),
		};
		self.error(code, message, self.span(index));
		false
	}

	/// A standalone reference still binds in statement order unless it is
	/// needed by a function. Repeating an invalidated name is checked there.
	fn register_reference(&mut self, index: usize, names: Vec<Name>, required: bool) {
		let mut declared = Vec::new();
		for name in names {
			let text = self.text(name);
			let scope = &mut self.modules.scopes[self.modules.current];
			if !required && scope.names.contains_key(text) {
				continue;
			}
			scope.alias_names.insert(text, index);
			self.bind_declaration(name);
			self.globals.register(name, index, LocalKind::Let, required);
			declared.push(name);
		}
		if matches!(syntax::view(self.tree, index), View::Destructuring { .. }) {
			if declared.is_empty() && required {
				self.globals
					.empty_patterns
					.insert(index, self.modules.current);
			} else if !declared.is_empty() {
				self.globals.patterns.insert(index, declared);
			}
		}
	}

	fn bind_declaration(&mut self, name: Name) {
		let text = self.text(name);
		self.check_binding(name);
		let scope = &self.modules.scopes[self.modules.current];
		if let Some(&Binding {
			symbol: Symbol::Declaration(previous),
			..
		}) = scope.names.get(text)
		{
			let export = self.modules.exported();
			if scope.parent.is_none() && (export == Some(previous) || export == Some(name)) {
				let conflict = if export == Some(name) { previous } else { name };
				self.error(
					codes::FILE_NAME_CONFLICT,
					format!(
						"`{text}` is the name of this file and refers to its export. Choose another declaration name"
					),
					conflict.span(),
				);
			} else {
				self.error(
					codes::DECLARED_TWICE,
					format!("`{text}` is already declared in this scope"),
					name.span(),
				);
			}
		}
		self.modules.bind(text, name);
	}

	/// Re-evaluate a field default among the declarations where it was written.
	pub fn in_source<T>(
		&mut self,
		index: usize,
		owner: Option<usize>,
		f: impl FnOnce(&mut Self) -> T,
	) -> T {
		let span = self.span(index);
		let file = self.tree.source_map.file_index(span.start);
		let scope = self
			.modules
			.scopes
			.iter()
			.rposition(|scope| {
				scope
					.bounds
					.is_some_and(|bounds| bounds.start <= span.start && span.end <= bounds.end)
			})
			.unwrap_or(file);
		let scope = owner.map_or(scope, |id| self.declared_types[id].scope);
		self.in_scope(scope, |checker| {
			checker.type_scope = owner;
			if let Some(owner) = owner {
				checker.activate_type(owner);
			}
			f(checker)
		})
	}

	pub fn in_namespace<T>(&mut self, name: Name, check: impl FnOnce(&mut Self) -> T) -> Option<T> {
		let scope = *self.modules.namespaces.get(&name)?;
		let saved = std::mem::replace(&mut self.modules.current, scope);
		let result = check(self);
		self.modules.current = saved;
		Some(result)
	}

	/// A dependency may need its own signature or body checked immediately.
	pub fn in_declaration<T>(&mut self, name: Name, f: impl FnOnce(&mut Self) -> T) -> T {
		self.in_scope(self.modules.scope_of(name), f)
	}

	/// Read a declaration with the type and constant arguments of its
	/// enclosing block. Runtime values never cross this boundary.
	pub fn in_scope<T>(&mut self, scope: usize, f: impl FnOnce(&mut Self) -> T) -> T {
		let saved = std::mem::replace(&mut self.modules.current, scope);
		let method = self.method_owner.take();
		let type_scope = self.type_scope.take();
		let inherited = self.modules.scopes[scope]
			.block
			.as_ref()
			.map(|block| block.bindings.clone())
			.unwrap_or_default();
		let bindings = std::mem::replace(&mut self.generics.active, inherited);
		let result = f(self);
		self.modules.current = saved;
		self.method_owner = method;
		self.type_scope = type_scope;
		self.generics.active = bindings;
		result
	}

	/// The name of a function in the IR: a name of the source when it can be written there.
	pub fn function_label(&self, index: usize) -> String {
		let name = self.functions[index].name;
		if fa_codebase_parser::codebase::is_identifier(name) {
			name.to_owned()
		} else {
			"%function".to_owned()
		}
	}
}
