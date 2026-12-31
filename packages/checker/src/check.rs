//! The walk over one file: the state shared by every body, the diagnostics, the names the
//! checker refuses, the types written in the source and the checked program at the end.

use std::borrow::Cow;
use std::cell::{Cell, OnceCell};
use std::path::Path;
use std::sync::{Arc, LazyLock};

use fa_codebase_parser::{Codebase, FileKind, Layout};
use fa_parser::{Diagnostic, Name, ParsedFiles, SourceSpan, TypedSyntaxTree};
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

use crate::access::Exclusive;
use crate::checked::{
	ArithmeticOperator, ArrayStorage, Block, Body as CheckedBody, IntegerBase, IntegerType, Kind,
	Local, LocalId, MAXIMUM_DEPTH, Program, TableKind, Target, Test, Type, Types, UnionSource,
};
use crate::codes;
use crate::compile_time::{Answers, Asked, CompileTime};
use crate::components::{Components, Computation};
use crate::constants::ConstantError;
use crate::derived;
use crate::entry::Role;
use crate::errors::ErrorTypes;
use crate::functions::{Callbacks, FunctionEntry};
use crate::generics::Generics;
use crate::graph::Node;
use crate::intervals::Interval;
use crate::iterators::Chain;
use crate::memory::{Memory, Revision, settings};
use crate::modules::Modules;
use crate::modules::Reference;
use crate::names::Names;
use crate::objects::DeclaredType;
use crate::relations::Relations;
use crate::scopes::{Body, LocalKind, LocalState, LoopPass, Rehearsal, ReturnRule};
use crate::startup::Globals;
use crate::syntax::{self, Later, View};
use crate::{Checked, Recheck, parts, statements};

pub struct Checker<'tree> {
	pub tree: &'tree TypedSyntaxTree,
	pub modules: Modules<'tree>,
	pub target: Target,
	pub generics: Generics<'tree>,
	pub(crate) compile_time: CompileTime<'tree>,
	pub(crate) names: Names<'tree>,
	/// The definitions of compound and nominal types.
	pub types: Types,
	pub error_types: ErrorTypes,
	/// The types declared at the top level of the file.
	pub declared_types: Vec<DeclaredType>,
	pub diagnostics: Vec<Diagnostic>,
	pub functions: Vec<FunctionEntry<'tree>>,
	/// Lexical type of the current method, including nested closures.
	pub method_owner: Option<usize>,
	/// How many functions the files declare.
	declared: usize,
	/// The identity of the declaration being checked: see [`Checker::producing`].
	pub(crate) producer: u64,
	/// How many things each declaration generated.
	pub(crate) generated: HashMap<u64, u32>,
	/// The closures of loop rehearsals, which are checked and not kept.
	pub discarded_closures: u32,
	/// Type declaration containing the field type or default being read.
	pub type_scope: Option<usize>,
	pub globals: Globals,
	pub exclusive: Vec<Exclusive>,
	pub(crate) shared: Vec<crate::tasks::Shared>,
	/// The code of the derived values and of the properties, checked once all bodies are.
	pub(crate) computations: Vec<Computation>,
	pub(crate) components: Components<'tree>,
	pub(crate) foreign: crate::functions::foreign::Instances,
	pub(crate) derived: derived::Functions,
	pub(crate) relations: Relations,
	/// The names in the code of functions and of observers, once something needs them.
	pub(crate) function_names: OnceCell<HashMap<&'tree str, crate::function_names::NamedBy>>,
	/// The functions that can change what their signature can't name.
	pub(crate) changing_unwritten: OnceCell<HashSet<Name>>,
	pub callbacks: Callbacks,
	/// The declared types being resolved, the outermost first.
	pub(crate) open_types: Vec<usize>,
	/// The unions with an object whose fields are not read yet.
	pub(crate) open_unions: Vec<(Type, SourceSpan)>,
	/// Typed field defaults wait until their owning type is known.
	pub field_defaults: Vec<(Name, usize, Type, Option<usize>)>,
	/// An error of a default that its declaration should report. It does not when the default
	/// needs itself.
	postponed: Option<Diagnostic>,
	/// Names introduced by top-level declarations, including destructuring.
	pub top_level_values: Vec<Name>,
	/// Names inside Type<value>, keyed by their exact source occurrence.
	/// How deep the code being checked nests: see [`Checker::nested`].
	pub depth: usize,
	/// Only the first exhausted check reports `E-LIMIT-1`. A probe can
	/// distinguish a depth refusal from an argument with no inferred type.
	pub(crate) depth_errors: usize,
	/// A rehearsal of a loop reports nothing and records no calls.
	pub loops: LoopPass,
	/// The call whose result the code around it reads item by item.
	pub(crate) reads_chain: Option<SourceSpan>,
	/// The expression whose reader accepts the side of a relation.
	pub(crate) reads_side: Option<SourceSpan>,
	/// The chain that this call gave.
	pub(crate) chain: Option<Box<Chain>>,
	/// The function whose body is being checked, which makes the calls.
	pub caller: Option<usize>,
	/// The last function whose check started, which needs the declarations read since.
	pub(crate) holder: Option<usize>,
	/// What each function calls and reads, once their bodies are checked.
	pub(crate) graph: Vec<Node>,
	/// The cycle of calls that holds each function, by one of its members.
	pub(crate) cycles: Vec<Option<usize>>,
	/// What an earlier check already knows of these files.
	pub(crate) revision: Revision,
	/// The deepest nesting of this check.
	pub(crate) deepest: usize,
	/// The function whose result a call is inferring, which `E-LIMIT-1` names.
	pub inferring: Option<&'tree str>,
}

/// The names of the prelude (`documentation/architecture/modules.md#prelude`), by the level
/// that brings them. Module namespaces have reserved names.
const PRELUDE: &[(u8, &str)] = &[
	(0, "Boolean Integer String Void console"),
	(
		1,
		"Array BigInt Byte Bytes Enum Error Errors Fields Float Float32 Float64 \
		 GrowingArray InlineArray Int8 Int16 Int32 Int64 Int128 Math Never None Optional \
		 Percentage Range Tuple UInt8 UInt16 UInt32 UInt64 UInt128 Union ArithmeticError \
		 CapacityError DivisionByZero IndexError KeyNotFound ParseError Utf8Error",
	),
	(
		2,
		"Capitalize Columnar DeepKeys DirectoryEntry GrowingColumnar GrowingMap GrowingPool \
		 GrowingSet KeyType Keys Lowercase Map Omit Parameters Partial Pick Pool Record Required Return Schema SchemaFlag SchemaMember SchemaProperty Set Type \
		 TypeFromSchema Uppercase Values arguments std",
	),
	(5, "Cancelled Task"),
	(6, "Subscription"),
	(7, "CArray CString CStruct OrderedColumnar Pointer"),
];

/// An item type for the collection of this name, in a message.
fn example_item(name: &str) -> &'static str {
	match ArrayStorage::named(name) {
		Some(ArrayStorage::Columnar | ArrayStorage::GrowingColumnar) => "Person",
		_ => "Integer",
	}
}

fn reserved_namespace(name: &str) -> bool {
	matches!(name, "folder" | "root" | "library" | "deps" | "std")
}

