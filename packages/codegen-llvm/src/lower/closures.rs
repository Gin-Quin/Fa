//! Function values: lambdas, and functions used as values.
//!
//! A function value is a pair `{ ptr function, ptr environment }`. A lambda
//! is an `internal fastcc` function whose first parameter is its
//! environment: a block holding a copy of the locals of the enclosing
//! functions it reads, made when the lambda is evaluated, after the drop
//! and the copy of the environment (the function value owns it). A function
//! declaration used as a value goes through a thunk that ignores the
//! environment. Calling a function value is an indirect call, with the
//! signature of the value's own type.

use fa_analyzer::ids::{FileId, NodeId, SymbolId, TypeId};
use fa_analyzer::symbols::{Resolution, SymbolKind};
use fa_analyzer::syntax::{BindingKind, View};
use fa_analyzer::types::TypeKind;
use inkwell::module::Linkage;
use inkwell::types::{BasicMetadataTypeEnum, BasicType, BasicTypeEnum, FunctionType, StructType};
use inkwell::values::{BasicMetadataValueEnum, FunctionValue, PointerValue};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::error::Error;
use crate::lower::references::WriteBack;
use crate::lower::tasks::{MODE_OWNS, MODE_STARTED};
use crate::lower::values::{Repr, Scalar, Val};
use crate::lower::{FAST_CALLING_CONVENTION, Lowering, Slot};

