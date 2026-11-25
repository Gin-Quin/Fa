//! Callbacks that throw, in user functions (decision "Callbacks that throw,
//! in user functions"; defining-functions.md, "Functions as parameters").
//!
//! A function-typed parameter that the function only calls (never stores,
//! returns, passes on, nor reads in a closure) accepts a callback that
//! throws, though its type doesn't: the call then throws the callback's
//! errors, like a built-in (`calls.rs`). Inside the function such a call
//! needs no `try`, and a `catch` around such calls only is `EF018`.
//!
//! "Only called" is read from the syntax, by name: every occurrence of the
//! parameter's name in the body and the default values is the callee of a
//! call (`action()`), outside of any nested function. A local of the same
//! name only makes the answer `false`, never wrongly `true`.
//!
//! A function-typed parameter is *kept* when its value reaches a place that
//! outlives the call (decision "Kept parameters"): the value of the
//! parameter is a closure origin of its own (`CallableOrigin::Parameter`,
//! `provenance.rs`), carried through locals, objects, collections and
//! captures like the closures, and [`Walker::escape`] keeps every
//! parameter among the origins of a value that escapes (returned, stored
//! outside the function's locals, captured by an escaping closure, given to
//! a parameter that is kept). The bits are published in the function's type
//! (`FnSig::stored`), so other files read them. At a call, the argument of a
//! kept parameter escapes, and so does every function given to a function
//! value, which may keep it. A call of the function being walked waits for
//! its bits: from "not kept", they only grow until nothing changes.

use std::sync::Arc;

use fa_parser::TypedSyntaxTree;

use crate::analysis::FnParam;
use crate::check::Walker;
use crate::flow::values::{CallableOrigin, ValueOrigins};
use crate::ids::{NodeId, Sym, SymbolId, TypeId};
use crate::symbols::{Resolution, SymbolKind};
use crate::syntax::{self, View};
use crate::types::{ParamSig, TypeKind};

/// A function given to a function-typed parameter of a call of the function
/// being walked: it escapes if that parameter turns out kept.
#[derive(Copy, Clone, Debug)]
pub(crate) struct RecursiveArgument {
	/// The function called (its declaration).
	pub callee: NodeId,
	/// The parameter.
	pub index: usize,
	/// The argument.
	pub value: NodeId,
	/// The call.
	pub call: NodeId,
}