pub fn prelude_level(name: &str) -> Option<u8> {
	static LEVELS: LazyLock<HashMap<&str, u8>> = LazyLock::new(|| {
		let levels = PRELUDE.iter();
		let named =
			levels.flat_map(|(level, names)| names.split_whitespace().map(|name| (name, *level)));
		named.collect()
	});
	LEVELS.get(name).copied()
}

/// The integer type that this name writes, if any.
fn integer_base(name: &str) -> Option<IntegerBase> {
	if name == "Byte" {
		return Some(IntegerBase::UInt8);
	}
	IntegerBase::ALL
		.into_iter()
		.find(|base| base.name() == name)
}

/// Prelude types that can also be called as conversions.
pub fn conversion_type(name: &str, target: Target) -> Option<Type> {
	match name {
		"Float" | "Float64" => Some(Type::Float),
		"BigInt" => Some(Type::BigInt),
		"Float32" => Some(Type::Float32),
		"Percentage" => Some(Type::Percentage),
		_ => integer_base(name).map(|base| Type::Integer(base.whole(target))),
	}
}

/// Check an ordinary source file when the caller has no file name.
pub fn check(tree: &TypedSyntaxTree, target: Target) -> Checked {
	check_file(tree, target, "")
}

pub fn is_test_file(file: &str) -> bool {
	file.ends_with(".test.fa")
}

/// Only test files admit tests and forbid top-level statements.
pub fn check_file(tree: &TypedSyntaxTree, target: Target, file: &str) -> Checked {
	// A caller supplying just the source still has a root folder containing
	// the entry. No other file on disk belongs to this compilation.
	let name = Path::new(file)
		.file_name()
		.and_then(|name| name.to_str())
		.filter(|name| name.ends_with(".fa") && !name.starts_with('.'))
		.unwrap_or("main.fa");
	let codebase = Codebase::from_paths(Layout::Standalone, [name], Some(name));
	let modules = || Modules::project(&codebase, &[0], &[], &tree.source_map, target);
	let context = (0, target, Arc::default());
	let result = check_sources(tree, modules, &[tree.root], context, Revision::default());
	result.expect("nothing comes from an earlier check").checked
}

/// Check independently parsed files in the order of the codebase.
pub fn check_modules(
	files: &ParsedFiles,
	codebase: &Codebase,
	entry: usize,
	target: Target,
) -> Checked {
	let loaded: Vec<_> = (0..codebase.files.len()).collect();
	check_loaded_modules(files, codebase, &loaded, entry, target).expect("all files loaded")
}

/// Check the sources at the sorted codebase indices in loaded. When a
/// namespace lookup needs another file, return the missing indices so the
/// driver can retry before reporting any provisional errors.
pub fn check_loaded_modules(
	files: &ParsedFiles,
	codebase: &Codebase,
	loaded: &[usize],
	entry: usize,
	target: Target,
) -> Result<Checked, Vec<usize>> {
	let revision = Revision::default();
	let context = (entry, target, Arc::default());
	let checked = check_loaded(files, codebase, loaded, context, revision);
	Ok(checked
		.expect("nothing comes from an earlier check")?
		.checked)
}

/// Check the loaded sources like [`check_loaded_modules`], but take the bodies of the functions
/// that nothing changed from an earlier check. The answer is the same. `answers` are the values
/// that the last check asked for.
pub fn check_after(
	previous: Option<&Memory>,
	files: &ParsedFiles,
	codebase: &Codebase,
	loaded: &[usize],
	entry: usize,
	target: Target,
	answers: &Arc<Answers>,
) -> Result<Recheck, Vec<usize>> {
	let settings = settings(files, codebase, loaded, entry, target);
	let parts = match previous.filter(|memory| memory.fits(settings)) {
		Some(_) => 1,
		None if codebase.files[loaded[entry]].kind == FileKind::Test => 1,
		// A program with values of the compiler is checked whole.
		None if !answers.is_empty() => 1,
		None => parts::advised(files),
	};
	check_in_parts(
		previous, files, codebase, loaded, entry, target, parts, answers,
	)
}

/// Checks like [`check_after`], with at most this number of checks at the same time.
#[expect(clippy::too_many_arguments)]
pub fn check_in_parts(
	previous: Option<&Memory>,
	files: &ParsedFiles,
	codebase: &Codebase,
	loaded: &[usize],
	entry: usize,
	target: Target,
	parts: usize,
	answers: &Arc<Answers>,
) -> Result<Recheck, Vec<usize>> {
	let sources = sources(files, loaded);
	let settings = settings(files, codebase, loaded, entry, target);
	let known = previous.filter(|memory| memory.fits(settings));
	let check = |revision| {
		let context = (entry, target, answers.clone());
		check_loaded(files, codebase, loaded, context, revision)
	};
	let revision =
		|memory: Option<&Memory>| Revision::new(memory, sources.clone(), (loaded[entry], settings));
	if parts > 1 {
		let sizes = sources.clone().map(|(_, text)| text.len());
		let found = parts::check(sizes, parts, |part| check(revision(None).part(part)))?;
		if let Some((memory, parts)) = found
			&& let Some(checked) = check(revision(Some(&memory)))
		{
			return checked.map(|recheck| Recheck { parts, ..recheck });
		}
	}
	(known.and_then(|memory| check(revision(Some(memory)))))
		.or_else(|| check(revision(None)))
		.expect("nothing comes from an earlier check")
}

/// The files that the program loads, by their positions in the codebase, with their texts.
fn sources<'a>(
	files: &'a ParsedFiles,
	loaded: &'a [usize],
) -> impl Iterator<Item = (usize, &'a str)> + Clone {
	(loaded.iter().enumerate()).map(|(file, &index)| (index, files.text(file)))
}

fn check_loaded(
	files: &ParsedFiles,
	codebase: &Codebase,
	loaded: &[usize],
	context: Context,
	revision: Revision,
) -> Option<Result<Recheck, Vec<usize>>> {
	let requested = vec![Cell::new(false); codebase.files.len()];
	let is_part = revision.is_part;
	let target = context.1;
	let checked = check_sources(
		&files.tree,
		|| Modules::project(codebase, loaded, &requested, &files.tree.source_map, target),
		&files.roots,
		context,
		revision,
	);
	let pending: Vec<_> = requested
		.into_iter()
		.enumerate()
		.filter_map(|(index, needed)| needed.get().then_some(index))
		.collect();
	// The other parts do not ask for what this one needs, even when it takes too much from them.
	if pending.is_empty() || checked.is_none() && !is_part {
		checked.map(Ok)
	} else {
		Some(Err(pending))
	}
}

/// The entry among the files, the target and the values that the compiler computed.
type Context = (usize, Target, Arc<Answers>);