impl<'ctx> Lowering<'_, 'ctx> {
	/// `{ ptr function, ptr environment }`.
	pub(crate) fn closure_type(&self) -> StructType<'ctx> {
		let pointer = self.pointer_type();
		self.context
			.struct_type(&[pointer.into(), pointer.into()], false)
	}

	/// The locals of enclosing functions (or of top-level blocks) that a
	/// lambda reads, itself or through the local functions it calls
	/// (`FnInfo::captures`), and the closures of the copying local functions
	/// it reaches ([`Self::reached_closures`]).
	pub(crate) fn find_captures(&mut self, lambda: NodeId) -> Vec<SymbolId> {
		if let Some(found) = self.found_captures.get(&(self.file, lambda)) {
			return found.clone();
		}
		let span = self.tree.spans[lambda.index()];
		let mut captures = Vec::new();
		let symbols = self.named_symbols(lambda);
		for &symbol in &symbols {
			let data = self.analysis.symbols.symbol(symbol);
			// declared outside the lambda, in a function or a top-level
			// block (the file's own locals are globals)
			let declared = self.tree.spans[data.decl_node.index()];
			let outside = declared.start < span.start || declared.start >= span.end;
			let variable = !matches!(
				data.kind,
				SymbolKind::Function | SymbolKind::Type | SymbolKind::Namespace
			);
			if variable && outside && self.is_block_local(symbol) && !captures.contains(&symbol) {
				captures.push(symbol);
			}
		}
		let mut more = self.reached_closures(lambda, &symbols);
		if let Some(info) = self.analysis.functions.get(&lambda) {
			more.extend(info.captures.iter().copied());
		}
		for symbol in more {
			if self.is_block_local(symbol) && !captures.contains(&symbol) {
				captures.push(symbol);
			}
		}
		captures.sort();
		self.found_captures
			.insert((self.file, lambda), captures.clone());
		captures
	}

	/// What the local functions a node names (a `start do` block) need of
	/// the locals around them: their captures, or their closure when they
	/// copy where declared.
	pub(crate) fn named_functions_captures(&mut self, node: NodeId) -> Vec<SymbolId> {
		let symbols = self.named_symbols(node);
		let mut captures = Vec::new();
		for function in self.named_local_functions(node, &symbols) {
			let declaration = self.analysis.symbols.symbol(function).decl_node;
			if self.copies_at_declaration(declaration) {
				captures.push(function);
			} else {
				captures.extend(self.find_captures(self.analysis.functions[&declaration].lambda));
			}
		}
		captures
	}

	/// The names a lambda's body resolves to locals, nested functions
	/// included (a named argument's label names the callee's parameter: it
	/// reads nothing).
	pub(super) fn named_symbols(&self, lambda: NodeId) -> Vec<SymbolId> {
		let mut symbols = Vec::new();
		let mut stack = vec![lambda.index()];
		while let Some(node) = stack.pop() {
			let n = NodeId::new(node);
			if let Resolution::Local(symbol) = self.analysis.resolution(n) {
				symbols.push(symbol);
			}
			// a reference to a `state` value: its source too
			symbols.extend(self.reactive_values_at(n));
			if let View::Call { callee, arguments } = self.view(n) {
				stack.push(callee.index());
				for argument in arguments.iter() {
					let value = match self.view(argument) {
						View::Assignment {
							value: Some(value), ..
						} => value,
						_ => argument,
					};
					stack.push(value.index());
				}
			} else {
				self.tree.nodes[node].for_each_child(|child| stack.push(child));
			}
		}
		symbols
	}

	/// The local functions a lambda names (through their aliases), declared
	/// outside it and not around it, in a function or a top-level block: a
	/// module-level function can't name a local one.
	pub(super) fn named_local_functions(
		&mut self,
		lambda: NodeId,
		symbols: &[SymbolId],
	) -> Vec<SymbolId> {
		let span = self.tree.spans[lambda.index()];
		let mut functions = Vec::new();
		let mut seen = FxHashSet::default();
		for &symbol in symbols {
			if self.analysis.symbols.symbol(symbol).kind != SymbolKind::Function {
				continue;
			}
			let Some(function) = self.aliased_function(symbol) else {
				continue;
			};
			let place = self.tree.spans[self.analysis.symbols.symbol(function).decl_node.index()];
			let outside = place.start < span.start || place.start >= span.end;
			let around = place.start <= span.start && place.end >= span.end;
			if outside && !around && self.is_block_local(function) && seen.insert(function) {
				functions.push(function);
			}
		}
		functions
	}

	/// An observer keeps the borrowed environment of a local function it
	/// calls. Its nested nonescaping lambdas can borrow that environment
	/// too, even when the observer also holds a snapshot of a capture.
	fn through_observer(&self, lambda: NodeId, declaration: NodeId) -> bool {
		let position = self.tree.spans[declaration.index()].start;
		let parents = self.parents();
		let mut current = lambda.index();
		while current != usize::MAX {
			let span = self.tree.spans[current];
			if span.start <= position && position < span.end {
				break;
			}
			let node = NodeId::new(current);
			match self.view(node) {
				View::Watch(_)
				| View::Declaration {
					kind: BindingKind::Derived,
					..
				} => return true,
				View::Lambda { .. } if self.analysis.escapes.contains(&node) => break,
				View::Start(_) => break,
				_ => {}
			}
			current = parents[current];
		}
		false
	}

	/// The local functions whose bound environments a lambda reaches: those it
	/// names, and those the other local functions it names reach. Computed
	/// once per strongly connected component of the local functions
	/// (Tarjan's algorithm), so a call graph is walked once, whatever its
	/// paths and cycles.
	/// `symbols`: the names of its body ([`Self::named_symbols`]).
	fn reached_closures(&mut self, lambda: NodeId, symbols: &[SymbolId]) -> Vec<SymbolId> {
		if !self
			.capture_reach
			.reached
			.contains_key(&(self.file, lambda))
		{
			self.reach_component(lambda, Some(symbols));
		}
		self.capture_reach.reached[&(self.file, lambda)].clone()
	}

	/// Tarjan's visit of `lambda`: its low link.
	/// `named`: the names of its body, when already found.
	fn reach_component(&mut self, lambda: NodeId, named: Option<&[SymbolId]>) -> usize {
		let key = (self.file, lambda);
		let index = self.capture_reach.index.len();
		self.capture_reach.index.insert(key, index);
		self.capture_reach.stack.push(lambda);
		let mut low = index;
		let mut reached = Vec::new();
		let symbols = match named {
			Some(symbols) => symbols.to_vec(),
			None => self.named_symbols(lambda),
		};
		for function in self.named_local_functions(lambda, &symbols) {
			let declaration = self.analysis.symbols.symbol(function).decl_node;
			if self.copies_at_declaration(declaration)
				|| (self.observer_borrows_function(declaration)
					&& self.through_observer(lambda, declaration))
			{
				reached.push(function);
				continue;
			}
			let callee = self.analysis.functions[&declaration].lambda;
			let callee_key = (self.file, callee);
			if let Some(found) = self.capture_reach.reached.get(&callee_key) {
				reached.extend(found.iter().copied());
			} else if let Some(&other) = self.capture_reach.index.get(&callee_key) {
				// on the stack: the same component
				low = low.min(other);
			} else {
				low = low.min(self.reach_component(callee, None));
				if let Some(found) = self.capture_reach.reached.get(&callee_key) {
					reached.extend(found.iter().copied());
				}
			}
		}
		self.capture_reach.partial.insert(lambda, reached);
		if low == index {
			// the component is complete: one set for all its members
			let mut members = Vec::new();
			while let Some(member) = self.capture_reach.stack.pop() {
				members.push(member);
				if member == lambda {
					break;
				}
			}
			let mut union: Vec<SymbolId> = Vec::new();
			let mut seen = FxHashSet::default();
			for member in &members {
				for symbol in self
					.capture_reach
					.partial
					.remove(member)
					.unwrap_or_default()
				{
					if seen.insert(symbol) {
						union.push(symbol);
					}
				}
			}
			for member in members {
				self.capture_reach
					.reached
					.insert((self.file, member), union.clone());
			}
		}
		low
	}

	/// The local function `symbol` names, through `function` aliases
	/// (`function alias = read`): one with an analyzed body.
	fn aliased_function(&self, mut symbol: SymbolId) -> Option<SymbolId> {
		let mut seen = Vec::new();
		while !seen.contains(&symbol) {
			seen.push(symbol);
			let decl = self.analysis.symbols.symbol(symbol).decl_node;
			if self.analysis.functions.contains_key(&decl) {
				return Some(symbol);
			}
			let View::Function { value, .. } = self.view(decl) else {
				return None;
			};
			let Resolution::Local(target) = self.analysis.resolution(value) else {
				return None;
			};
			symbol = target;
		}
		None
	}

	/// A local of a function, or of a block of the top-level code: not a
	/// global of the file.
	pub(crate) fn is_block_local(&mut self, symbol: SymbolId) -> bool {
		let scope = self.analysis.symbols.symbol(symbol).scope;
		self.owner_of_scope(scope).is_some()
			|| self.analysis.symbols.is_top_level_block_local(symbol)
	}

	/// The struct of an environment: its drop and its copy, then the
	/// captured values (or pointers to them).
	fn environment_type(
		&mut self,
		captures: &[SymbolId],
		by_reference: bool,
	) -> Result<StructType<'ctx>, Error> {
		let mut fields: Vec<BasicTypeEnum<'ctx>> =
			vec![self.pointer_type().into(), self.pointer_type().into()];
		if by_reference {
			// the captured places, then the sources of its captured parameters
			let count = captures.len() + self.captured_sources(captures).len();
			fields.extend((0..count).map(|_| BasicTypeEnum::from(self.pointer_type())));
			return Ok(self.context.struct_type(&fields, false));
		}
		for &symbol in captures {
			let data = self.analysis.symbols.symbol(symbol);
			let repr = self.repr_of(data.ty, data.decl_node.index())?;
			fields.push(self.llvm_type(repr));
		}
		Ok(self.context.struct_type(&fields, false))
	}

	/// Loads the captured values of a lambda from its environment into slots
	/// of its own (returns the slots they replace, to restore after).
	pub(crate) fn bind_captures(
		&mut self,
		environment: PointerValue<'ctx>,
		captures: &[SymbolId],
		by_reference: bool,
	) -> Result<Vec<(SymbolId, Option<Slot<'ctx>>)>, Error> {
		let structure = self.environment_type(captures, by_reference)?;
		let mut saved = Vec::new();
		for (index, &symbol) in captures.iter().enumerate() {
			let data = self.analysis.symbols.symbol(symbol);
			let pointer =
				self.builder
					.build_struct_gep(structure, environment, index as u32 + 2, "")?;
			if by_reference {
				// the variable itself, or the place a reference designates, in
				// that place's layout (an entry, a row, a nullable address;
				// `nullable_references` records the last, read by the body),
				// or the copy of an escaping closure around
				let pointer = self
					.builder
					.build_load(self.pointer_type(), pointer, "")?
					.into_pointer_value();
				let repr = self.captured_repr(symbol)?;
				saved.push((symbol, self.bind_captured_address(symbol, pointer, repr)?));
				continue;
			}
			let repr = self.repr_of(data.ty, data.decl_node.index())?;
			let value = self.builder.build_load(self.llvm_type(repr), pointer, "")?;
			let slot = self.captured_copy_slot(symbol, repr)?;
			self.builder.build_store(slot.pointer, value)?;
			// a started task's own copy: its starter drops the environment
			self.started_copy(slot, MODE_STARTED | MODE_OWNS)?;
			saved.push((symbol, self.slots.insert(symbol, slot)));
		}
		let first = captures.len() as u32 + 2;
		let sources = if by_reference {
			self.captured_sources(captures)
		} else {
			Vec::new()
		};
		for (index, symbol) in sources.into_iter().enumerate() {
			let field =
				self.builder
					.build_struct_gep(structure, environment, first + index as u32, "")?;
			let slot = self.builder.build_load(self.pointer_type(), field, "")?;
			self.param_sources.insert(symbol, slot.into_pointer_value());
		}
		Ok(saved)
	}

	/// The instance of a lambda of a generic function (or of a generic
	/// lambda, whose own parameters are `own`): declared for the bindings of
	/// the instance being lowered, lowered at the end. Its key in
	/// `instances` is the lambda and the representations of every bound
	/// parameter, in the order of their ids.
	pub(crate) fn lambda_instance(&mut self, node: NodeId, own: &[Repr]) -> Result<NodeId, Error> {
		let Some(info) = self.generic_functions.get(&node).cloned() else {
			return Err(self.unsupported(node.index(), "this lambda"));
		};
		let mut bindings = self.bindings.borrow().clone();
		for (&param, &repr) in info.generics.iter().zip(own) {
			bindings.insert(param, repr);
		}
		let mut entries: Vec<(fa_analyzer::ids::ParamId, Repr)> = bindings
			.iter()
			.map(|(&param, &repr)| (param, repr))
			.collect();
		entries.sort_by_key(|(param, _)| *param);
		let reprs: Vec<Repr> = entries.iter().map(|(_, repr)| *repr).collect();
		let mut values: Vec<_> = entries
			.iter()
			.map(|(param, _)| {
				self.type_bindings
					.borrow()
					.get(param)
					.copied()
					.unwrap_or(TypeId::UNKNOWN)
			})
			.collect();
		values.extend(self.sorted_value_bindings());
		let mut methods: Vec<_> = self
			.method_bindings
			.borrow()
			.iter()
			.filter_map(|(param, method)| {
				entries
					.iter()
					.position(|(bound, _)| bound == param)
					.map(|index| fa_analyzer::analysis::GenericMethod {
						parameter: index as u16,
						..method.clone()
					})
			})
			.collect();
		methods.sort_by_key(|method| (method.parameter, method.name));
		if let Some(key) =
			self.instances
				.get(&(node, reprs.clone(), values.clone(), methods.clone()))
		{
			return Ok(*key);
		}
		let saved = self.bindings.replace(bindings);
		let suffix = format!(".{}", self.instances.len());
		let function = self.declare_function(node, info, &suffix);
		self.bindings.replace(saved);
		let function = function?;
		// a key that is no node of the tree
		let key = NodeId::new(
			self.tree.nodes.len() + self.instances.len() + self.callback_instances.len() + 1,
		);
		self.functions.insert(key, function);
		self.instances.insert((node, reprs, values, methods), key);
		self.pending_instances.push((self.file, key));
		Ok(key)
	}

	/// A lambda evaluated: its function and a new environment.
	pub(crate) fn lambda_value(&mut self, node: NodeId) -> Result<Val<'ctx>, Error> {
		// a generic lambda (`generic_values.rs`)
		if self
			.generic_functions
			.get(&node)
			.is_some_and(|info| !info.generics.is_empty() && info.declaration.is_none())
		{
			return self.generic_lambda_value(node, node);
		}
		let key = if self.functions.contains_key(&node) {
			node
		} else {
			self.lambda_instance(node, &[])?
		};
		let Some(function) = self.functions.get(&key).cloned() else {
			return Err(self.unsupported(node.index(), "this lambda"));
		};
		let (value, captures) = (function.value, function.captures.clone());
		let by_reference = function.by_reference;
		let environment = self.build_environment(&captures, by_reference, node)?;
		// an async lambda: its async instance too (tasks.rs)
		let entry =
			self.async_value_entry(&function, value.as_global_value().as_pointer_value(), false)?;
		let closure = self.make_closure(entry, environment, node)?;
		// a closure on the heap owns its environment
		Ok(if by_reference {
			closure
		} else {
			self.fresh(closure)
		})
	}

	/// The environment of a closure: null without captures, pointers to the
	/// captured variables in the frame when it doesn't escape, copies of
	/// them in a heap block otherwise.
	pub(crate) fn build_environment(
		&mut self,
		captures: &[SymbolId],
		by_reference: bool,
		node: NodeId,
	) -> Result<PointerValue<'ctx>, Error> {
		Ok(if captures.is_empty() {
			self.pointer_type().const_null()
		} else if by_reference {
			let structure = self.environment_type(captures, true)?;
			let pointer = self.alloca_type(structure.into(), "environment")?;
			self.keep_in_frame(pointer);
			let (drop, copy) = self.shared_environment_functions();
			for (index, function) in [drop, copy].into_iter().enumerate() {
				let field = self
					.builder
					.build_struct_gep(structure, pointer, index as u32, "")?;
				self.builder
					.build_store(field, function.as_global_value().as_pointer_value())?;
			}
			for (index, &symbol) in captures.iter().enumerate() {
				// a closure copies it: the function binds the copy's layout,
				// and a frame holding the place lends it a copy (a derived
				// value's observer slot otherwise, reactivity.rs)
				let variable = match self.copied_repr(symbol)? {
					Some(copy) if !self.is_derived(symbol) => {
						let slot = self.slot_of(symbol, node)?;
						if copy == slot.repr {
							slot.pointer
						} else {
							let value = self.captured_value(symbol, slot, node)?;
							let lent = self.alloca(copy, "lent")?;
							self.builder
								.build_store(lent.pointer, value.value.expect("a value"))?;
							lent.pointer
						}
					}
					_ => self.captured_address(symbol, node)?,
				};
				let field =
					self.builder
						.build_struct_gep(structure, pointer, index as u32 + 2, "")?;
				self.builder.build_store(field, variable)?;
			}
			let first = captures.len() as u32 + 2;
			for (index, symbol) in self.captured_sources(captures).into_iter().enumerate() {
				let source = match self.held_source_slot(symbol)? {
					Some(slot) => slot,
					None => self.null_source_slot()?,
				};
				let field =
					self.builder
						.build_struct_gep(structure, pointer, first + index as u32, "")?;
				self.builder.build_store(field, source)?;
			}
			pointer
		} else if captures.iter().any(|&symbol| self.is_derived(symbol)) {
			// its observer computes from the locals of a function that may
			// have returned when the function value runs
			return Err(self.unsupported(
				node.index(),
				"a function value that keeps a `derived` value of a function",
			));
		} else {
			let structure = self.environment_type(captures, false)?;
			let pointer = self.allocate(structure.size_of().expect("a sized environment"))?;
			let (drop, copy) = self.environment_functions(structure, captures)?;
			for (index, function) in [drop, copy].into_iter().enumerate() {
				let field = self
					.builder
					.build_struct_gep(structure, pointer, index as u32, "")?;
				self.builder
					.build_store(field, function.as_global_value().as_pointer_value())?;
			}
			for (index, &symbol) in captures.iter().enumerate() {
				let slot = self.slot_of(symbol, node)?;
				let field =
					self.builder
						.build_struct_gep(structure, pointer, index as u32 + 2, "")?;
				// the environment holds copies, a reference's of the value it
				// designates (an escaping closure holds no reference)
				let loaded = self.captured_value(symbol, slot, node)?;
				let loaded = self.emit_copy(loaded)?;
				self.builder
					.build_store(field, loaded.value.expect("a value"))?;
			}
			pointer
		})
	}

	/// Whether the local function declared by `declaration` copies what it
	/// captures (it escapes): it then takes its copies where it is declared
	/// (defining-functions.md, "Closures"), a closure in the slot of its
	/// name, which its direct calls lend and its values copy, and which the
	/// functions inside its scope capture like a local.
	fn copies_at_declaration(&mut self, declaration: NodeId) -> bool {
		self.analysis
			.functions
			.get(&declaration)
			.is_some_and(|info| self.analysis.escapes.contains(&info.lambda))
			&& self
				.analysis
				.symbols
				.symbol_of_decl(declaration)
				.is_some_and(|symbol| self.is_block_local(symbol))
			&& self.analysis.functions[&declaration]
				.captures
				.clone()
				.into_iter()
				.any(|symbol| self.is_block_local(symbol))
	}

	/// A local function declared ([`Self::copies_at_declaration`]).
	pub(crate) fn copy_local_function(&mut self, declaration: NodeId) -> Result<Val<'ctx>, Error> {
		let Some(symbol) = self.analysis.symbols.symbol_of_decl(declaration) else {
			return Ok(Val::void());
		};
		if self.frame.is_none() || !self.copies_at_declaration(declaration) {
			return Ok(Val::void());
		}
		// a generic one: only its environment is read (its values and
		// calls take their own table or instance), so no table
		let closure = match self.generic_functions.get(&declaration) {
			Some(info) if !info.generics.is_empty() => {
				let lambda = info.lambda;
				let captures = self.find_captures(lambda);
				let environment = self.build_environment(&captures, false, declaration)?;
				let closure = self.make_closure_of(
					self.pointer_type().const_null(),
					environment,
					self.type_of(lambda),
				)?;
				self.fresh(closure)
			}
			_ => self.function_value(declaration, declaration)?,
		};
		let closure = self.take(closure, None)?;
		// dropped at the end of its scope (each turn of a loop)
		let slot = self.alloca(closure.repr, "copied_function")?;
		self.builder
			.build_store(slot.pointer, closure.value.expect("a closure"))?;
		self.cleanups
			.borrow_mut()
			.push(super::ownership::Cleanup::Local(slot));
		self.slots.insert(symbol, slot);
		Ok(Val::void())
	}

	/// The environment a copying local function took where it is declared,
	/// when its closure is in reach: lent, or a copy (`copy`).
	pub(crate) fn copied_environment(
		&mut self,
		declaration: NodeId,
		copy: bool,
	) -> Result<Option<PointerValue<'ctx>>, Error> {
		let Some(&slot) = self
			.analysis
			.symbols
			.symbol_of_decl(declaration)
			.and_then(|symbol| self.slots.get(&symbol))
		else {
			return Ok(None);
		};
		let mut closure = self.load(slot)?;
		if copy {
			closure = self.emit_copy(closure)?;
		}
		let pair = closure.value.expect("a closure").into_struct_value();
		Ok(Some(
			self.builder
				.build_extract_value(pair, 1, "")?
				.into_pointer_value(),
		))
	}

	/// Drops an environment of copies: its drop function comes first.
	pub(crate) fn drop_environment(
		&mut self,
		environment: PointerValue<'ctx>,
	) -> Result<(), Error> {
		let drop = self
			.builder
			.build_load(self.pointer_type(), environment, "")?
			.into_pointer_value();
		let r#type = self
			.context
			.void_type()
			.fn_type(&[self.pointer_type().into()], false);
		self.builder
			.build_indirect_call(r#type, drop, &[environment.into()], "")?;
		Ok(())
	}

	/// The layout in which a function binds its capture of `symbol` by
	/// reference: the place the name designates, or its copy.
	fn captured_repr(&mut self, symbol: SymbolId) -> Result<Repr, Error> {
		match self.copied_repr(symbol)? {
			Some(copy) => Ok(copy),
			None => {
				self.shared_reference_repr(symbol, self.analysis.symbols.symbol(symbol).decl_node)
			}
		}
	}

	/// The layout of the copy of `symbol` when an escaping closure captures
	/// it and the copy's layout isn't the place's (an object and its row):
	/// then every function binds the copy. Such a place is read only: an
	/// element of a module-level `let` or `static` (`MEM004` for any other
	/// owner) or of a temporary collection (`REF014`), so a lent copy loses
	/// no write. (A closure that copies without escaping, not given to a
	/// call, gives no such guarantee.)
	fn copied_repr(&mut self, symbol: SymbolId) -> Result<Option<Repr>, Error> {
		if !self.copied_captures.contains_key(&self.file) {
			let copied = self
				.analysis
				.functions
				.values()
				.filter(|info| self.analysis.escapes.contains(&info.lambda))
				.flat_map(|info| info.captures.iter().copied())
				.collect();
			self.copied_captures.insert(self.file, copied);
		}
		if !self.copied_captures[&self.file].contains(&symbol) {
			return Ok(None);
		}
		let data = self.analysis.symbols.symbol(symbol);
		let place = self.shared_reference_repr(symbol, data.decl_node)?;
		let copy = self.repr_of(data.ty, data.decl_node.index())?;
		Ok((place != copy).then_some(copy))
	}

	/// Whether a function sees the variables it captures themselves: it
	/// doesn't escape (the analyzer's fact: not stored, returned or kept by
	/// a callee), so it runs while they live; else it copies them.
	pub(crate) fn captures_by_reference(&self, lambda: NodeId) -> bool {
		!self.analysis.escapes.contains(&lambda)
	}

	/// The value of a captured local in the layout of its type: a reference
	/// reads the place it designates (an entry, a row, a nullable address).
	fn captured_value(
		&mut self,
		symbol: SymbolId,
		slot: Slot<'ctx>,
		node: NodeId,
	) -> Result<Val<'ctx>, Error> {
		let data = self.analysis.symbols.symbol(symbol);
		let repr = self.repr_of(data.ty, data.decl_node.index())?;
		let value = if self.nullable_references.contains_key(&symbol) {
			self.optional_element(slot.pointer, slot.repr, node)?
		} else {
			self.load(slot)?
		};
		self.convert(value, repr, node.index())
	}

	/// The drop and the copy of an environment in a frame: nothing to free,
	/// and a copy shares it (the closure doesn't outlive the frame).
	fn shared_environment_functions(&self) -> (FunctionValue<'ctx>, FunctionValue<'ctx>) {
		let pointer = self.pointer_type();
		let drop = self
			.module
			.get_function("fa.keep_environment")
			.unwrap_or_else(|| {
				let function = self.module.add_function(
					"fa.keep_environment",
					self.context.void_type().fn_type(&[pointer.into()], false),
					Some(Linkage::Internal),
				);
				let builder = self.context.create_builder();
				builder.position_at_end(self.context.append_basic_block(function, "entry"));
				let _ = builder.build_return(None);
				function
			});
		let copy = self
			.module
			.get_function("fa.share_environment")
			.unwrap_or_else(|| {
				let function = self.module.add_function(
					"fa.share_environment",
					pointer.fn_type(&[pointer.into()], false),
					Some(Linkage::Internal),
				);
				let builder = self.context.create_builder();
				builder.position_at_end(self.context.append_basic_block(function, "entry"));
				let environment = function.get_nth_param(0).expect("an environment");
				let _ = builder.build_return(Some(&environment));
				function
			});
		(drop, copy)
	}

	/// The drop and the copy of an environment of this layout.
	fn environment_functions(
		&self,
		structure: StructType<'ctx>,
		captures: &[SymbolId],
	) -> Result<(FunctionValue<'ctx>, FunctionValue<'ctx>), Error> {
		let mut reprs = Vec::new();
		for &symbol in captures {
			let data = self.analysis.symbols.symbol(symbol);
			reprs.push(self.repr_of(data.ty, data.decl_node.index())?);
		}
		let pointer = self.pointer_type();
		let size = structure.size_of().expect("a sized environment");
		let align = self.usize.const_int(16, false);

		let drop = self.module.add_function(
			"fa.drop_environment",
			self.context.void_type().fn_type(&[pointer.into()], false),
			Some(Linkage::Internal),
		);
		self.runtime.add_attributes(drop, &["nounwind"]);
		let builder = self.context.create_builder();
		builder.position_at_end(self.context.append_basic_block(drop, "entry"));
		let environment = drop
			.get_nth_param(0)
			.expect("an environment")
			.into_pointer_value();
		for (index, repr) in reprs.iter().enumerate().rev() {
			if self.needs_drop(*repr) {
				let field =
					builder.build_struct_gep(structure, environment, index as u32 + 2, "")?;
				let loaded = builder.build_load(self.llvm_type(*repr), field, "")?;
				self.call_drop(&builder, *repr, loaded)?;
			}
		}
		let size_value = builder.build_int_cast(size, self.usize, "")?;
		builder.build_call(
			self.runtime.free()?,
			&[environment.into(), size_value.into(), align.into()],
			"",
		)?;
		builder.build_return(None)?;

		let copy = self.module.add_function(
			"fa.copy_environment",
			pointer.fn_type(&[pointer.into()], false),
			Some(Linkage::Internal),
		);
		self.runtime.add_attributes(copy, &["nounwind"]);
		builder.position_at_end(self.context.append_basic_block(copy, "entry"));
		let environment = copy
			.get_nth_param(0)
			.expect("an environment")
			.into_pointer_value();
		let size_value = builder.build_int_cast(size, self.usize, "")?;
		let copied = builder
			.build_call(
				self.runtime.alloc()?,
				&[size_value.into(), align.into()],
				"",
			)?
			.try_as_basic_value()
			.basic()
			.expect("an environment")
			.into_pointer_value();
		for index in 0..2 {
			let from = builder.build_struct_gep(structure, environment, index, "")?;
			let to = builder.build_struct_gep(structure, copied, index, "")?;
			let loaded = builder.build_load(pointer, from, "")?;
			builder.build_store(to, loaded)?;
		}
		for (index, repr) in reprs.iter().enumerate() {
			let from = builder.build_struct_gep(structure, environment, index as u32 + 2, "")?;
			let to = builder.build_struct_gep(structure, copied, index as u32 + 2, "")?;
			let mut loaded = builder.build_load(self.llvm_type(*repr), from, "")?;
			if self.needs_drop(*repr) {
				loaded = self.call_copy(&builder, *repr, loaded)?;
			}
			builder.build_store(to, loaded)?;
		}
		builder.build_return(Some(&copied))?;
		Ok((drop, copy))
	}

	fn make_closure(
		&self,
		function: PointerValue<'ctx>,
		environment: PointerValue<'ctx>,
		node: NodeId,
	) -> Result<Val<'ctx>, Error> {
		self.make_closure_of(function, environment, self.type_of(node))
	}

	/// A closure of a function of type `ty`: the type its entry is called
	/// with (a value given where more errors are allowed is converted:
	/// `adapt_function_value`).
	pub(super) fn make_closure_of(
		&self,
		function: PointerValue<'ctx>,
		environment: PointerValue<'ctx>,
		ty: TypeId,
	) -> Result<Val<'ctx>, Error> {
		let closure = self.closure_type();
		let pair = self
			.builder
			.build_insert_value(closure.get_undef(), function, 0, "")?;
		let pair = self.builder.build_insert_value(pair, environment, 1, "")?;
		Ok(Val::new(Repr::Function(ty), pair.into_struct_value()))
	}

	/// The type of the entry of a function value: the function's own type
	/// (its errors, not those of the type it is given to).
	fn own_function_type(&self, function: &super::Function<'ctx>, node: NodeId) -> TypeId {
		let own = function.info.ty;
		if own.is_unset() || matches!(self.types().kind(own), TypeKind::Unknown) {
			self.type_of(node)
		} else {
			own
		}
	}

	/// A function declaration used as a value: a thunk with an environment.
	pub(crate) fn function_value(
		&mut self,
		declaration: NodeId,
		node: NodeId,
	) -> Result<Val<'ctx>, Error> {
		let node = self.function_value_site(node);
		// `function f = g then h` (compose.rs)
		if let fa_analyzer::syntax::View::Function { value, .. } = self.view(declaration)
			&& self.analysis.compositions.contains_key(&value)
		{
			return self.composition_value(value);
		}
		// the type of an instance given where one is expected (`names.map(identity)`)
		let mut instance_type = None;
		let key = if self
			.generic_functions
			.get(&declaration)
			.is_some_and(|info| info.generics.is_empty())
		{
			self.lambda_instance(declaration, &[])?
		} else if !self.functions.contains_key(&declaration)
			&& self.generic_functions.contains_key(&declaration)
		{
			if (self.analysis.instantiation(node).is_none()
				&& self.call_method_owner(node).is_none())
				|| self.is_generic_function_type(self.type_of(node))
			{
				// a generic function value (`generic_values.rs`)
				return self.generic_declaration_value(declaration, node);
			}
			let key = self.instance(declaration, node)?;
			let (params, arguments): (Vec<_>, Vec<_>) = self.functions[&key]
				.types
				.iter()
				.map(|(&param, &ty)| (param, ty))
				.unzip();
			instance_type = Some(self.substitute_params(self.type_of(node), &params, &arguments));
			key
		} else {
			declaration
		};
		let Some(function) = self.functions.get(&key).cloned() else {
			return Err(self.unsupported(node.index(), "this function value"));
		};
		let ty = instance_type.unwrap_or_else(|| self.own_function_type(&function, node));
		// given where more errors are allowed: adapted (`adapt_function_value`)
		let expected = Repr::Function(instance_type.unwrap_or_else(|| self.type_of(node)));
		if function.lambda {
			// a local function using locals around it: its own environment
			let (target, captures, by_reference) = (
				self.thunk_of(&function)?,
				function.captures.clone(),
				function.by_reference,
			);
			// looked up by the declaration: `key` may be a generic instance
			let environment = match self.copied_environment(declaration, true)? {
				Some(environment) => environment,
				None => self.build_environment(&captures, by_reference, node)?,
			};
			let entry = self.async_value_entry(
				&function,
				target.as_global_value().as_pointer_value(),
				true,
			)?;
			let closure = self.make_closure_of(entry, environment, ty)?;
			let closure = if by_reference {
				closure
			} else {
				self.fresh(closure)
			};
			return self.convert(closure, expected, node.index());
		}
		let thunk = self.thunk_of(&function)?;
		// an async function: its async instance too (tasks.rs)
		let entry =
			self.async_value_entry(&function, thunk.as_global_value().as_pointer_value(), true)?;
		let closure = self.make_closure_of(entry, self.pointer_type().const_null(), ty)?;
		self.convert(closure, expected, node.index())
	}

	/// An explicitly applied function from another unit, with a concrete
	/// function type at this node and no captured environment.
	pub(crate) fn applied_external_function_value(
		&mut self,
		function: &super::Function<'ctx>,
		node: NodeId,
	) -> Result<Val<'ctx>, Error> {
		let thunk = self.thunk_of(function)?;
		let entry =
			self.async_value_entry(function, thunk.as_global_value().as_pointer_value(), true)?;
		self.make_closure_of(entry, self.pointer_type().const_null(), self.type_of(node))
	}

	/// A parameter `function` changes that a function value gives by value
	/// (`indirect_type`): its thunks give it a slot of their own.
	pub(crate) fn thunk_slot(&self, function: &super::Function<'ctx>, at: usize) -> bool {
		function.by_pointer[at]
			&& !self.signature_borrows(function.info.ty, at, function.params[at].0)
	}

	/// What a thunk gives its target: a local function's environment, the
	/// result's storage, every argument (a value the target changes in a slot
	/// of its own, `thunk_slot`, which dies with the call) with its default's
	/// flag, then the other parameters.
	pub(crate) fn thunk_arguments(
		&self,
		builder: &inkwell::builder::Builder<'ctx>,
		function: &super::Function<'ctx>,
		thunk: FunctionValue<'ctx>,
	) -> Result<Vec<BasicMetadataValueEnum<'ctx>>, Error> {
		let returns =
			usize::from(function.return_slot) + 2 * usize::from(function.return_collection);
		let own = usize::from(function.lambda);
		let mut given = thunk.get_param_iter().skip(1 - own);
		let mut arguments: Vec<_> = given.by_ref().take(own + returns).map(Into::into).collect();
		for (index, (repr, has_default)) in function.params.iter().enumerate() {
			let argument = given.next().expect("an argument");
			if self.thunk_slot(function, index) {
				let slot = builder.build_alloca(self.llvm_type(*repr), "argument")?;
				builder.build_store(slot, argument)?;
				arguments.push(slot.into());
			} else {
				arguments.push(argument.into());
			}
			if *has_default {
				arguments.push(self.context.bool_type().const_int(1, false).into());
			}
		}
		arguments.extend(given.map(BasicMetadataValueEnum::from));
		Ok(arguments)
	}

	/// The thunk of a function declaration used as a value: the indirect
	/// call convention, whose environment only a local function reads.
	pub(crate) fn thunk_of(
		&mut self,
		function: &super::Function<'ctx>,
	) -> Result<FunctionValue<'ctx>, Error> {
		let target = function.value;
		let name = format!("{}.thunk", target.get_name().to_string_lossy());
		if let Some(thunk) = self.module.get_function(&name) {
			return Ok(thunk);
		}
		let target_type = target.get_type();
		let target_parameters = target_type.get_param_types();
		let params = function.params.clone();
		// the caller's storage for the result comes first, as in the target
		// (`return_destinations.rs`, `collection_storage.rs`)
		let return_parameters =
			usize::from(function.return_slot) + 2 * usize::from(function.return_collection);
		// the indirect ABI (`indirect_type`): the result's storage, every
		// argument, the aggregates borrowed (`borrows_parameter`), no default
		// flags; then the target's other parameters (requirements)
		let own = usize::from(function.lambda);
		let mut parameters: Vec<BasicMetadataTypeEnum<'ctx>> = vec![self.pointer_type().into()];
		let mut at = own + return_parameters;
		parameters.extend_from_slice(&target_parameters[own..at]);
		for (index, (repr, has_default)) in params.iter().enumerate() {
			parameters.push(if self.signature_borrows(function.info.ty, index, *repr) {
				self.pointer_type().into()
			} else {
				self.llvm_type(*repr).into()
			});
			at += 1 + usize::from(*has_default);
		}
		parameters.extend(target_parameters.iter().skip(at).copied());
		let thunk_type = match target_type.get_return_type() {
			Some(ret) => ret.fn_type(&parameters, false),
			None => self.context.void_type().fn_type(&parameters, false),
		};
		let thunk = self
			.module
			.add_function(&name, thunk_type, Some(Linkage::Internal));
		thunk.set_call_conventions(FAST_CALLING_CONVENTION);
		self.runtime.add_attributes(thunk, &["nounwind"]);
		if function.return_slot {
			self.add_return_slot_attribute(thunk, function.ret, function.throws, 1);
		}
		let builder = self.context.create_builder();
		builder.position_at_end(self.context.append_basic_block(thunk, "entry"));
		let arguments = self.thunk_arguments(&builder, function, thunk)?;
		let call = builder.build_call(target, &arguments, "")?;
		call.set_call_convention(FAST_CALLING_CONVENTION);
		match call.try_as_basic_value().basic() {
			Some(result) => builder.build_return(Some(&result))?,
			None => builder.build_return(None)?,
		};
		Ok(thunk)
	}

	/// A function value given as a function type of another convention: the
	/// errors (`(x) => T` stored as a `(x) => T throws E`), the
	/// representation of a parameter or of the result (`(x: Integer) =>
	/// String` given as `(x: Integer) => String?`). The value becomes a
	/// closure of an adapter (`function_adapter`), whose environment holds a
	/// copy of it. A generic function value given as a type of another class
	/// gets a table of adapters of its entries (`class_adapter_table`).
	pub(crate) fn adapt_function_value(
		&self,
		value: Val<'ctx>,
		from: TypeId,
		to: TypeId,
		node: usize,
	) -> Result<Val<'ctx>, Error> {
		let at = NodeId::new(node);
		let retagged = Val {
			destination: None,
			repr: Repr::Function(to),
			value: value.value,
		};
		let generic = self.is_generic_function_type(from) && self.is_generic_function_type(to);
		if generic && self.same_generic_class(from, to) {
			return Ok(retagged);
		}
		if !generic {
			let (Ok((from_params, from_ret, from_throws)), Ok((to_params, to_ret, to_throws))) =
				(self.value_signature(from, at), self.value_signature(to, at))
			else {
				return Ok(retagged);
			};
			let [source, target] =
				[from, to].map(|ty| self.signature(ty).expect("a function type"));
			let same = |from, to| self.union_projections(from, to).is_empty();
			let [wider, given] = [source, target].map(|sig| self.types().params(sig.params));
			let same_params = from_params.iter().zip(&to_params).all(|(a, b)| a == b)
				&& given.iter().zip(wider).all(|(a, b)| same(a.ty, b.ty));
			if (!self.tasks.asynchronous || source.is_async || !target.is_async)
				&& from_throws == to_throws
				&& same_params
				&& (from_ret == to_ret || !to_ret.has_value())
				&& (!to_ret.boxed_union() || same(source.ret, target.ret))
			{
				return Ok(retagged);
			}
		}
		let Some(raw) = value.value else {
			return Ok(retagged);
		};
		let closure_type = self.closure_type();
		let environment_type = self.adapter_environment_type();
		let size = environment_type.size_of().expect("a sized environment");
		let (from, to) = (self.concrete_type(from), self.concrete_type(to));
		let key = format!("{from:?}.{to:?}");
		let entry = if generic {
			self.class_adapter_table(from, to, at)?
		} else {
			self.function_adapter(&key, from, to, None, at)?
		};
		let (drop, copy) = self.adapter_environment_functions(&key, from, environment_type)?;
		// the environment: its drop, its copy, a copy of the value
		let environment = self.allocate(size)?;
		for (index, function) in [drop, copy].into_iter().enumerate() {
			let field =
				self.builder
					.build_struct_gep(environment_type, environment, index as u32, "")?;
			self.builder
				.build_store(field, function.as_global_value().as_pointer_value())?;
		}
		let copied = self.emit_copy(Val::new(Repr::Function(from), raw))?;
		let field = self
			.builder
			.build_struct_gep(environment_type, environment, 2, "")?;
		self.builder
			.build_store(field, copied.value.expect("a closure"))?;
		let pair = self
			.builder
			.build_insert_value(closure_type.get_undef(), entry, 0, "")?;
		let pair = self.builder.build_insert_value(pair, environment, 1, "")?;
		Ok(self.fresh(Val::new(Repr::Function(to), pair.into_struct_value())))
	}

	/// The adapter of [`Lowering::adapt_function_value`], declared now and
	/// lowered later (`lower_next_adapter`): called as a value of type `to`,
	/// it calls the closure its environment holds (its table's entry at
	/// `index` for a generic one), of type `from`. Its entries: the adapter,
	/// and for an `async` type in an asynchronous program, its async entry,
	/// which awaits the call.
	pub(crate) fn function_adapter(
		&self,
		key: &str,
		from: TypeId,
		to: TypeId,
		index: Option<usize>,
		node: NodeId,
	) -> Result<PointerValue<'ctx>, Error> {
		// a lambda declaring fewer parameters is called with fewer arguments
		let name = format!("fa.adapt.{key}.{:?}", self.declared_arity(node));
		let (params, ret, throws) = self.value_signature(to, node)?;
		let declare = |name: String, ty: FunctionType<'ctx>, asynchronous: bool| {
			if let Some(function) = self.module.get_function(&name) {
				return function;
			}
			let function = self.module.add_function(&name, ty, Some(Linkage::Internal));
			function.set_call_conventions(FAST_CALLING_CONVENTION);
			self.runtime.add_attributes(function, &["nounwind"]);
			if self.uses_return_slot(ret) {
				self.add_return_slot_attribute(function, ret, throws, 1);
			}
			let body = (function, self.file, from, to, index, node, asynchronous);
			self.generic_values.adapter_bodies.borrow_mut().push(body);
			function
		};
		let sync_type = self.indirect_reference_type(to, &params, ret, throws);
		let sync = declare(name.clone(), sync_type, false);
		let asynchronous = if self.tasks.asynchronous && self.is_async_function_type(to) {
			let mut types = sync_type.get_param_types();
			types.push(self.context.i32_type().into());
			let ty = self.pointer_type().fn_type(&types, false);
			declare(format!("{name}.async"), ty, true)
				.as_global_value()
				.as_pointer_value()
		} else {
			self.pointer_type().const_null()
		};
		Ok(self.value_entries(sync.as_global_value().as_pointer_value(), asynchronous))
	}

	/// Lowers the body of an adapter of `function_adapter`, if one is left:
	/// a call of the closure with the adapter's arguments, converted as at
	/// any call, and a return of its result, converted as any result (in a
	/// coroutine that awaits the call, for an async entry).
	pub(crate) fn lower_next_adapter(&mut self) -> Result<bool, Error> {
		let Some((function, file, from, to, index, node, asynchronous)) =
			self.generic_values.adapter_bodies.borrow_mut().pop()
		else {
			return Ok(false);
		};
		self.switch_file(file);
		let (params, ret, throws) = self.value_signature(to, node)?;
		let from_params = self.value_signature(from, node)?.0;
		let [from_sig, to_sig] = [from, to].map(|ty| self.signature(ty).expect("a function type"));
		self.begin_function(function, ret, Some(node));
		self.frame_mut().throws = throws;
		// read before a started task's first turn: the environment is its
		// starter's temporary
		let environment = function.get_nth_param(0).expect("an environment");
		let field = self.builder.build_struct_gep(
			self.adapter_environment_type(),
			environment.into_pointer_value(),
			2,
			"",
		)?;
		let mut closure = self.builder.build_load(self.closure_type(), field, "")?;
		if let Some(index) = index {
			let pair = closure.into_struct_value();
			let table = self.builder.build_extract_value(pair, 0, "")?;
			let index = self.usize.const_int(index as u64, false);
			// SAFETY: the table has an entry for every instance of its class
			let slot = unsafe {
				self.builder.build_in_bounds_gep(
					self.pointer_type(),
					table.into_pointer_value(),
					&[index],
					"",
				)?
			};
			let entry = self.builder.build_load(self.pointer_type(), slot, "")?;
			closure = self
				.builder
				.build_insert_value(pair, entry, 0, "")?
				.into_struct_value()
				.into();
		}
		if asynchronous {
			closure = self.begin_adapter_task(closure, ret, throws, from, node)?;
		}
		if self.reference_buffer_repr(to).is_some() {
			let buffer = function.get_last_param().expect("reference result storage");
			self.frame_mut().reference_buffer = Some(buffer.into_pointer_value());
		}
		let mut given = function.get_param_iter().skip(1);
		if self.uses_return_slot(ret) {
			let pointer = given.next().expect("a return slot").into_pointer_value();
			self.frame_mut().return_slot = Some(Slot { pointer, repr: ret });
		}
		let given = given.skip(2 * usize::from(self.uses_collection_return(ret)));
		let mut arguments = Vec::new();
		let mut places = Vec::new();
		let mut write_backs = Vec::new();
		let changed = self.changed_parameters(to);
		for (position, (repr, raw)) in params.iter().zip(given).enumerate() {
			let member = self.types().params(to_sig.params)[position].ty;
			let wider = from_params.get(position).copied().unwrap_or(*repr);
			let changed_box = repr.boxed_union() && changed.contains(&position);
			if !changed_box && !self.signature_borrows(to, position, *repr) {
				let mut argument = Val::new(*repr, raw);
				if asynchronous && self.needs_drop(*repr) {
					// Before its first turn the adapter can be cancelled. It
					// owns a consumed argument until the inner call takes it.
					argument = if self.types().owns_parameter(to, position) {
						self.fresh(argument)
					} else {
						self.adapter_value(argument, !changed.contains(&position))?
					};
				}
				let lent = !self.types().owns_parameter(from, position);
				if let Some(param) = self.types().params(from_sig.params).get(position) {
					argument = self.project_union(argument, member, param.ty, lent, node)?;
				}
				arguments.push(self.box_widened(argument, wider, Some(member), lent, node)?);
				places.push(None);
				continue;
			}
			let mut slot = if changed_box {
				let slot = self.alloca(*repr, "union_argument")?;
				self.builder.build_store(slot.pointer, raw)?;
				slot
			} else {
				Slot {
					pointer: raw.into_pointer_value(),
					repr: *repr,
				}
			};
			let borrowed = !changed.contains(&position);
			if asynchronous && !self.explicit_reference_parameter(to, position) {
				slot = self.adapter_parameter(slot, borrowed)?;
			}
			let argument = self.load(slot)?;
			// read only, a wider union parameter is given a box lent for the call
			let lent = match borrowed {
				true => self.box_widened(argument, wider, Some(member), true, node)?,
				false => argument,
			};
			arguments.push(lent);
			if lent.repr != argument.repr {
				places.push(None);
				continue;
			}
			// the place, or a view of the type the function reads (written
			// back if it changes it), as at a call (`argument_place`)
			let adapter = Some((member, from_sig, position));
			let (pointer, write_back) =
				self.place_view(node, None, slot, wider, borrowed, adapter)?;
			if !borrowed && matches!(wider, Repr::Union | Repr::Optional(Scalar::Union)) {
				// The indirect ABI passes the box itself, not its slot.
				arguments[position] = self.load(Slot {
					pointer,
					repr: wider,
				})?;
			}
			places.push(Some(pointer));
			write_backs.extend(write_back);
		}
		if asynchronous {
			let mode = function.get_last_param().expect("a mode").into_int_value();
			self.lazy_suspend(mode, |_| Ok(()))?;
		}
		let closure = Val::new(Repr::Function(from), closure);
		let result =
			self.call_closure_lending(closure, from, &arguments, &places, &write_backs, &[], node)?;
		let result = self.project_union(result, from_sig.ret, to_sig.ret, false, node)?;
		let result = self.box_widened(result, ret, Some(from_sig.ret), false, node)?;
		self.build_return(result, node)?;
		self.cleanups.borrow_mut().clear();
		self.end_coroutine()?;
		self.end_function()?;
		Ok(true)
	}

	/// The environment of an adapter: its drop, its copy, the closure it calls.
	fn adapter_environment_type(&self) -> StructType<'ctx> {
		let pointer = self.pointer_type();
		self.context.struct_type(
			&[pointer.into(), pointer.into(), self.closure_type().into()],
			false,
		)
	}

	/// The drop and the copy of the environment of an adapter: the closure
	/// it holds, dropped or copied.
	fn adapter_environment_functions(
		&self,
		key: &str,
		from: TypeId,
		environment_type: StructType<'ctx>,
	) -> Result<(FunctionValue<'ctx>, FunctionValue<'ctx>), Error> {
		let drop_name = format!("fa.adapt.drop.{key}");
		let copy_name = format!("fa.adapt.copy.{key}");
		if let (Some(drop), Some(copy)) = (
			self.module.get_function(&drop_name),
			self.module.get_function(&copy_name),
		) {
			return Ok((drop, copy));
		}
		let pointer = self.pointer_type();
		let closure_repr = Repr::Function(from);
		let size = environment_type.size_of().expect("a sized environment");
		let align = self.usize.const_int(16, false);
		let drop = self.module.add_function(
			&drop_name,
			self.context.void_type().fn_type(&[pointer.into()], false),
			Some(Linkage::Internal),
		);
		self.runtime.add_attributes(drop, &["nounwind"]);
		let builder = self.context.create_builder();
		builder.position_at_end(self.context.append_basic_block(drop, "entry"));
		let environment = drop
			.get_nth_param(0)
			.expect("an environment")
			.into_pointer_value();
		let field = builder.build_struct_gep(environment_type, environment, 2, "")?;
		let closure = builder.build_load(self.closure_type(), field, "")?;
		self.call_drop(&builder, closure_repr, closure)?;
		let size_value = builder.build_int_cast(size, self.usize, "")?;
		builder.build_call(
			self.runtime.free()?,
			&[environment.into(), size_value.into(), align.into()],
			"",
		)?;
		builder.build_return(None)?;

		let copy = self.module.add_function(
			&copy_name,
			pointer.fn_type(&[pointer.into()], false),
			Some(Linkage::Internal),
		);
		self.runtime.add_attributes(copy, &["nounwind"]);
		builder.position_at_end(self.context.append_basic_block(copy, "entry"));
		let environment = copy
			.get_nth_param(0)
			.expect("an environment")
			.into_pointer_value();
		let size_value = builder.build_int_cast(size, self.usize, "")?;
		let copied = builder
			.build_call(
				self.runtime.alloc()?,
				&[size_value.into(), align.into()],
				"",
			)?
			.try_as_basic_value()
			.basic()
			.expect("an environment")
			.into_pointer_value();
		for index in 0..2 {
			let from_field = builder.build_struct_gep(environment_type, environment, index, "")?;
			let to_field = builder.build_struct_gep(environment_type, copied, index, "")?;
			let loaded = builder.build_load(pointer, from_field, "")?;
			builder.build_store(to_field, loaded)?;
		}
		let from_field = builder.build_struct_gep(environment_type, environment, 2, "")?;
		let to_field = builder.build_struct_gep(environment_type, copied, 2, "")?;
		let closure = builder.build_load(self.closure_type(), from_field, "")?;
		let closure = self.call_copy(&builder, closure_repr, closure)?;
		builder.build_store(to_field, closure)?;
		builder.build_return(Some(&copied))?;
		Ok((drop, copy))
	}

	/// The IR signature of a call through a function value of type `ty`
	/// (without the environment): the parameter and result representations.
	pub(crate) fn value_signature(
		&self,
		ty: TypeId,
		node: NodeId,
	) -> Result<(Vec<Repr>, Repr, bool), Error> {
		let TypeKind::Function(sig) = self.types().kind(ty) else {
			return Err(self.unsupported(node.index(), "calling this value"));
		};
		let sig = self.types().sig(sig);
		let mut params = Vec::new();
		for param in self.types().params(sig.params) {
			params.push(self.repr_of(param.ty, node.index())?);
		}
		let ret = if sig.reference.is_some() {
			Repr::Pointer
		} else {
			self.repr_of(sig.ret, node.index())?
		};
		Ok((params, ret, sig.throws != TypeId::NEVER))
	}

	pub(crate) fn signature_borrows(&self, ty: TypeId, position: usize, repr: Repr) -> bool {
		self.borrows_parameter(repr) || self.explicit_reference_parameter(ty, position)
	}

	pub(crate) fn explicit_reference_parameter(&self, ty: TypeId, position: usize) -> bool {
		matches!(self.types().kind(ty), TypeKind::Function(sig)
			if self.types().params(self.types().sig(sig).params).get(position).is_some_and(|param| param.reference.is_some()))
	}

	fn indirect_reference_type(
		&self,
		ty: TypeId,
		params: &[Repr],
		ret: Repr,
		throws: bool,
	) -> FunctionType<'ctx> {
		let mut types: Vec<BasicMetadataTypeEnum<'ctx>> = vec![self.pointer_type().into()];
		types.extend(params.iter().enumerate().map(
			|(index, repr)| -> BasicMetadataTypeEnum<'ctx> {
				if self.signature_borrows(ty, index, *repr) {
					self.pointer_type().into()
				} else {
					self.llvm_type(*repr).into()
				}
			},
		));
		if self.reference_buffer_repr(ty).is_some() {
			types.push(self.pointer_type().into());
		}
		self.function_type_of(types, true, ret, throws).0
	}

	pub(crate) fn indirect_type(
		&self,
		params: &[Repr],
		ret: Repr,
		throws: bool,
	) -> FunctionType<'ctx> {
		let mut types: Vec<BasicMetadataTypeEnum<'ctx>> = vec![self.pointer_type().into()];
		types.extend(params.iter().map(|repr| {
			if self.borrows_parameter(*repr) {
				self.pointer_type().into()
			} else {
				BasicMetadataTypeEnum::from(self.llvm_type(*repr))
			}
		}));
		self.function_type_of(types, true, ret, throws).0
	}

	/// Collection callbacks borrow their original element slots. A recursive
	/// parameter can use that address directly instead of allocating a copy.
	pub(super) fn call_collection_callback(
		&mut self,
		callback: Val<'ctx>,
		node: NodeId,
		before: &[Val<'ctx>],
		items: &[Slot<'ctx>],
		after: &[Val<'ctx>],
	) -> Result<Val<'ctx>, Error> {
		self.call_collection_callback_into(callback, node, before, items, after, None)
	}

	/// `call_collection_callback` whose result is built in `destination`
	/// when the callback returns it in a caller's slot.
	pub(super) fn call_collection_callback_into(
		&mut self,
		callback: Val<'ctx>,
		node: NodeId,
		before: &[Val<'ctx>],
		items: &[Slot<'ctx>],
		after: &[Val<'ctx>],
		destination: Option<Slot<'ctx>>,
	) -> Result<Val<'ctx>, Error> {
		// the type of the value given (an instance of a generic lambda, `generic_values.rs`)
		let ty = match callback.repr {
			Repr::Function(ty)
				if self.is_generic_function_type(self.type_of(node))
					|| self.value_signature(self.type_of(node), node).is_err() =>
			{
				ty
			}
			_ => self.type_of(node),
		};
		let (params, _, _) = self.value_signature(ty, node)?;
		let mark = self.mark();
		let mut arguments = before.to_vec();
		let mut places = vec![None; before.len()];
		for &slot in items {
			let expected = params.get(arguments.len()).copied().unwrap_or(slot.repr);
			// an item of the parameter's representation: lent in place
			places.push(
				(slot.repr == expected && self.borrows_parameter(expected)).then_some(slot.pointer),
			);
			// an item given to a union parameter: converted by the call, which lends it
			arguments.push(match expected {
				Repr::Union | Repr::Optional(Scalar::Union) => self.load(slot)?,
				_ => self.collection_item_view(slot, expected, node.index())?,
			});
		}
		arguments.extend_from_slice(after);
		let result = self.with_destination(node, destination, |this| {
			this.call_closure_lending(callback, ty, &arguments, &places, &[], &[], node)
		})?;
		self.end_scope(mark, Some(result))?;
		Ok(result)
	}

	/// Whether a callback given to a built-in may throw (its type's errors):
	/// the built-in then throws them (`design/decisions.md`).
	pub(crate) fn callback_may_throw(&self, node: NodeId) -> bool {
		self.value_signature(self.type_of(node), node)
			.is_ok_and(|(_, _, throws)| throws)
	}

	/// A callback call of a built-in's loop whose error must restore what
	/// the loop changed first (`fixup`: drops what was built, closes a gap),
	/// then leaves like any error (`raise`). Without errors, just `call`.
	pub(crate) fn callback_with_fixup(
		&mut self,
		callback_node: NodeId,
		call: impl FnOnce(&mut Self) -> Result<Val<'ctx>, Error>,
		fixup: impl FnOnce(&mut Self) -> Result<(), Error>,
	) -> Result<Val<'ctx>, Error> {
		if !self.callback_may_throw(callback_node) {
			return call(self);
		}
		let handler = self.append_block("callback_failed");
		let error_slot = self.alloca(Repr::Union, "callback_error")?;
		let mark = self.mark();
		self.frame_mut()
			.catches
			.push((handler, Some(error_slot.pointer), mark));
		let result = call(self);
		self.frame_mut().catches.pop();
		let result = result?;
		let resume = self.builder.get_insert_block();
		self.builder.position_at_end(handler);
		// what the call registered (its result) doesn't exist on this path
		let registered = self.cleanups.borrow_mut().split_off(mark);
		fixup(self)?;
		let error = self
			.builder
			.build_load(self.pointer_type(), error_slot.pointer, "")?
			.into_pointer_value();
		self.raise(error)?;
		self.cleanups.borrow_mut().extend(registered);
		if let Some(resume) = resume {
			self.builder.position_at_end(resume);
		}
		Ok(result)
	}

	/// Calls a function value of type `ty` with lowered arguments (as many as
	/// its type declares: extra ones, like the `index` of a callback, are left out).
	pub(crate) fn call_closure(
		&mut self,
		closure: Val<'ctx>,
		ty: TypeId,
		arguments: &[Val<'ctx>],
		node: NodeId,
	) -> Result<Val<'ctx>, Error> {
		self.call_closure_lending(closure, ty, arguments, &[], &[], &[], node)
	}

	/// One step of a collection's `reduce`: `call` calls the callback with
	/// the accumulator's value, and its result becomes the accumulator. A
	/// callback that owns its accumulator (a task) is given it; else it is
	/// lent, and dropped after the call or when the callback fails.
	pub(crate) fn reduce_step(
		&mut self,
		node: NodeId,
		callback: NodeId,
		accumulator: Slot<'ctx>,
		call: impl FnOnce(&mut Self, Val<'ctx>) -> Result<Val<'ctx>, Error>,
	) -> Result<(), Error> {
		let given = self.types().owns_parameter(self.type_of(callback), 0);
		let current = self.load(accumulator)?;
		let drop = |this: &mut Self| match given {
			true => Ok(()),
			false => this.emit_drop(current),
		};
		let next = self.callback_with_fixup(callback, |this| call(this, current), drop)?;
		// A callback may return a narrower type than its accumulator.
		let member = self
			.signature(self.type_of(callback))
			.map(|sig| self.concrete_type(sig.ret));
		let next = self.box_widened(next, accumulator.repr, member, false, callback)?;
		let next = self.owned_as(next, accumulator.repr, None)?;
		drop(self)?;
		self.store(accumulator, next, node)
	}

	/// A built-in supplies arguments with no expression of their own.
	/// Read their types from its callback signature, including the index
	/// and the accumulator of `reduce` (bound by the result of the call).
	fn callback_input_type(&self, node: NodeId, position: usize) -> Option<TypeId> {
		let parent = *self.parents().get(node.index())?;
		if parent == usize::MAX {
			return None;
		}
		let call = NodeId::new(parent);
		let View::Call { callee, .. } = self.view(call) else {
			return None;
		};
		let index = self.analysis.call(call)?.position(node)?;
		let signature = |ty| self.signature(self.without_none(self.concrete_type(ty)));
		let callee = signature(self.type_of(callee))?;
		let callback = signature(self.types().params(callee.params).get(index)?.ty)?;
		let input = self.types().params(callback.params).get(position)?.ty;
		Some(self.concrete_type(
			if input == callee.ret && matches!(self.types().kind(input), TypeKind::Param(_)) {
				self.type_of(call)
			} else {
				input
			},
		))
	}

	/// An argument of a call through a value of the function type `ty`,
	/// converted to its parameter's representation: lent to a union
	/// parameter that borrows it (`box_widened`), as a direct call does.
	/// `node` is the argument's node, where its union member is recorded.
	pub(crate) fn function_value_argument(
		&self,
		ty: TypeId,
		position: usize,
		argument: Val<'ctx>,
		repr: Repr,
		node: NodeId,
		detached: bool,
	) -> Result<Val<'ctx>, Error> {
		let owned = self.types().owns_parameter(ty, position);
		let lent = !owned && !detached;
		let argument = if repr.boxed_union() {
			let input = self.callback_input_type(node, position);
			let argument = if argument.repr.union_source()
				&& let Some(sig) = self.signature(ty)
			{
				let target = self.types().params(sig.params)[position].ty;
				let source = input.unwrap_or_else(|| self.type_of(node));
				self.project_union(argument, source, target, lent, node)?
			} else {
				argument
			};
			// A projected argument can still be an inline optional member.
			// Lend its payload just as for a direct call.
			self.box_widened(argument, repr, input, lent, node)?
		} else {
			argument
		};
		let converted = self.convert(argument, repr, node.index())?;
		// the callee owns the box made for the argument (`Task<T> | Integer`)
		if owned {
			self.unregister(converted);
		}
		Ok(converted)
	}

	/// `call_closure` where some arguments are places (`places`, by
	/// position) that a borrowed parameter may see directly, and views to
	/// write back; `nodes` are the arguments' nodes, if written (else `node`).
	#[allow(clippy::too_many_arguments)]
	pub(crate) fn call_closure_lending(
		&mut self,
		closure: Val<'ctx>,
		ty: TypeId,
		arguments: &[Val<'ctx>],
		places: &[Option<PointerValue<'ctx>>],
		write_backs: &[WriteBack<'ctx>],
		nodes: &[NodeId],
		node: NodeId,
	) -> Result<Val<'ctx>, Error> {
		// a value of a generic function type: its instance for the call (`generic_values.rs`)
		let (closure, ty) = if self.is_generic_function_type(ty) {
			let instance = self.generic_instance_value(closure, node)?;
			let Repr::Function(instance_type) = instance.repr else {
				return Err(self.unsupported(node.index(), "calling this generic function value"));
			};
			(instance, instance_type)
		} else {
			(closure, ty)
		};
		// a value of an `async` function type (tasks.rs)
		self.handoff_arguments(write_backs);
		if let Some(value) =
			self.async_value_call(closure, ty, arguments, places, write_backs, nodes, node)?
		{
			return Ok(value);
		}
		let (mut params, ret, throws) = self.value_signature(ty, node)?;
		// a named function may declare fewer parameters than its type
		// (the `index` of a callback): it gets the ones it declares
		if let Some(arity) = self.declared_arity(node) {
			params.truncate(arity);
		}
		let pair = closure.value.expect("a function value").into_struct_value();
		let function = self
			.builder
			.build_extract_value(pair, 0, "")?
			.into_pointer_value();
		let function = self.synchronous_entry(&self.builder, function)?;
		let environment = self.builder.build_extract_value(pair, 1, "")?;
		let mut lowered: Vec<BasicMetadataValueEnum<'ctx>> = vec![environment.into()];
		// Argument conversions can allocate (an inline collection item passed
		// as a recursive edge). Their temporaries belong to this call, which
		// may itself be inside a conditional callback branch.
		let mark = self.mark();
		for (position, (repr, argument)) in params.iter().zip(arguments).enumerate() {
			let at = nodes.get(position).copied().unwrap_or(node);
			if self.signature_borrows(ty, position, *repr) {
				// a borrowed parameter: the place itself, or the value in a
				// slot of the caller for the call
				let pointer = match places.get(position).copied().flatten() {
					Some(pointer) => pointer,
					None => {
						let argument = self.convert(*argument, *repr, at.index())?;
						let slot = self.alloca(*repr, "argument")?;
						self.builder
							.build_store(slot.pointer, argument.value.expect("an argument"))?;
						slot.pointer
					}
				};
				lowered.push(pointer.into());
				continue;
			}
			let argument =
				self.function_value_argument(ty, position, *argument, *repr, at, false)?;
			lowered.push(argument.value.expect("an argument").into());
		}
		let return_slot = if self.uses_return_slot(ret) {
			let slot = self.call_return_slot(node, ret)?;
			lowered.insert(1, slot.pointer.into());
			Some(slot)
		} else {
			None
		};
		if self.uses_collection_return(ret) {
			let offer = self.collection_call_buffer(node)?;
			let (pointer, bytes) = offer
				.map(|o| (o.pointer, o.bytes))
				.unwrap_or((self.pointer_type().const_null(), self.usize.const_zero()));
			lowered.insert(1, pointer.into());
			lowered.insert(2, bytes.into());
		}
		if let Some(repr) = self.reference_buffer_repr(ty) {
			// an adapter's call: its caller's storage (`lower_next_adapter`)
			let buffer = match self.frame().reference_buffer {
				Some(buffer) if self.frame().owner == Some(node) => buffer,
				_ => self.allocate_reference_buffer(repr)?,
			};
			lowered.push(buffer.into());
		}
		let fn_type = self.indirect_reference_type(ty, &params, ret, throws);
		let call = self
			.builder
			.build_indirect_call(fn_type, function, &lowered, "")?;
		call.set_call_convention(FAST_CALLING_CONVENTION);
		if return_slot.is_some() {
			self.add_return_slot_call_attribute(call, ret, throws, 1);
		}
		self.write_backs(write_backs, call.try_as_basic_value().basic(), throws)?;
		let result =
			self.slot_call_result(call.try_as_basic_value().basic(), ret, throws, return_slot)?;
		self.end_scope(mark, Some(result))?;
		Ok(result)
	}

	/// The value of a call: raises its error, if it throws.
	pub(crate) fn call_result(
		&mut self,
		result: Option<inkwell::values::BasicValueEnum<'ctx>>,
		ret: Repr,
		throws: bool,
	) -> Result<Val<'ctx>, Error> {
		if throws {
			let result = result.expect("a result");
			let (value, error) = if ret.has_value() {
				let pair = result.into_struct_value();
				(
					Some(self.builder.build_extract_value(pair, 0, "")?),
					self.builder
						.build_extract_value(pair, 1, "")?
						.into_pointer_value(),
				)
			} else {
				(None, result.into_pointer_value())
			};
			self.raise_if_error(error)?;
			return Ok(match value {
				Some(value) if ret != Repr::Never => self.fresh(Val::new(ret, value)),
				_ => Val::void(),
			});
		}
		if ret == Repr::Never {
			self.builder.build_unreachable()?;
			self.continue_unreachable();
			return Ok(Val::never());
		}
		Ok(match result {
			Some(result) => self.fresh(Val::new(ret, result)),
			None => Val::void(),
		})
	}

	/// The number of parameters a named function declares: the
	/// analysis's, which every instance of a generic function shares.
	pub(crate) fn declared_arity(&self, node: NodeId) -> Option<usize> {
		let mut node = node;
		while let fa_analyzer::syntax::View::Group(inner) = self.view(node) {
			node = inner;
		}
		if let Resolution::Local(symbol) = self.analysis.resolution(node) {
			node = self.analysis.symbols.symbol(symbol).decl_node;
		}
		self.analysis
			.function(node)
			.filter(|info| info.declaration.is_some())
			.map(|info| info.params.len())
	}

	/// Contextual specialization can belong to the parentheses around a name.
	fn function_value_site(&self, node: NodeId) -> NodeId {
		let mut current = node;
		loop {
			if self.analysis.instantiation(current).is_some() {
				return current;
			}
			let Some(&parent) = self.parents().get(current.index()) else {
				return node;
			};
			if parent == usize::MAX
				|| !matches!(
					self.view(NodeId::new(parent)),
					fa_analyzer::syntax::View::Group(_)
				) {
				return node;
			}
			current = NodeId::new(parent);
		}
	}

	/// The function value of a name: a lambda's, or a declaration's thunk.
	pub(crate) fn function_of_symbol(
		&mut self,
		symbol: SymbolId,
		node: NodeId,
	) -> Result<Val<'ctx>, Error> {
		let declaration = self.analysis.symbols.symbol(symbol).decl_node;
		self.function_value(declaration, node)
	}
}

/// The state of [`Lowering::reached_closures`]: the sets found, by file and
/// lambda; Tarjan's indices, the stack of the lambdas being visited and
/// their sets so far.
#[derive(Default)]
pub(crate) struct CaptureReach {
	reached: FxHashMap<(FileId, NodeId), Vec<SymbolId>>,
	index: FxHashMap<(FileId, NodeId), usize>,
	stack: Vec<NodeId>,
	partial: FxHashMap<NodeId, Vec<SymbolId>>,
}