impl Walker<'_> {
	/// Bit `i`: the function-typed parameter `i` of the function declared by
	/// `declaration` is only called by it (at most 32 parameters).
	pub(crate) fn only_called(&mut self, declaration: NodeId) -> u32 {
		if let Some(&bits) = self.only_called.get(&declaration) {
			return bits;
		}
		let Some(info) = self.a.functions.get(&declaration) else {
			return 0;
		};
		let mut bits = 0;
		for (index, param) in info.params.iter().enumerate().take(32) {
			let symbol = self.a.symbols.symbol(param.symbol);
			if param.variadic || !matches!(self.s.types.kind(symbol.ty), TypeKind::Function(_)) {
				continue;
			}
			let name = self.s.types.syms.resolve(symbol.name);
			let mut roots = std::iter::once(info.body)
				.chain(info.params.iter().filter_map(|param| param.default));
			if roots.all(|root| only_calls(&self.tree, root, name, false, false)) {
				bits |= 1 << index;
			}
		}
		self.only_called.insert(declaration, bits);
		bits
	}

	/// Whether `parameter` (a parameter symbol) is only called by its
	/// function (`declaration`).
	pub(crate) fn is_only_called(&mut self, declaration: NodeId, parameter: SymbolId) -> bool {
		let Some(index) = self.a.functions.get(&declaration).and_then(|info| {
			info.params
				.iter()
				.position(|param| param.symbol == parameter)
		}) else {
			return false;
		};
		index < 32 && self.only_called(declaration) & (1 << index) != 0
	}

	/// Whether a value of type `ty` may be a function: a function type, or a
	/// union with one (an optional function).
	fn may_be_function(&self, ty: TypeId) -> bool {
		match self.s.types.kind(ty) {
			TypeKind::Function(_) => true,
			TypeKind::Union(members) => self
				.s
				.types
				.list_items(members)
				.iter()
				.any(|&member| matches!(self.s.types.kind(member), TypeKind::Function(_))),
			_ => false,
		}
	}

	/// Whether `symbol` is a parameter that may hold a function: its value is
	/// the caller's function.
	pub(crate) fn is_function_parameter(&self, symbol: SymbolId) -> bool {
		let symbol = self.a.symbols.symbol(symbol);
		matches!(symbol.kind, SymbolKind::Parameter { .. }) && self.may_be_function(symbol.ty)
	}

	/// Bit `i`: the parameter `i` may hold a function. A variadic one, whose
	/// functions are collected in an array the analysis doesn't follow, is
	/// always kept.
	pub(crate) fn function_parameters(&self, params: &[ParamSig]) -> u32 {
		params
			.iter()
			.take(32)
			.enumerate()
			.filter(|(_, param)| self.passes_functions(param))
			.fold(0, |bits, (index, _)| bits | 1 << index)
	}

	/// Whether the arguments of a parameter may be functions: its type, or
	/// for a variadic parameter (`Array<T>`) its items.
	pub(crate) fn passes_functions(&self, param: &ParamSig) -> bool {
		match self.s.types.kind(param.ty) {
			TypeKind::Collection(_, item, _) if param.variadic => self.may_be_function(item),
			_ => !param.variadic && self.may_be_function(param.ty),
		}
	}

	/// Bit `i`: the variadic parameter `i` collects functions (kept).
	fn variadic_functions(&self, params: &[(FnParam, ParamSig)]) -> u32 {
		params
			.iter()
			.take(32)
			.enumerate()
			.filter(|(_, (_, sig))| sig.variadic && self.passes_functions(sig))
			.fold(0, |bits, (index, _)| bits | 1 << index)
	}

	/// The parameters a direct call of `declaration` keeps: `stored`, its
	/// published bits, unless its body is being walked. A call of the
	/// function being walked waits for its bits (`finish_kept_parameters`);
	/// one of a function whose walk waits for another (mutual recursion)
	/// keeps every callback: its bits are not known yet.
	pub(crate) fn kept_by_callee(
		&self,
		declaration: NodeId,
		stored: u32,
		params: &[ParamSig],
	) -> u32 {
		match self
			.walking_functions
			.iter()
			.rposition(|&node| node == declaration)
		{
			None => stored,
			// its variadic functions are kept
			Some(position) if position + 1 == self.walking_functions.len() => {
				let variadic: Vec<ParamSig> = params
					.iter()
					.map(|&param| ParamSig {
						ty: if param.variadic {
							param.ty
						} else {
							TypeId::VOID
						},
						..param
					})
					.collect();
				self.function_parameters(&variadic)
			}
			Some(_) => self.function_parameters(params),
		}
	}

	/// The values given for parameters reach a place that outlives the call:
	/// the function-typed parameters among their origins are kept.
	pub(crate) fn keep_parameters(&mut self, origins: &ValueOrigins) {
		for closure in &origins.closures {
			if let CallableOrigin::Parameter(symbol) = closure.callable {
				self.kept_parameters.insert(symbol);
			}
		}
	}

	/// The argument `value` of a parameter (`name`) that the callee keeps
	/// escapes; its diagnostics name the callee and the parameter.
	pub(crate) fn escape_kept_argument(
		&mut self,
		value: NodeId,
		call: NodeId,
		callee: NodeId,
		name: Option<Sym>,
	) {
		let text = self.tree.text(callee.index()).to_string();
		let why = match name {
			Some(name) => format!(
				"`{text}` keeps its parameter `{}`",
				self.s.types.syms.resolve(name)
			),
			None => format!("`{text}` is a function value, which may keep its arguments"),
		};
		let saved = self.kept_by.replace(why);
		self.escape(value, call);
		self.kept_by = saved;
	}

	/// The kept bits of a function's parameters, once its body is walked: the
	/// functions given to its own recursive calls for a kept parameter
	/// escape, which may keep more of its parameters, until nothing changes.
	pub(crate) fn finish_kept_parameters(
		&mut self,
		declaration: Option<NodeId>,
		params: &[(FnParam, ParamSig)],
	) -> u32 {
		let variadic = self.variadic_functions(params);
		let bits = |w: &Self| {
			variadic
				| params
					.iter()
					.take(32)
					.enumerate()
					.filter(|(_, (param, _))| w.kept_parameters.contains(&param.symbol))
					.fold(0u32, |bits, (index, _)| bits | 1 << index)
		};
		let Some(declaration) = declaration else {
			return bits(self);
		};
		loop {
			let kept = bits(self);
			let (ready, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.recursive_arguments)
				.into_iter()
				.partition(|argument| {
					argument.callee == declaration
						&& argument.index < 32
						&& kept & (1 << argument.index) != 0
				});
			self.recursive_arguments = waiting;
			if ready.is_empty() {
				self.recursive_arguments
					.retain(|argument| argument.callee != declaration);
				return kept;
			}
			for argument in ready {
				let name = params
					.get(argument.index)
					.map(|(param, _)| self.a.symbols.symbol(param.symbol).name);
				let callee = match self.view(argument.call) {
					View::Call { callee, .. } => callee,
					_ => argument.call,
				};
				self.escape_kept_argument(argument.value, argument.call, callee, name);
			}
		}
	}

	/// A call whose extra callback errors belong to the enclosing function's
	/// caller. An explicit `throws` keeps its existing handling convention.
	pub(crate) fn is_passed_callback(&mut self, callee: NodeId) -> bool {
		let callee = self.strip_groups(callee);
		if let View::Call { callee: inner, .. } = self.view(callee)
			&& self
				.a
				.has_flags(callee, crate::analysis::NodeFlags::GENERIC_APPLICATION)
		{
			return self.is_passed_callback(inner);
		}
		let Some(function) = self.body.functions.last().and_then(|cx| cx.symbol) else {
			return false;
		};
		let declaration = self.a.symbols.symbol(function).decl_node;
		let (View::Name(_), Resolution::Local(symbol)) =
			(self.view(callee), self.a.resolution(callee))
		else {
			return false;
		};
		let parameter = self.a.symbols.symbol(symbol);
		matches!(parameter.kind, SymbolKind::Parameter { .. })
			&& matches!(self.s.types.kind(parameter.ty), TypeKind::Function(sig)
				if self.s.types.sig(sig).throws == crate::ids::TypeId::NEVER)
			&& self.is_only_called(declaration, symbol)
	}

	/// Whether `n` holds a call of a parameter that the enclosing function
	/// only calls: its errors are the caller's (`EF018` when a `catch`
	/// covers only such calls).
	pub(crate) fn calls_passed_callback(&mut self, n: NodeId) -> bool {
		let mut found = false;
		let mut stack = vec![n];
		let tree = Arc::clone(&self.tree);
		while let Some(node) = stack.pop() {
			match syntax::view(&tree, node) {
				View::Lambda { .. } | View::Function { .. } => continue,
				View::Call { callee, .. } if self.is_passed_callback(callee) => {
					found = true;
					break;
				}
				_ => {}
			}
			stack.extend(syntax::children(&tree, node));
		}
		found
	}
}

/// Whether every occurrence of `name` below `n` is the callee of a call
/// (`callee`: `n` is the callee of a call; `nested`: inside a nested
/// function, where no occurrence is allowed).
fn only_calls(tree: &TypedSyntaxTree, n: NodeId, name: &str, callee: bool, nested: bool) -> bool {
	match syntax::view(tree, n) {
		View::Name(found) => tree.name(found) != name || (callee && !nested),
		View::Group(inner) => only_calls(tree, inner, name, callee, nested),
		View::Call { callee, arguments } => {
			only_calls(tree, callee, name, true, nested)
				&& arguments
					.iter()
					.all(|argument| only_calls(tree, argument, name, false, nested))
		}
		View::Lambda { .. } | View::Function { .. } | View::Start(_) => {
			syntax::children(tree, n).all(|child| only_calls(tree, child, name, false, true))
		}
		_ => syntax::children(tree, n).all(|child| only_calls(tree, child, name, false, nested)),
	}
}