/// Gives nothing when the revision takes too much from an earlier check.
fn check_sources<'tree>(
	tree: &'tree TypedSyntaxTree,
	modules: impl Fn() -> Modules<'tree>,
	roots: &[usize],
	(entry, target, answers): Context,
	mut revision: Revision,
) -> Option<Recheck> {
	// Alternative positions are part of the proof of a match. If specialization
	// added members to Error, check again with their positions reserved up front.
	let mut expected = Vec::new();
	let mut executable = None;
	let mut callbacks = Callbacks::default();
	let mut early = HashSet::default();
	for _ in 0..MAXIMUM_DEPTH {
		let errors = ErrorTypes::new(expected);
		let mut checker = Checker::new(tree, modules(), target, errors, revision);
		checker.callbacks = callbacks;
		checker.compile_time.answers = answers.clone();
		checker.globals.early = early.clone();
		let (body, tests, end) = checker.check_entries(roots, entry);
		if checker.revision.grows {
			// Its callers read what an earlier check knew.
			revision = checker.revision;
			(expected, executable) = (Vec::new(), None);
			(callbacks, early) = (Callbacks::default(), HashSet::default());
			continue;
		}
		let replay = checker.resolve_callbacks();
		callbacks = std::mem::take(&mut checker.callbacks);
		if replay || executable.is_none() && !checker.error_types.complete() {
			expected = checker.error_types.found;
			revision = checker.revision;
			continue;
		}
		if checker.compile_time.is_used && checker.revision.is_partial() {
			return None;
		}
		if checker.asks()
			&& checker.modules.is_complete()
			&& let Some(asked) = checker.asked()
		{
			let found = std::mem::take(&mut checker.globals.early);
			if found == early {
				return Some(Recheck::asking(asked, checker.revision.read()));
			}
			early = found;
			expected = checker.error_types.found;
			revision = checker.revision;
			continue;
		}
		let (candidate, memory) = checker.finish(body, tests, end);
		let memory = memory.filter(|_| !checker.compile_time.is_used);
		let found = std::mem::take(&mut checker.globals.early);
		if found != early {
			early = found;
			expected = checker.error_types.found;
			revision = checker.revision;
			continue;
		}
		if checker.error_types.complete() {
			checker.report_folder_conflicts(roots);
			let memory = memory.filter(|_| executable.is_none());
			let result = executable.unwrap_or(candidate);
			let found = || result.diagnostics.iter().chain(&checker.diagnostics);
			if checker.must_read_everything(found()) {
				return None;
			}
			let read = checker.revision.read();
			let checked = checker.validated(result);
			return Some(Recheck {
				memory: memory.filter(|_| checked.program.is_some()),
				checked,
				parts: Vec::new(),
				read,
				asked: None,
			});
		}
		// Symbolic instances used to validate unused generic declarations
		// can need further error members. Preserve the concrete program and
		// its diagnostics. Only declaration diagnostics survive the replay.
		executable.get_or_insert(candidate);
		expected = checker.error_types.found;
		revision = checker.revision;
	}
	let checked = Checked {
		program: None,
		diagnostics: vec![
			Diagnostic::error(
				"Too many dependent function or error specializations",
				syntax::span(tree, roots[entry]),
			)
			.with_code(codes::DEPTH_LIMIT),
		],
	};
	Some(Recheck {
		checked,
		parts: Vec::new(),
		memory: None,
		read: revision.read(),
		asked: None,
	})
}

impl Recheck {
	fn asking(asked: Asked, read: Vec<usize>) -> Self {
		Self {
			checked: Checked {
				program: None,
				diagnostics: Vec::new(),
			},
			parts: Vec::new(),
			memory: None,
			read,
			asked: Some(asked),
		}
	}
}

impl<'tree> Checker<'tree> {
	fn new(
		tree: &'tree TypedSyntaxTree,
		modules: Modules<'tree>,
		target: Target,
		error_types: ErrorTypes,
		revision: Revision,
	) -> Self {
		Self {
			tree,
			modules,
			target,
			types: Types::default(),
			error_types,
			generics: Default::default(),
			compile_time: Default::default(),
			names: Names::default(),
			declared_types: Vec::new(),
			diagnostics: Vec::new(),
			functions: Vec::new(),
			method_owner: None,
			declared: 0,
			producer: 0,
			generated: HashMap::default(),
			discarded_closures: 0,
			type_scope: None,
			top_level_values: Vec::new(),
			globals: Default::default(),
			exclusive: Vec::new(),
			shared: Vec::new(),
			computations: Vec::new(),
			components: Components::default(),
			foreign: Default::default(),
			derived: derived::Functions::default(),
			relations: Relations::default(),
			function_names: OnceCell::new(),
			changing_unwritten: OnceCell::new(),
			callbacks: Default::default(),
			open_types: Vec::new(),
			open_unions: Vec::new(),
			field_defaults: Vec::new(),
			postponed: None,
			depth: 0,
			depth_errors: 0,
			loops: LoopPass::default(),
			reads_chain: None,
			reads_side: None,
			chain: None,
			caller: None,
			holder: None,
			graph: Vec::new(),
			cycles: Vec::new(),
			revision,
			deepest: 0,
			inferring: None,
		}
	}

	fn check_entries(
		&mut self,
		roots: &[usize],
		entry: usize,
	) -> (Option<CheckedBody>, Vec<Test>, usize) {
		let tree = self.tree;
		self.declare_modules(roots, entry);
		// What the files declare can depend on a value that the check asks for.
		let has_errors = self.diagnostics.iter().any(Diagnostic::is_error);
		if has_errors && !self.asks() && roots.len() > 1 {
			self.revision.is_stale = true;
			return (None, vec![], 0);
		}
		self.check_declarations(0, 0);
		self.declared = self.functions.len();
		self.compare_files();
		let statements = syntax::module(tree, roots[entry]);
		self.check_marks();
		self.check_initializers();
		self.check_statics(|checker, scope| !checker.modules.is_block(scope));
		if self.revision.is_part
			&& self.modules.is_complete()
			&& self.diagnostics.iter().any(Diagnostic::is_error)
		{
			// The check of the whole program reports it.
			self.revision.is_stale = true;
			return (None, vec![], 0);
		}
		let mut tests = Vec::new();
		let entry = if self.modules.is_test() {
			crate::testing::check(self, statements, &mut tests)
		} else {
			statements::top_level(self, statements, roots[entry])
		};
		let executable = self.finish_functions();
		self.check_exclusive_calls();
		self.check_shared();
		self.check_callbacks();
		self.check_computations();
		// Only the whole program knows the order of its start.
		let entry = entry.and_then(|entry| match self.revision.is_part {
			true => checked_body(Body::new(ReturnRule::TopLevel), Block::default()),
			false => Some(entry),
		});
		(entry, tests, executable)
	}

