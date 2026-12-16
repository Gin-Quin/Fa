//! The interface of a file (design/parallel-pipeline.md §2.2), completed at
//! the end of its walk: everything the other files, the program analysis
//! and the backends of the other files read of it, so that nothing reads
//! another file's tree or analysis.
//!
//! - The functions of its types and their parameters (methods called from
//!   other files, named arguments).
//! - The values of its `static`s (folded where other files read them).
//! - The export names of its declarations (`counter$count`, `Item$score`).
//! - Its module-level declarations, each with the module-level declarations
//!   it uses: the initialization order of the program and `MOD007`
//!   (`program.rs`). They are collected in one pass over the tree, while it
//!   is still there.

use rustc_hash::{FxHashMap, FxHashSet};

use crate::analysis::{Callee, FieldValue, NodeFlags};
use crate::check::Walker;
use crate::check::modules::namespace_block;
use crate::ids::{DeclKey, NodeId, SymbolId};
use crate::lower::copies::{is_temporary, result_inputs};
use crate::modules::{Declared, KeyedDecl, Parameter, TypeFunction};
use crate::symbols::{Resolution, ScopeKind, SymbolKind};
use crate::syntax::{self, View};

impl Walker<'_> {
	/// Declarations selected at a generic application, including the
	/// methods required by their own generic owners.
	pub(super) fn selected_methods(&self, node: NodeId) -> Vec<DeclKey> {
		let mut selected = Vec::new();
		let Some(methods) = self.a.instantiated_methods.get(&node) else {
			return selected;
		};
		let mut pending: Vec<_> = methods.iter().collect();
		while let Some(method) = pending.pop() {
			selected.push(method.function);
			pending.extend(method.methods.iter());
		}
		selected
	}

	/// A fresh resource brings its destructor into the same dependency
	/// graph as an explicit call. The walk sees each owned field or union
	/// payload where it is produced, even if it then moves into a container.
	/// A container's element type alone (e.g. an empty array) owns nothing.
	fn implicit_destructor(&mut self, node: NodeId) -> Option<DeclKey> {
		let ty = self.type_of(node);
		let ty = self.member_data(ty).unwrap_or(ty);
		if !self.s.types.is_resource(ty)
			|| self.a.has_flags(node, NodeFlags::TYPE_EXPR)
			// The walk visits the inputs themselves. Asking whether each
			// forwarding node is temporary would descend through them again.
			|| matches!(self.view(node), View::Access { .. })
			|| result_inputs(&self.tree, &self.a, node).is_some()
			|| !is_temporary(&self.tree, &self.a, &self.s.types, node)
		{
			return None;
		}
		let method = self.type_function(ty, "destroy")?;
		Some(
			self.external_value_key(method)
				.unwrap_or_else(|| self.symbol_key(method)),
		)
	}

	/// Completes the interface of the file (its export and the members of
	/// its namespaces are published already).
	pub(super) fn publish_interface(&mut self, root: NodeId) {
		self.record_reference_sensitivity();
		// the function node of each function declaration
		let mut function_nodes: FxHashMap<NodeId, NodeId> = FxHashMap::default();
		for (&node, info) in &self.a.functions {
			function_nodes.insert(node, node);
			if let Some(declaration) = info.declaration {
				function_nodes.entry(declaration).or_insert(node);
			}
		}
		let function_of = |decl: NodeId| function_nodes.get(&decl).copied();
		let owners: Vec<_> = self
			.a
			.function_owners
			.iter()
			.map(|(&function, &owner)| (function, owner))
			.collect();
		let function_owners = owners
			.into_iter()
			.filter_map(|(function, owner)| self.node_key(owner).map(|owner| (function, owner)))
			.collect();
		let mut written_returns = FxHashMap::default();
		for &function in function_nodes.keys() {
			if let Some(origin) = self.written_function_return(function) {
				written_returns.insert(function, origin);
			}
		}
		let mut type_parameters = FxHashMap::default();
		for (&decl, params) in &self.generic_params {
			if self.a.type_decls.contains_key(&decl) {
				let params: Vec<_> = params
					.iter()
					.map(|&param| self.s.types.intern(crate::types::TypeKind::Param(param)))
					.collect();
				type_parameters.insert(decl, self.s.types.list(&params));
			}
		}
		let mut written_types = FxHashMap::default();
		let mut written_fields = FxHashMap::default();
		for (&decl, info) in &self.a.type_decls {
			for field in &info.fields {
				let origin = self
					.a
					.written_types
					.get(&field.node)
					.cloned()
					.map(crate::analysis::WrittenReturn::Named)
					.or_else(|| match self.s.types.kind(field.ty) {
						crate::types::TypeKind::Param(param) => info
							.generics
							.iter()
							.position(|&generic| generic == param)
							.map(|index| crate::analysis::WrittenReturn::Generic(index as u16)),
						_ => None,
					});
				if let Some(origin) = origin {
					written_fields.insert((decl, field.name), origin);
				}
			}
		}
		for (&symbol, written) in &self.written_type_keys {
			let data = self.a.symbols.symbol(symbol);
			if matches!(
				self.a.symbols.scope(data.scope).kind,
				ScopeKind::Module | ScopeKind::Namespace
			) {
				written_types.insert(data.decl_node, written.clone());
			}
		}
		let aliases: Vec<_> = self.a.type_decls.keys().copied().collect();
		for decl in aliases {
			if let View::TypeDecl { value, .. } | View::ExportType { value, .. } = self.view(decl)
				&& let Some(written) = self.written_origin(value)
			{
				written_types.insert(decl, written);
			}
		}

		// the functions of the types
		let mut type_functions: FxHashMap<NodeId, Vec<TypeFunction>> = FxHashMap::default();
		let mut called: Vec<NodeId> = Vec::new();
		let mut type_decls: Vec<(NodeId, Vec<SymbolId>)> = self
			.a
			.type_decls
			.iter()
			.map(|(&decl, info)| (decl, info.functions.clone()))
			.collect();
		// keys are given in a deterministic order (their disambiguators)
		type_decls.sort_unstable_by_key(|&(decl, _)| decl);
		for (decl, functions) in type_decls {
			let mut published = Vec::with_capacity(functions.len());
			for function in functions {
				let key = self.symbol_key(function);
				let symbol = self.a.symbols.symbol(function);
				let method = function_of(symbol.decl_node)
					.and_then(|node| self.a.function(node))
					.is_some_and(|info| {
						info.params.first().is_some_and(|param| {
							self.a.symbols.symbol(param.symbol).kind == SymbolKind::SelfParameter
						})
					});
				called.push(symbol.decl_node);
				published.push(TypeFunction {
					name: symbol.name,
					decl: symbol.decl_node,
					key,
					ty: symbol.ty,
					method,
				});
			}
			type_functions.insert(decl, published);
		}
		// the types declared inside the types (`Database.OpenError`)
		let mut nested_types: FxHashMap<NodeId, Vec<TypeFunction>> = FxHashMap::default();
		let mut scopes: Vec<(NodeId, crate::ids::ScopeId)> = self
			.a
			.type_decls
			.iter()
			.filter_map(|(&decl, info)| Some((decl, info.scope?)))
			.collect();
		scopes.sort_unstable_by_key(|&(decl, _)| decl);
		for (decl, scope) in scopes {
			let types: Vec<SymbolId> = self
				.a
				.symbols
				.scope(scope)
				.symbols
				.iter()
				.copied()
				.filter(|&symbol| self.a.symbols.symbol(symbol).kind == SymbolKind::Type)
				.collect();
			if types.is_empty() {
				continue;
			}
			let mut published = Vec::with_capacity(types.len());
			for symbol in types {
				let key = self.symbol_key(symbol);
				let data = self.a.symbols.symbol(symbol);
				published.push(TypeFunction {
					name: data.name,
					decl: data.decl_node,
					key,
					ty: data.ty,
					method: false,
				});
			}
			nested_types.insert(decl, published);
		}
		// the default values of the fields of the types, evaluated once here
		// when they are constant expressions (the typed literals of other
		// files fill them in: `FieldValue::Constant`)
		let mut field_defaults: FxHashMap<NodeId, Vec<_>> = FxHashMap::default();
		let mut with_defaults: Vec<(NodeId, Vec<(crate::ids::Sym, NodeId)>)> = self
			.a
			.type_decls
			.iter()
			.map(|(&decl, info)| {
				let defaults = info
					.fields
					.iter()
					.filter_map(|field| field.default.map(|default| (field.name, default)))
					.collect();
				(decl, defaults)
			})
			.filter(|(_, defaults): &(NodeId, Vec<_>)| !defaults.is_empty())
			.collect();
		with_defaults.sort_unstable_by_key(|&(decl, _)| decl);
		// Dense indices for the local graph of default expressions. A
		// type spread may give the same expression to several types.
		let mut default_index = Vec::new();
		if !with_defaults.is_empty() {
			default_index.resize(self.tree.nodes.len(), usize::MAX);
		}
		let mut default_uses: Vec<FxHashSet<DeclKey>> = Vec::new();
		let mut nested: Vec<Vec<usize>> = Vec::new();
		for (decl, defaults) in with_defaults {
			let mut published = Vec::with_capacity(defaults.len());
			for (name, default) in defaults {
				let index = &mut default_index[default.index()];
				if *index == usize::MAX {
					*index = default_uses.len();
					default_uses.push(FxHashSet::default());
					nested.push(Vec::new());
				}
				let value = if self.is_constant_expression(default, 0) {
					self.quiet += 1;
					let value = self.evaluate_at(default, default);
					self.quiet -= 1;
					value.filter(|value| !value.has_function())
				} else {
					None
				};
				published.push((name, value));
			}
			field_defaults.insert(decl, published);
		}
		// the functions other files call directly: exports, members, type functions
		let interface = &self.s.source_file(self.file).interface;
		called.extend(
			interface
				.export
				.iter()
				.chain(interface.members.values())
				.filter(|exported| exported.kind == SymbolKind::Function)
				.map(|exported| exported.decl),
		);
		let mut parameters: FxHashMap<NodeId, Vec<Parameter>> = FxHashMap::default();
		let mut generic_functions = FxHashMap::default();
		called.sort_unstable();
		called.dedup();
		for decl in called {
			let Some(node) = function_of(decl) else {
				continue;
			};
			let Some(info) = self.a.function(node) else {
				continue;
			};
			let params: Vec<(SymbolId, bool)> = info
				.params
				.iter()
				.map(|param| (param.symbol, param.default.is_some()))
				.collect();
			let generics = info.generics.clone();
			let only_called = self.only_called(node);
			let mut published = Vec::with_capacity(params.len());
			for (index, (param, has_default)) in params.into_iter().enumerate() {
				let key = self.symbol_key(param);
				let symbol = self.a.symbols.symbol(param);
				published.push(Parameter {
					name: symbol.name,
					decl: symbol.decl_node,
					key,
					kind: symbol.kind,
					ty: symbol.ty,
					has_default,
					only_called: index < 32 && only_called & (1 << index) != 0,
					kept: self.kept_parameters.contains(&param),
					borrowed: self.result_borrows.get(&param).copied().unwrap_or_default(),
					ends_in_call: self.ending_parameters.contains(&param),
					keeps_task: self.task_keeping_parameters.contains(&param),
				});
			}
			parameters.insert(decl, published);
			if generics.is_empty() {
				continue;
			}
			let generic_types: Vec<_> = generics
				.iter()
				.map(|&param| self.s.types.intern(crate::types::TypeKind::Param(param)))
				.collect();
			let generic_list = self.s.types.list(&generic_types);
			generic_functions.insert(
				decl,
				crate::modules::GenericFunction {
					generics: generic_list,
					requirements: crate::modules::generic_requirements(&self.s.types, &generics),
				},
			);
		}

		// the module-level declarations, the statics, what each declaration
		// uses. One pass over the tree after the walk, not during it: the
		// walk checks a hoisted declaration on demand, from wherever it is
		// first used, so its stack of declarations doesn't say which one
		// encloses a node in the text; here it is the nesting of the tree.
		// The pass reads only dense tables and allocates nothing per node.
		let module_level = |walker: &Self, symbol: SymbolId| {
			let data = walker.a.symbols.symbol(symbol);
			matches!(
				walker.a.symbols.scope(data.scope).kind,
				ScopeKind::Module | ScopeKind::Namespace
			)
		};
		let mut statics = FxHashMap::default();
		let mut declared: FxHashMap<NodeId, Declared> = FxHashMap::default();
		let mut uses: Vec<DeclKey> = Vec::new();
		// Group constructions by the exact defaults they take. Store the
		// indices together so even wide selections hash as one slice.
		let mut owners: FxHashMap<Vec<usize>, Vec<NodeId>> = FxHashMap::default();
		let mut selection = Vec::new();
		// the declarations enclosing the node visited, with the length of the
		// stack when they end
		let mut enclosing: Vec<(NodeId, usize)> = Vec::new();
		let mut stack: Vec<NodeId> = vec![root];
		let tree = std::sync::Arc::clone(&self.tree);
		while let Some(node) = stack.pop() {
			while enclosing
				.last()
				.is_some_and(|&(_, depth)| stack.len() < depth)
			{
				enclosing.pop();
			}
			if node.index() >= tree.nodes.len() {
				continue;
			}
			// a destructuring declares the names of its pattern, which its
			// value initializes: its whole subtree is theirs (the
			// initialization order reads what each value uses)
			let mut candidates = vec![node];
			if let View::Destructuring { pattern, .. } = syntax::view(&tree, node) {
				let mut names = vec![pattern];
				while let Some(name) = names.pop() {
					if self.a.symbols.symbol_of_decl(name).is_some() {
						candidates.push(name);
					}
					names.extend(syntax::children(&tree, name));
				}
			}
			for node in candidates {
				let Some(symbol) = self.a.symbols.symbol_of_decl(node) else {
					continue;
				};
				let data = self.a.symbols.symbol(symbol);
				let tracked = match data.kind {
					SymbolKind::Function => true,
					SymbolKind::Let
					| SymbolKind::Mutable
					| SymbolKind::Use
					| SymbolKind::MutableUse
					| SymbolKind::Reactive
					| SymbolKind::Derived
					| SymbolKind::Namespace
					| SymbolKind::Static
					| SymbolKind::Type => module_level(self, symbol),
					_ => false,
				};
				if tracked && !declared.contains_key(&node) {
					if data.kind == SymbolKind::Static
						&& let Some(value) = self.a.static_values.get(&symbol)
					{
						statics.insert(node, value.clone());
					}
					let declaration = Declared {
						value_type: match data.kind {
							SymbolKind::Mutable | SymbolKind::Reactive | SymbolKind::Let => data.ty,
							_ => crate::ids::TypeId::UNSET,
						},
						kind: data.kind,
						name: data.name,
						span: self.span(node),
						function: function_of(node),
						uses: Vec::new(),
						values_used: Vec::new(),
						thread_safe: matches!(
							self.s.types.kind(data.ty),
							crate::types::TypeKind::Sync(kind, _) if kind.is_handle()
						),
					};
					declared.insert(node, declaration);
					self.symbol_key(symbol);
					// its subtree is what is pushed above the current length
					enclosing.push((node, stack.len()));
				}
			}
			// A construction can precede the declaration of its defaults.
			if !default_uses.is_empty() {
				if default_index[node.index()] != usize::MAX {
					enclosing.push((node, stack.len()));
				}
				if let Some(object) = self.a.object(node) {
					selection.clear();
					for (_, field) in &object.fields {
						if let FieldValue::Default(default) = field {
							let index = default_index[default.index()];
							if index != usize::MAX {
								selection.push(index);
							}
						}
					}
					if !selection.is_empty() {
						for &(owner, _) in enclosing.iter().rev() {
							// Only taking the enclosing default can evaluate
							// this construction, even for a local type.
							if let Some(outer) = nested.get_mut(default_index[owner.index()]) {
								outer.extend_from_slice(&selection);
								break;
							}
							if let Some(group) = owners.get_mut(&selection) {
								group.push(owner);
							} else {
								owners.insert(selection.clone(), vec![owner]);
							}
						}
					}
				}
			}
			let used = match self.a.resolution(node) {
				_ if self.a.has_flags(node, NodeFlags::TYPE_EXPR) => None,
				Resolution::Local(symbol) if module_level(self, symbol) => {
					Some(self.symbol_key(symbol))
				}
				Resolution::External(key) => Some(key),
				_ => None,
			};
			let called = match self.a.calls.get(&node).map(|call| &call.callee) {
				Some(&Callee::Function(function)) => self.node_key(function),
				_ => None,
			};
			let selected = self.selected_methods(node);
			let destroy = self.implicit_destructor(node);
			for found in used
				.into_iter()
				.chain(called)
				.chain(selected)
				.chain(destroy)
			{
				uses.push(found);
				// Every enclosing declaration still records the use, but
				// only the innermost default evaluates it directly.
				let mut recorded = false;
				for &(decl, _) in enclosing.iter().rev() {
					if let Some(entry) = declared.get_mut(&decl) {
						entry.uses.push(found);
					} else if !recorded {
						default_uses[default_index[decl.index()]].insert(found);
						recorded = true;
					}
				}
			}
			stack.extend(syntax::children(&tree, node));
		}
		// Count consumers from actual selections, outward to their dependencies.
		// The members of a cycle share one collection.
		let components = crate::graph::components(&nested);
		let mut representative = vec![0; nested.len()];
		for component in &components {
			for &index in component {
				representative[index] = component[0];
			}
		}
		let mut consumers = vec![0usize; nested.len()];
		for &index in owners.keys().flatten() {
			consumers[representative[index]] += 1;
		}
		for component in components.iter().rev() {
			if consumers[component[0]] != 0 {
				for &child in component.iter().flat_map(|&index| &nested[index]) {
					consumers[representative[child]] += 1;
				}
			}
		}
		// The last consumer takes the larger allocation. A set keeps
		// overlapping paths from multiplying the same keys.
		for component in components {
			let owner = component[0];
			if consumers[owner] == 0 {
				continue;
			}
			let mut keys = std::mem::take(&mut default_uses[owner]);
			for index in component {
				keys.extend(default_uses[index].drain());
				for &child in &nested[index] {
					let child = representative[child];
					consumers[child] -= 1;
					let source = &mut default_uses[child];
					if consumers[child] == 0 {
						if keys.len() < source.len() {
							std::mem::swap(&mut keys, source);
						}
						keys.extend(std::mem::take(source));
					} else {
						keys.extend(source.iter().copied());
					}
				}
			}
			default_uses[owner] = keys;
		}
		let mut keys = FxHashSet::default();
		for (selection, mut declarations) in owners {
			keys.clear();
			for index in selection {
				keys.extend(default_uses[representative[index]].iter().copied());
			}
			declarations.sort_unstable();
			declarations.dedup();
			for owner in declarations {
				if let Some(entry) = declared.get_mut(&owner) {
					entry.uses.extend(keys.iter().copied());
				}
			}
		}
		for entry in declared.values_mut() {
			entry.uses.sort_unstable();
			entry.uses.dedup();
		}
		// the module-level values each function uses through its calls too
		let functions: Vec<NodeId> = (declared.iter())
			.filter(|(_, entry)| entry.kind == SymbolKind::Function)
			.map(|(&function, _)| function)
			.collect();
		for function in functions {
			let values = self
				.module_values_used(function)
				.as_deref()
				.unwrap_or_default()
				.to_vec();
			// a value of another file: its own key
			let keys: Vec<DeclKey> = values
				.into_iter()
				.map(|value| {
					self.proxy_decl(value)
						.and_then(|(module, decl)| {
							let interface = self.s.interface(module)?;
							interface
								.keys
								.iter()
								.find(|(_, keyed)| keyed.node == decl)
								.map(|(&key, _)| key)
						})
						.unwrap_or_else(|| self.symbol_key(value))
				})
				.collect();
			if let Some(entry) = declared.get_mut(&function) {
				entry.values_used = keys;
				entry.values_used.sort_unstable();
				entry.values_used.dedup();
			}
		}
		uses.sort_unstable();
		uses.dedup();

		let worker_work = self.worker_work();
		let export_names = self.export_names(root);
		let reads_target = self.a.reads_target;
		let externs = self.a.externs.clone();
		// where each key given is (the export and the members got theirs
		// when published)
		let keys: FxHashMap<DeclKey, KeyedDecl> = self
			.modules
			.keyed
			.iter()
			.map(|(&key, &symbol)| {
				let data = self.a.symbols.symbol(symbol);
				let keyed = KeyedDecl {
					node: data.decl_node,
					span: self.span(data.decl_node),
					name_span: data.name_span,
				};
				(key, keyed)
			})
			.collect();
		{
			let interface = &mut self.s.source_file_mut(self.file).interface;
			interface.type_functions = type_functions;
			interface.type_parameters = type_parameters;
			interface.nested_types = nested_types;
			interface.generic_functions = generic_functions;
		}
		let reachable = if self.implicit_writes.is_empty()
			&& self.key_sets.metadata.is_empty()
			&& self.a.derived_params.is_empty()
		{
			Default::default()
		} else {
			self.published_params()
		};
		let implicit_writes = self
			.implicit_writes
			.iter()
			.filter(|(param, _)| reachable.contains(param))
			.map(|(&param, writes)| (param, writes.clone()))
			.collect();
		let key_set_params = self
			.key_sets
			.metadata
			.iter()
			.filter(|(param, _)| reachable.contains(param))
			.map(|(&param, &info)| (param, info))
			.collect();
		let derived_params = self
			.a
			.derived_params
			.iter()
			.filter(|(param, _)| reachable.contains(param))
			.map(|(&param, &info)| (param, info))
			.collect();
		let key_set_applications = self.foreign_key_set_applications();
		let key_loop_params = self.key_sets.loop_params.iter().copied().collect();
		let reference_aliases = self
			.a
			.type_decls
			.keys()
			.copied()
			.filter(|&decl| match self.view(decl) {
				View::TypeDecl { value, .. } | View::ExportType { value, .. } => {
					self.contains_reference_type(value)
				}
				_ => false,
			})
			.collect();
		let reference_defaults = self
			.a
			.type_decls
			.keys()
			.copied()
			.filter_map(|decl| {
				let defaults: Vec<_> = self
					.reference_default_nodes(decl)
					.iter()
					.map(|default| default.is_some_and(|value| self.contains_reference_type(value)))
					.collect();
				defaults
					.iter()
					.any(|&reference| reference)
					.then_some((decl, defaults))
			})
			.collect();
		let interface = &mut self.s.source_file_mut(self.file).interface;
		interface.reference_aliases = reference_aliases;
		interface.reference_defaults = reference_defaults;
		interface.keys = keys;
		interface.externs = externs;
		interface.written_types = written_types;
		interface.written_returns = written_returns;
		interface.written_fields = written_fields;
		interface.function_owners = function_owners;
		interface.parameters = parameters;
		interface.implicit_writes = implicit_writes;
		interface.reference_layouts = self.a.reference_layouts.clone();
		interface.reference_origins = self.a.reference_origins.clone();
		interface.reference_sensitive = self.a.reference_sensitive.clone();
		interface.key_set_params = key_set_params;
		interface.derived_params = derived_params;
		interface.key_set_applications = key_set_applications;
		interface.key_loop_params = key_loop_params;
		interface.statics = statics;
		interface.field_defaults = field_defaults;
		interface.export_names = export_names;
		interface.declared = declared;
		interface.uses = uses;
		interface.reads_target = reads_target;
		interface.input_hash = self.std_library.input_hash;
		interface.worker_work = worker_work;
		interface.complete = true;
	}

	/// The type parameters the published interface reaches: those of the
	/// exported types, type functions, nested types and generic functions.
	pub(super) fn published_params(&self) -> rustc_hash::FxHashSet<crate::ids::ParamId> {
		let interface = &self.s.source_file(self.file).interface;
		let roots = interface.parameter_roots(&self.s.types);
		crate::modules::reachable_params(&self.s.types, roots)
	}

	/// What the work given to `WorkerPool.submit` uses (`worker_work`): the
	/// names of module-level declarations and the calls of functions in its
	/// body, or the function given by name.
	fn worker_work(&mut self) -> Vec<(DeclKey, crate::diagnostics::SourceSpan)> {
		let mut found = Vec::new();
		let works = self.a.submitted_works.clone();
		let tree = std::sync::Arc::clone(&self.tree);
		for work in works {
			let mut stack = vec![work];
			while let Some(node) = stack.pop() {
				let used = match self.a.resolution(node) {
					_ if self.a.has_flags(node, NodeFlags::TYPE_EXPR) => None,
					Resolution::Local(symbol) => {
						let data = self.a.symbols.symbol(symbol);
						let module_level = matches!(
							self.a.symbols.scope(data.scope).kind,
							ScopeKind::Module | ScopeKind::Namespace
						);
						(module_level || data.kind == SymbolKind::Function)
							.then(|| self.symbol_key(symbol))
					}
					Resolution::External(key) => Some(key),
					_ => None,
				};
				let called = match self.a.calls.get(&node).map(|call| &call.callee) {
					Some(&Callee::Function(function)) => self.node_key(function),
					_ => None,
				};
				for key in used.into_iter().chain(called) {
					found.push((key, self.span(node)));
				}
				stack.extend(syntax::children(&tree, node));
			}
		}
		found.sort_by_key(|&(key, span)| (span.start, span.end, key));
		found.dedup();
		found
	}

	/// The names the declarations other files may use are exported as: the
	/// export, the members of the namespaces (recursively), the functions
	/// of the types (`Type$name`).
	fn export_names(&self, root: NodeId) -> FxHashMap<NodeId, String> {
		let tree = &self.tree;
		let mut names = FxHashMap::default();
		let View::Module { statements } = syntax::view(tree, root) else {
			return names;
		};
		let own = export_identifier(&self.s.own_name(self.file).unwrap_or_else(|| {
			let module = self.s.module(self.file);
			module.rsplit('/').next().unwrap_or(module).to_string()
		}));
		for statement in statements.iter() {
			match syntax::view(tree, statement) {
				View::ExportValue { .. }
				| View::ExportFunction { .. }
				| View::ExportType { .. } => {
					names.entry(statement).or_insert_with(|| own.clone());
				}
				View::ExportNamespace(value) => {
					names.entry(statement).or_insert_with(|| own.clone());
					self.namespace_names(value, &own, &mut names);
				}
				View::Namespace { name, value } => {
					let prefix = tree.name(name).to_string();
					self.namespace_names(value, &prefix, &mut names);
				}
				_ => {}
			}
		}
		let types = &self.s.types;
		// a type declared inside a type is named after it: `Farm$Animal$make`
		let mut outer_of: FxHashMap<NodeId, NodeId> = FxHashMap::default();
		let mut decls: Vec<NodeId> = self.a.type_decls.keys().copied().collect();
		decls.sort_unstable();
		for &decl in &decls {
			let info = &self.a.type_decls[&decl];
			let Some(scope) = info.scope else {
				continue;
			};
			for &symbol in &self.a.symbols.scope(scope).symbols {
				let data = self.a.symbols.symbol(symbol);
				if data.kind == SymbolKind::Type {
					outer_of.insert(data.decl_node, decl);
				}
			}
		}
		let type_name_of = |decl: NodeId| {
			let mut parts = Vec::new();
			let mut current = decl;
			for _ in 0..64 {
				let Some(info) = self.a.type_decls.get(&current) else {
					break;
				};
				parts.push(types.syms.resolve(self.a.symbols.symbol(info.symbol).name));
				match outer_of.get(&current) {
					Some(&outer) => current = outer,
					None => break,
				}
			}
			parts.reverse();
			parts.join("$")
		};
		for (&decl_node, decl) in &self.a.type_decls {
			let type_name = type_name_of(decl_node);
			for &function in &decl.functions {
				let symbol = self.a.symbols.symbol(function);
				let name = types.syms.resolve(symbol.name);
				if !name.starts_with('#') {
					names
						.entry(symbol.decl_node)
						.or_insert_with(|| format!("{type_name}${name}"));
				}
			}
		}
		names
	}

	/// The export names of the members of a namespace (its braces `value`).
	fn namespace_names(&self, value: NodeId, prefix: &str, names: &mut FxHashMap<NodeId, String>) {
		let tree = &self.tree;
		let statements = match syntax::view(tree, value) {
			View::Block { statements } | View::Object { items: statements } => statements,
			_ => return,
		};
		for member in statements.iter() {
			let Some(symbol) = self.a.symbols.symbol_of_decl(member) else {
				continue;
			};
			let data = self.a.symbols.symbol(symbol);
			let name = self.s.types.syms.resolve(data.name);
			// a private member is only used inside its file (and tests aren't members)
			if name.starts_with('#') || data.kind == SymbolKind::Test {
				continue;
			}
			let qualified = format!("{prefix}${name}");
			if let Some(block) = namespace_block(tree, member) {
				self.namespace_names(block, &qualified, names);
			}
			names.insert(member, qualified);
		}
	}
}

/// The name of a file as an export name: itself when it is an identifier,
/// else `$` followed by it, each character an identifier can't hold
/// replaced by `$` (`async-tasks` is `$async$tasks`; no name of Fa code
/// starts with `$`).
fn export_identifier(name: &str) -> String {
	let valid = |character: char| character.is_ascii_alphanumeric() || character == '_';
	if name.chars().all(valid) && !name.starts_with(|first: char| first.is_ascii_digit()) {
		return name.to_string();
	}
	let escaped: String = name
		.chars()
		.map(|character| if valid(character) { character } else { '$' })
		.collect();
	format!("${escaped}")
}