	pub fn text(&self, name: Name) -> &'tree str {
		self.modules.name(self.tree, name)
	}

	pub fn span(&self, index: usize) -> SourceSpan {
		syntax::span(self.tree, index)
	}

	pub fn error(&mut self, code: &'static str, message: impl Into<String>, span: SourceSpan) {
		// A program can only correct the types that it gives to the code of the library.
		let span = self.asked_at(span);
		match self.loops.rehearsing {
			// A generic argument probe can be the only check of an expression
			// when inference fails. Preserve a depth refusal in that case.
			Some(Rehearsal::Loop) if !self.generics.probing => return,
			Some(Rehearsal::Loop) if code != codes::DEPTH_LIMIT => {
				let refusal = &mut self.generics.refusal;
				refusal.get_or_insert_with(|| (code, message.into(), span));
				return;
			}
			Some(Rehearsal::Default) if code != codes::DEPTH_LIMIT => {
				let error = Diagnostic::error(message, span).with_code(code);
				self.postponed.get_or_insert(error);
				return;
			}
			_ => {}
		}
		let is_said = |known: &Diagnostic| known.span == span && known.code == Some(code);
		// The same code is checked again for each value of the constants around it.
		let around = self.constants_around();
		if around.is_some() && self.diagnostics.iter().any(is_said) {
			return;
		}
		let message = match around {
			Some(around) => format!("{} (with {around})", message.into()),
			None => message.into(),
		};
		if code == codes::DECLARED_TWICE
			&& self.diagnostics.iter().any(|d| {
				d.span == span
					&& matches!(
						d.code,
						Some(codes::FILE_NAME_CONFLICT | codes::DECLARED_TWICE)
					)
			}) {
			return;
		}
		if code == codes::DEPTH_LIMIT {
			self.depth_errors += 1;
			if self.depth_errors > 1 {
				return;
			}
		}
		self.diagnostics
			.push(Diagnostic::error(message, span).with_code(code));
	}

	pub fn warning(&mut self, code: &'static str, message: impl Into<String>, span: SourceSpan) {
		let is_derived = self.modules.derived_scope() == Some(self.modules.file());
		if self.loops.rehearsing.is_some() || is_derived {
			return;
		}
		let warning = Diagnostic::warning(message, span).with_code(code);
		if let Some(holder) = self.holder {
			self.functions[holder].warnings.push(warning.clone());
		}
		self.diagnostics.push(warning);
	}

	pub fn later(&mut self, later: Later, span: SourceSpan) {
		let Later { construct, level } = later;
		self.error(
			codes::LATER_LEVEL,
			format!("{construct} is not available yet (language level {level})"),
			span,
		);
	}

	/// A declaration needed on demand is checked only once, even if a loop rehearsal
	/// needs it first. The next pass sees its result.
	pub fn once<T>(&mut self, caller: Option<usize>, check: impl FnOnce(&mut Self) -> T) -> T {
		let result = self.apart(caller, check);
		self.loops.changed = true;
		result
	}

	/// Checks code whose calls and loops are its own.
	pub fn apart<T>(&mut self, caller: Option<usize>, check: impl FnOnce(&mut Self) -> T) -> T {
		// Nobody sees what the body of a function with a complete signature uses.
		let hidden = caller.is_some_and(|caller| {
			let entry = &self.functions[caller];
			!entry.infers || self.modules.hidden && self.modules.is_block(entry.scope)
		});
		let hidden = std::mem::replace(&mut self.modules.hidden, hidden);
		let caller = std::mem::replace(&mut self.caller, caller);
		let loops = std::mem::take(&mut self.loops);
		let result = check(self);
		self.modules.hidden = hidden;
		self.caller = caller;
		let changed = std::mem::replace(&mut self.loops, loops).changed;
		self.loops.changed |= changed;
		result
	}

	/// Runs `check` on code that nests `levels` deeper, or refuses the code when it would pass
	/// `MAXIMUM_DEPTH`: the checker and every later stage walk it with plain recursion.
	pub fn nested<T>(
		&mut self,
		span: SourceSpan,
		levels: usize,
		check: impl FnOnce(&mut Self) -> Option<T>,
	) -> Option<T> {
		if !self.enter(levels, span) {
			return None;
		}
		let result = check(self);
		self.depth -= levels;
		result
	}

	/// Goes `levels` deeper, or reports once that the code is too deep.
	pub fn enter(&mut self, levels: usize, span: SourceSpan) -> bool {
		if self.depth + levels <= MAXIMUM_DEPTH {
			self.depth += levels;
			self.deepest = self.deepest.max(self.depth);
			return true;
		}
		let advice = match self.inferring {
			Some(name) => format!(", or write the result type of `{name}`"),
			None => String::new(),
		};
		let message = format!(
			"This code nests deeper than {MAXIMUM_DEPTH} levels: split it into smaller parts{advice}"
		);
		self.error(codes::DEPTH_LIMIT, message, span);
		false
	}

	/// Whether the parser reported an error on this code: the checker reports nothing more.
	pub fn parser_reported(&self, span: SourceSpan) -> bool {
		self.tree.diagnostics.iter().any(|diagnostic| {
			diagnostic.is_error()
				&& span.start < diagnostic.span.end.max(diagnostic.span.start + 1)
				&& diagnostic.span.start < span.end.max(span.start + 1)
		})
	}

	/// Resolve built-ins after lexical declarations and aliases.
	pub fn sees_prelude(&self, body: &Body, name: &str) -> bool {
		body.lookup(name).is_none() && !self.modules.has_binding(name)
	}

	pub fn check_binding(&mut self, name: Name) {
		self.check_binding_at(self.text(name), name.span());
	}

	fn check_binding_at(&mut self, text: &str, span: SourceSpan) {
		if reserved_namespace(text) {
			self.error(
				codes::RESERVED_NAMESPACE,
				format!("`{text}` is reserved for namespace access. Choose another name"),
				span,
			);
		} else if prelude_level(text).is_some()
			&& !self.modules.is_library(self.modules.file())
			&& (text != "arguments" || self.modules.role() == Role::Standalone)
			&& !self
				.diagnostics
				.iter()
				.any(|d| d.span == span && d.code == Some(codes::SHADOWED_PRELUDE))
		{
			self.warning(
				codes::SHADOWED_PRELUDE,
				format!("This declaration hides `{text}` from the prelude"),
				span,
			);
		}
	}

	/// A declaration outside a type can be private inside a namespace.
	pub fn valid_name(&mut self, name: Name) -> bool {
		let text = self.text(name);
		if text.starts_with('#') && !self.modules.is_member(name) {
			self.error(
				codes::PRIVATE_NAMESPACE_MEMBER,
				"Declare a private member inside a namespace or type",
				name.span(),
			);
			return false;
		}
		!syntax::is_marked(text) || self.misplaced_mark(name.span())
	}

	/// Tags and key sets identify public members.
	pub fn public_key(&mut self, name: &str, span: SourceSpan) -> Option<()> {
		if name.starts_with('#') {
			self.error(
				codes::PRIVATE_MEMBER,
				"Use a public name here. Only fields and functions of a type can be private",
				span,
			);
			return None;
		}
		Some(())
	}

	/// Declares a local, after refusing its name or a second declaration in the same scope.
	/// A refused local is still declared, without type, so that its uses report nothing.
	pub fn declare(
		&mut self,
		body: &mut Body<'tree>,
		name: Name,
		kind: LocalKind,
		value_type: Option<Type>,
	) -> Option<LocalId> {
		let valid = self.valid_name(name);
		let value_type = value_type.filter(|_| valid);
		let is_kept = kind.is_mutable() || kind == LocalKind::Let && body.is_top_level();
		let value_type = value_type.filter(|&ty| !is_kept || self.kept_type(ty, name.span()));
		let local =
			self.declare_local(body, self.text(name).into(), name.span(), kind, value_type)?;
		valid.then_some(local)
	}

	pub fn declare_local(
		&mut self,
		body: &mut Body<'tree>,
		text: Cow<'tree, str>,
		span: SourceSpan,
		kind: LocalKind,
		value_type: Option<Type>,
	) -> Option<LocalId> {
		self.check_binding_at(&text, span);
		// a module value shares its scope with the functions and the types
		let is_function =
			|local: &LocalState| local.is_module_value && self.is_declared(None, &local.name);
		let duplicate = match body.declare(text, span, kind, value_type) {
			Ok(local) if !body.local(local).is_some_and(is_function) => return Some(local),
			Ok(local) => local,
			// the name is used by this declaration, which takes the place of the first one
			Err(existing) => {
				body.mark_read(existing);
				existing
			}
		};
		let text = &body.local(duplicate)?.name;
		self.error(
			codes::DECLARED_TWICE,
			format!("`{text}` is already declared in this scope: give this value another name"),
			span,
		);
		None
	}

	/// The name of the value declared at the top level with this text, if any.
	pub fn top_level_value(&self, text: &str) -> Option<Name> {
		self.top_level_values
			.iter()
			.copied()
			.find(|name| self.text(*name) == text && self.modules.owns(*name))
	}

	/// A neighboring module can help explain a failed lookup without making
	/// its name visible in the caller's scope.
	pub fn suggest_module(&mut self, name: &str, span: SourceSpan) -> bool {
		let Some(path) = self.modules.suggested_path(name) else {
			return false;
		};
		let mut message = format!("`{name}` is not declared. Use `{path}`");
		if !reserved_namespace(name) {
			message.push_str(&format!(" or declare `use {name} = {path}`"));
		}
		self.error(codes::UNDECLARED, message, span);
		true
	}

	/// Reports a name that is neither a local nor a function.
	pub fn unknown_name(&mut self, body: &Body<'tree>, name: &str, span: SourceSpan) {
		if name == syntax::EXTERN {
			let message = "Declare a function of C at the top of a file, in a type or in a namespace, with its name in plain text: `function close: (handle: c.Int) => c.Int = @extern(\"close\")`";
			return self.error(codes::FOREIGN_DECLARATION, message, span);
		}
		if self.modules.refused(name) {
			return;
		}
		if body.is_constant() && self.modules.is_local(name) {
			return self.unknown_value(name, span);
		}
		if self.modules.is_local(name) && self.modules.local_type(name).is_none() {
			let message = format!(
				"`{name}` has no type yet: use the `static` value that inspects it after the declaration of `{name}`"
			);
			self.error(codes::UNDECLARED, message, span);
			return;
		}
		if let Some(constant) = self.constant_named(name) {
			// The error of the constant already stands at its declaration.
			if constant.is_some() {
				let message = format!(
					"`{name}` is a value that the compiler computes: only a function can be called"
				);
				self.error(codes::NOT_CALLABLE, message, span);
			}
			return;
		}
		let is_later = |&item: &usize| {
			matches!(
				syntax::parameter(self.tree, item),
				syntax::Parameter::Typed { name: later, .. } if self.text(later) == name
			)
		};
		if body.pending_parameters.iter().any(is_later) {
			self.error(
				codes::LATER_PARAMETER,
				format!(
					"A default can only use earlier parameters. Move `{name}` before this parameter or pass the argument explicitly."
				),
				span,
			);
			return;
		}
		let prelude =
			prelude_level(name).filter(|_| name != "arguments" && self.sees_prelude(body, name));
		match prelude {
			Some(level @ 7..) => {
				self.error(
					codes::LATER_LEVEL,
					format!("`{name}` is not available yet (language level {level})"),
					span,
				);
			}
			Some(_) => self.type_as_value(span),
			None => {
				if self.suggest_module(name, span) {
					return;
				}
				let advice = if !body.pending_parameters.is_empty() {
					"a default can read only parameters declared before it"
				} else if body.return_rule == ReturnRule::Initializer {
					"declare it in this scope or qualify it with its module"
				} else if body.return_rule == ReturnRule::FieldDefault {
					"a default value reads no local and no other field"
				} else {
					"declare it with `let` or `mutable` first"
				};
				let message = format!("`{name}` is not declared: {advice}");
				self.error(codes::UNDECLARED, message, span);
			}
		}
	}

	pub fn type_as_value(&mut self, span: SourceSpan) {
		self.error(
			codes::TYPE_VALUE_CONTEXT,
			"This name denotes a type or a namespace. Construct a value or select a member",
			span,
		);
	}

	/// Whether an expression names a type.
	pub(crate) fn names_type(&self, index: usize) -> bool {
		let name = match syntax::view(self.tree, index) {
			View::Name(name) => name,
			_ => match syntax::generic_type(self.tree, index) {
				Some((name, _)) => name,
				None => return false,
			},
		};
		let text = self.text(name);
		matches!(text, "Type" | "Return" | "Parameters")
			|| self.bound_type(text).is_some()
			|| self.declared_type(text).is_some()
			|| prelude_level(text).is_some() && !self.modules.has_binding(text)
	}

	/// A call can name a prelude conversion, a ranged integer or a declared type.
	pub fn called_type(&self, body: &Body, index: usize) -> Option<&'tree str> {
		if let Some((name, _)) = syntax::generic_type(self.tree, index) {
			let name = self.text(name);
			return self
				.sees_prelude(body, name)
				.then(|| integer_base(name))
				.flatten()
				.map(|_| name);
		}
		let View::Name(name) = syntax::view(self.tree, index) else {
			return None;
		};
		let name = self.text(name);
		(body.lookup(name).is_none()
			&& (self.declared_type(name).is_some()
				|| (!self.modules.has_binding(name)
					&& conversion_type(name, self.target).is_some())))
		.then_some(name)
	}

	fn later_type(&mut self, name: &str, span: SourceSpan) -> bool {
		let Some(level @ 7..) = prelude_level(name) else {
			return false;
		};
		self.error(
			codes::LATER_LEVEL,
			format!("The type `{name}` is not available yet (language level {level})"),
			span,
		);
		true
	}

	/// A written type can be uninhabited. A void result cannot be stored.
	pub fn written_type(&mut self, index: usize, is_result: bool) -> Option<Type> {
		let ty = self.type_or_constraint(index, is_result)?;
		if let View::Name(name) = syntax::view(self.tree, index)
			&& self.bound_type(self.text(name)) == Some(ty)
		{
			return Some(ty);
		}
		if let Type::Object(id) = ty
			&& self
				.types
				.fields(id)
				.iter()
				.any(|field| field.required_method)
		{
			self.error(
				codes::GENERIC_CONSTRAINT_VALUE,
				"A required method belongs in a constraint. Give this value a type parameter with that constraint",
				self.span(index),
			);
			return None;
		}
		Some(ty)
	}

	pub fn type_or_constraint(&mut self, index: usize, is_result: bool) -> Option<Type> {
		let ty = self.read_type_expression(index, is_result)?;
		if ty == Type::Void && !is_result {
			self.error(
				codes::VOID_VALUE,
				"`Void` is the type of no value: a value can't have it",
				self.span(index),
			);
			return None;
		}
		Some(ty)
	}

	fn read_type_expression(&mut self, index: usize, is_result: bool) -> Option<Type> {
		let span = self.span(index);
		if syntax::reference_type(self.tree, index).is_some() {
			self.error(
				codes::STORED_REFERENCE,
				"A stored type owns its fields and elements. Use `in` on a reference binding, parameter or result",
				span,
			);
			return None;
		}
		if let View::Name(name) = syntax::view(self.tree, index)
			&& let Some(argument) = self.bound_type(self.text(name))
		{
			return Some(argument);
		}
		if let Some((template, arguments)) = self.generic_at(None, index) {
			return self.applied_type(template, arguments.unwrap_or_default(), span);
		}
		if syntax::is_arrow(self.tree, index) {
			return self.nested(span, 1, |checker| checker.function_type(index));
		}
		if let Some((arguments, errors)) = syntax::task_type(self.tree, index)
			&& !self.modules.has_binding("Task")
			&& self.bound_type("Task").is_none()
		{
			return self.nested(span, 1, |checker| {
				checker.written_task(arguments, errors, span)
			});
		}
		if let Some((name, arguments)) = syntax::generic_type(self.tree, index)
			&& !self.modules.has_binding(self.text(name))
			&& self.bound_type(self.text(name)).is_none()
		{
			let name = self.text(name);
			if let Some(base) = integer_base(name) {
				return self.ranged(base, arguments, span);
			}
			if let ("Optional", [inner]) = (name, arguments) {
				return self.written_optional(*inner, span);
			}
			if matches!(name, "Type" | "Return" | "Parameters") {
				return self.nested(span, 1, |checker| {
					checker.signature_type(name, arguments, span)
				});
			}
			if matches!(
				name,
				"Keys"
					| "DeepKeys"
					| "KeyType"
					| "Values"
					| "Pick"
					| "Omit"
					| "Record"
					| "Partial"
					| "Required"
					| "Uppercase"
					| "Lowercase"
					| "Capitalize"
			) {
				return self.nested(span, 1, |checker| {
					checker.collection_type_function(name, arguments, span)
				});
			}
			if name == "TypeFromSchema" {
				return self.type_from_schema(arguments, span);
			}
			if let Some(kind) = TableKind::named(name) {
				return self.nested(span, 1, |checker| checker.table_type(kind, arguments, span));
			}
			if name == "InlineArray" {
				return self.nested(span, 1, |checker| checker.inline_array(arguments, span));
			}
			if let (Some(storage), [item]) = (ArrayStorage::named(name), arguments) {
				let ty = self.written_type(*item, false)?;
				return self.checked_array(ty, storage, self.span(*item));
			}
			if name == "Tuple" {
				return self.tuple_type(arguments, span);
			}
			if name == "Pointer" {
				return self.nested(span, 1, |checker| checker.pointer_type(arguments, span));
			}
			if name == "Optional" || ArrayStorage::named(name).is_some() {
				let item = example_item(name);
				let message = format!("`{name}` needs one item type, as in `{name}<{item}>`");
				self.error(codes::UNKNOWN_TYPE, message, span);
				return None;
			}
			if self.later_type(name, span) {
				return None;
			}
		}
		if let Some((target, _)) = syntax::application(self.tree, index) {
			if let View::Access(operands) = syntax::view(self.tree, target) {
				self.qualified(None, operands)?;
			}
			let known = self.referenced_declaration(None, target).is_some()
				|| syntax::identifier(self.tree, target).is_some_and(|name| {
					let name = self.text(name);
					prelude_level(name).is_some()
						|| self.declared_type(name).is_some()
						|| self.bound_type(name).is_some()
				});
			if known {
				self.error(
					codes::GENERIC_ARITY,
					"This declaration takes no generic arguments",
					span,
				);
			} else if !self.suggest_type_path(target) {
				self.error(
					codes::UNKNOWN_TYPE,
					"This name does not identify a generic type",
					self.span(target),
				);
			}
			return None;
		}
		let name = match syntax::view(self.tree, index) {
			View::If { .. } | View::When { .. } | View::Do(_) => {
				return self.type_logic(index, is_result);
			}
			View::ErrorType => return self.error_type(span),
			View::Fields(items) => return self.fields_type(items),
			View::Enumeration(_) => return self.anonymous_enumeration(span),
			View::NamedUnion { .. } => return self.anonymous_union(span),
			View::Access(operands) => {
				let (union, member) = match self.qualified(None, operands)? {
					Some((Reference::Type(position), len)) if operands.len() == len => {
						return self.resolved(position, span);
					}
					Some((Reference::Type(position), len)) if operands.len() == len + 1 => {
						(self.resolved(position, span)?, &operands[len])
					}
					Some((
						Reference::Function(_) | Reference::Value(_) | Reference::Sleep,
						len,
					)) if len == operands.len() => {
						self.error(
							codes::TYPE_VALUE_CONTEXT,
							"This member denotes a value. Write a type here",
							span,
						);
						return None;
					}
					None if self.suggest_type_path(index) => return None,
					None if operands.len() == 2 => {
						(self.written_type(operands[0], false)?, &operands[1])
					}
					_ => {
						self.error(codes::UNKNOWN_TYPE, "This path does not name a type", span);
						return None;
					}
				};
				if let Type::Enumeration(id) = union
					&& let View::Name(name) = syntax::view(self.tree, *member)
				{
					return Some(self.enumeration_member(id, name, span)?.value_type());
				}
				return self.union_member(union, *member, span).map(Type::Tagged);
			}
			View::Optional(inner) => return self.written_optional(inner, span),
			View::Union(operands) => return self.written_union(operands, span),
			View::Arithmetic {
				operator: ArithmeticOperator::Subtract,
				operands,
			} => return self.type_difference(operands),
			_ if syntax::has_name_before_fields(self.tree, index, syntax::WORKER) => {
				let message = "Declare a worker with its fields and its methods, as in `type Stock = Worker { available: Integer }`";
				self.error(codes::UNKNOWN_TYPE, message, span);
				return None;
			}
			View::Object(members) => {
				return self.nested(span, 1, |checker| checker.object_type(members));
			}
			View::Name(name) => self.text(name),
			View::String(text) => return Some(self.types.add_literal(text)),
			View::Integer(literal) => {
				let number = crate::expressions::signed(literal);
				let base = if Interval::bounds(self.target).contains(Interval::exact(number)) {
					IntegerBase::Integer
				} else if i128::try_from(number).is_ok() {
					IntegerBase::Int128
				} else if number >= 0 {
					IntegerBase::UInt128
				} else {
					self.default_integer(number, span)?;
					return None;
				};
				return Some(Type::Integer(IntegerType {
					base,
					minimum: number,
					maximum: number,
				}));
			}
			View::Invalid => return None,
			View::Tuple { .. } => {
				self.error(
					codes::UNKNOWN_TYPE,
					"Write a tuple type as `Tuple<First, Second>`. Parentheses make a tuple value",
					span,
				);
				return None;
			}
			View::Boolean(value) => return Some(Type::BooleanLiteral(value)),
			View::Float(value) => {
				return self
					.rounded_float(value, Type::Float, span)
					.map(Type::float_literal);
			}
			View::Negate(inner) if let View::Float(value) = syntax::view(self.tree, inner) => {
				return self
					.rounded_float(-value, Type::Float, span)
					.map(Type::float_literal);
			}
			_ => {
				self.error(codes::UNKNOWN_TYPE, "Expected a type here", span);
				return None;
			}
		};
		if let Some(position) = self.declared_type(name) {
			return self.resolved(position, span);
		}
		if self.modules.refused(name) {
			return None;
		}
		let constant = self.constant_named(name);
		if let Some(constant) = &constant
			&& let constant = self.refined(constant.clone()?, span)
			&& let Some(ty) = self.exact_type(&constant)
		{
			return Some(ty);
		}
		let is_value = self.modules.has_binding(name) && !self.modules.is_local(name);
		if constant.is_some() || is_value {
			return self.value_as_type(name, span);
		}
		if let Some(value_type) = conversion_type(name, self.target) {
			return Some(value_type);
		}
		match name {
			_ if let Some(kind) = TableKind::named(name) => self.table_type(kind, &[], span),
			"Boolean" => Some(Type::Boolean),
			"String" => Some(Type::String),
			"Bytes" => Some(self.bytes()),
			"Range" => Some(self.range_type()),
			"None" => Some(Type::None),
			"Void" => Some(Type::Void),
			"Never" => Some(Type::Never),
			"Subscription" => Some(self.subscription()),
			"Pointer" => self.pointer_type(&[], span),
			"CString" => self.c_string(span),
			_ => {
				if self.modules.in_configuration()
					&& let Some(ty) = self.configuration_type(name)
				{
					return Some(ty);
				}
				if let Some(id) = self.builtin_error(name) {
					return Some(Type::Tagged(id));
				}
				if self.later_type(name, span) {
					return None;
				}
				if prelude_level(name).is_none() && self.suggest_module(name, span) {
					return None;
				}
				if self.modules.is_local(name) {
					return self.value_as_type(name, span);
				}
				let message = match name {
					name if name == "Optional" || ArrayStorage::named(name).is_some() => {
						let item = example_item(name);
						format!("Give `{name}` an item type, for example `{name}<{item}>`")
					}
					"Task" => "Write what the task gives, for example `Task<Integer>`".into(),
					"Tuple" => "Write the item types in `Tuple<First, Second>`".into(),
					"InlineArray" => {
						"Give an item type and capacity, for example `InlineArray<Integer, 4>`"
							.into()
					}
					"Fields" | "Enum" | "Union" | "Errors" => {
						format!("Declare the members with `type Name = {name} {{ … }}`")
					}
					_ => format!(
						"`{name}` is not a type: use `Integer`, `Float`, `Boolean` or `String`"
					),
				};
				self.error(codes::UNKNOWN_TYPE, message, span);
				None
			}
		}
	}

	fn value_as_type(&mut self, name: &str, span: SourceSpan) -> Option<Type> {
		let message =
			format!("`{name}` does not denote a type. Write its type or use `Type<{name}>`");
		self.error(codes::TYPE_VALUE_CONTEXT, message, span);
		None
	}

	fn written_union(&mut self, operands: &[usize], span: SourceSpan) -> Option<Type> {
		let mut types = Vec::with_capacity(operands.len());
		for &operand in operands {
			let value_type = self.written_type(operand, true)?;
			if value_type == Type::Void {
				self.error(
					codes::VOID_VALUE,
					"`Void` cannot be a union member. Use `None` for an absent value",
					self.span(operand),
				);
				return None;
			}
			types.push(value_type);
		}
		self.union(types, UnionSource::Written, span)
	}

	/// Written alternatives and inferred ones must be distinguishable after normalization. Two
	/// alternatives of one value are told apart by their values.
	pub fn union(
		&mut self,
		types: impl IntoIterator<Item = Type>,
		source: UnionSource,
		span: SourceSpan,
	) -> Option<Type> {
		let value_type = self.types.normalized_union(types, source);
		self.check_members(value_type, span).then_some(value_type)
	}

	fn check_members(&mut self, value_type: Type, span: SourceSpan) -> bool {
		let members = self.types.members(&value_type);
		if members.iter().any(|&member| self.is_open(member)) {
			self.open_unions.push((value_type, span));
			return true;
		}
		for (index, &first) in members.iter().enumerate() {
			let kind = self.types.kind(first);
			let Some(&second) = members[..index]
				.iter()
				.find(|&&other| match (first, other) {
					(Type::Integer(a), Type::Integer(b)) => {
						a.base.is_wide() == b.base.is_wide()
							&& !Interval::of(a).is_disjoint(Interval::of(b))
					}
					(Type::Object(a), Type::Object(b))
						if kind == Some(Kind::Object) && !self.types.is_tuple(b) =>
					{
						!self.types.distinguish_objects(a, b)
					}
					(Type::Pointer(_) | Type::Cell(_), other)
					| (other, Type::Pointer(_) | Type::Cell(_)) => other != Type::None,
					_ => self.types.holds(first, other) || self.types.holds(other, first),
				})
			else {
				continue;
			};
			let reason = match (first, second) {
				(Type::Object(_), Type::Object(_)) if kind == Some(Kind::Object) => {
					"each object needs a required field the other lacks or a distinct literal field"
				}
				(Type::Object(_), Type::Object(_)) => "both are tuples",
				(Type::Array(_), Type::Array(_)) => "both are arrays",
				(Type::Table(id), Type::Table(_)) if id.is_map() => "both are maps",
				(Type::Table(_), Type::Table(_)) => "both are sets",
				(Type::Array(_), _) | (_, Type::Array(_)) => "arrays and tuples share a kind",
				(Type::Integer(_), Type::Integer(_)) => "their ranges overlap",
				(Type::Function(_), Type::Function(_)) => "both are functions",
				(Type::Task(_), Type::Task(_)) => "both are tasks",
				(Type::Pointer(_), _) | (_, Type::Pointer(_)) => {
					"a pointer can only be itself or `none`"
				}
				(Type::Cell(_), _) | (_, Type::Cell(_)) => {
					"a shared value can only be itself or `none`"
				}
				_ => "both are numbers",
			};
			let message = format!(
				"Cannot distinguish `{}` from `{}`: {reason}. Use a named union",
				self.type_name(second),
				self.type_name(first)
			);
			self.error(codes::INDISTINGUISHABLE, message, span);
			return false;
		}
		true
	}

	/// Their objects have all their fields once no type is being read.
	pub(crate) fn check_open_unions(&mut self) {
		for (union, span) in std::mem::take(&mut self.open_unions) {
			self.check_members(union, span);
		}
	}

	/// `T?` and `Optional<T>` both mean `T | None`, including for `Never`.
	fn written_optional(&mut self, inner: usize, span: SourceSpan) -> Option<Type> {
		let inner = self.written_type(inner, true)?;
		if inner == Type::Void {
			let message = format!(
				"`{}` has no value, so it can't be optional",
				self.type_name(inner)
			);
			self.error(codes::OPTIONAL_WITHOUT_VALUES, message, span);
			return None;
		}
		Some(self.optional(inner))
	}

	/// The optional of a type, in its normal form: `T?` is `T?` and `None?` is `None`.
	pub fn optional(&mut self, value_type: Type) -> Type {
		self.types.union([Type::None, value_type])
	}

	/// The type of the values other than `none`, or nothing for `None`.
	pub fn without_none(&mut self, value_type: Type) -> Option<Type> {
		match value_type {
			Type::Union(union) if value_type.may_be_none() => {
				let remaining = &self.types.alternatives(union)[1..];
				Some(self.types.union(remaining.to_vec()))
			}
			Type::None => None,
			_ => Some(value_type),
		}
	}

	/// `Base<min = a, max = b>`: each bound is an optional integer constant
	/// inside the base range. A parameter can make a range uninhabited.
	fn ranged(&mut self, base: IntegerBase, arguments: &[usize], span: SourceSpan) -> Option<Type> {
		let whole = base.whole(self.target);
		let mut parameterized = false;
		let (mut minimum, mut maximum) = (None, None);
		for &index in arguments {
			let argument = syntax::supplied_argument(self.tree, index);
			let argument_span = self.span(index);
			let bound = match argument.map(|(name, _)| self.text(name)) {
				Some("min") if minimum.is_none() => &mut minimum,
				Some("max") if maximum.is_none() => &mut maximum,
				_ => {
					let message = format!(
						"A ranged integer takes `min = …` and `max = …`, once each, like `{}<min = 0, max = 9>`",
						base.name()
					);
					self.error(codes::INVALID_RANGE, message, argument_span);
					return None;
				}
			};
			let (_, expression) = argument?;
			let value = match self.constant_expression(expression, base) {
				Ok(bound) => {
					parameterized |= bound.from_parameter;
					bound.value
				}
				Err(ConstantError::Reported) => return None,
				Err(ConstantError::Invalid) => {
					self.error(
						codes::INVALID_RANGE,
						"An integer bound must be a constant integer",
						self.span(expression),
					);
					return None;
				}
			};
			*bound = (whole.minimum..=whole.maximum)
				.contains(&value)
				.then_some(value);
			if bound.is_none() {
				// only `Integer` has other bounds on JavaScript
				let (code, host) = match (base, i64::try_from(value)) {
					(IntegerBase::Integer, Ok(_)) => {
						(codes::OUTSIDE_JAVASCRIPT_BOUNDS, " on JavaScript")
					}
					_ => (codes::INVALID_RANGE, ""),
				};
				let message = format!(
					"{value} is outside the range of `{}`, which holds {} to {}{host}",
					base.name(),
					whole.minimum,
					whole.maximum
				);
				self.error(code, message, argument_span);
				return None;
			}
		}
		let ranged = IntegerType {
			base,
			minimum: minimum.unwrap_or(whole.minimum),
			maximum: maximum.unwrap_or(whole.maximum),
		};
		if ranged.minimum > ranged.maximum {
			if parameterized {
				return Some(Type::Never);
			}
			let message = format!(
				"This range is empty: its minimum {} is above its maximum {}",
				ranged.minimum, ranged.maximum
			);
			self.error(codes::INVALID_RANGE, message, span);
			return None;
		}
		Some(Type::Integer(ranged))
	}

	/// Reports the parameters and the local values never read. Called only for a body checked
	/// without error: in a body with one, a use may be missing because of it.
	pub fn report_unused(&mut self, body: &Body<'tree>) {
		self.escaping_writes(body);
		self.kept_functions(body);
		for local in body.unused() {
			let holds = |ty| self.types.holds_subscription(ty);
			let advice = match local.value_type.is_some_and(holds) {
				true => "start its name with `_`. The `watch` block runs as long as it exists",
				false => "remove it, or start its name with `_`",
			};
			let message = format!("`{}` is never used: {advice}", local.name);
			self.warning(codes::UNUSED_VALUE, message, local.name_span);
		}
	}

	fn finish(
		&mut self,
		mut entry: Option<CheckedBody>,
		mut tests: Vec<Test>,
		executable: usize,
	) -> (Checked, Option<Memory>) {
		if self
			.functions
			.iter()
			.any(|function| function.checked.is_none())
		{
			entry = None;
		}
		if let Some(entry) = &mut entry {
			self.startup(entry, &mut tests);
		}
		self.report_unused_constants();
		let mut diagnostics = std::mem::take(&mut self.diagnostics);
		if !diagnostics.iter().any(Diagnostic::is_error) && entry.is_none() {
			diagnostics.extend(self.postponed.take());
		}
		let is_valid = !diagnostics.iter().any(Diagnostic::is_error) && entry.is_some();
		let memory = is_valid.then(|| self.remember()).flatten();
		if self.revision.is_part {
			self.leave_others();
		}
		let functions = self.functions.iter_mut();
		let functions: Option<_> = functions.map(|function| function.checked.take()).collect();
		let is_specialized = self.error_types.is_specialized;
		self.check_generic_bodies();
		self.error_types.is_specialized = is_specialized;
		self.recall_generic_warnings();
		let memory =
			memory.and_then(|memory| self.complete(memory, &diagnostics, &self.diagnostics));
		self.types.set_open_error(self.error_types.all);
		let program = match (functions, entry) {
			(Some(functions), Some(entry)) => Some(Program {
				target: self.target,
				types: std::mem::take(&mut self.types),
				functions,
				modules: self.globals.storage(),
				declared: self.declared,
				executable,
				entry,
				tests,
			}),
			_ => None,
		};
		let checked = Checked {
			program,
			diagnostics,
		};
		(checked, memory)
	}

	fn validated(mut self, mut result: Checked) -> Checked {
		let diagnostics = &mut result.diagnostics;
		// A declaration can be reached from several concrete calls, followed
		// by a check under the same constraint.
		diagnostics.append(&mut self.diagnostics);
		diagnostics.retain(|d| !self.parser_reported(d.span));
		diagnostics.sort_by_key(|d| (d.span.start, d.span.end, d.code));
		diagnostics.dedup();
		if self.tree.has_errors() || diagnostics.iter().any(Diagnostic::is_error) {
			result.program = None;
		}
		result
	}
}

/// The checked body, when every local has a type.
pub fn checked_body(body: Body<'_>, block: Block) -> Option<CheckedBody> {
	let locals = 0..body.locals.len();
	let locals = locals.map(|position| checked_local(&body, LocalId(position as u32)));
	let locals = locals.collect::<Option<Vec<_>>>()?;
	let requirements = body.access.requirements.iter();
	let access = &body.access.interface;
	Some(CheckedBody {
		changes: access.changed_modules().collect(),
		// The program needs its turns only when its top level waits for something.
		is_async: body.is_async && (body.waits || body.return_rule != ReturnRule::TopLevel),
		requirements: requirements.map(|&(_, local)| local).collect(),
		returned: body.access.returned,
		modules: body.modules,
		stored_code: body.access.stored_code,
		locals,
		block,
		errors: body.errors,
		gives_fresh: false,
		renewed: body.renewed,
	})
}

/// The local as the lowering needs it, when it has a type.
pub(crate) fn checked_local(body: &Body<'_>, id: LocalId) -> Option<Local> {
	let position = id.0 as usize;
	let state = body.local(id)?;
	let access = &body.access;
	let is_slot = body.modules.iter().any(|&(slot, _)| slot == id);
	let is_mutable = matches!(
		state.kind,
		LocalKind::Mutable | LocalKind::State | LocalKind::ReadOnlyModule(_)
	);
	let writes_through = access.interface.mutates(position)
		|| (access.requirement(id)).is_some_and(|ty| access.interface.writes_requirement(ty))
		|| access.captures.writes(id)
		|| is_mutable && is_slot;
	Some(Local {
		is_temporary: state.name.is_empty() && !state.is_provider,
		projection: access.projections.get(&id).copied().map(Box::new),
		dependent: access.interface.dependent(position).cloned().map(Box::new),
		writes_through,
		is_taken: access.interface.takes(position),
		name: state.name.to_string(),
		is_binding: state.kind == LocalKind::Binding,
		names: state.capture_from.filter(|_| !state.is_snapshot),
		is_capture: state.capture_from.is_some() && state.is_read,
		is_snapshot: state.is_snapshot,
		direct_function: state.direct_function && state.capture_from.is_none(),
		item_of: state.item_of,
		is_lasting: state.capture_from.is_none() && body.is_lasting(id),
		is_state: state.kind == LocalKind::State,
		is_derived: state.kind.is_derived(),
		is_followed: state.is_followed && state.capture_from.is_some() && !state.is_snapshot,
		is_live: state.in_component && state.capture_from.is_some(),
		from_field: state.from_field,
		value_type: match (access.views.get(&id), body.derived.get(&id)) {
			(Some(view), _) => view.storage,
			(None, Some(derived)) => derived.place,
			(None, None) => state.value_type?,
		},
	})
}
