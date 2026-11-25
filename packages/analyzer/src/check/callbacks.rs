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
use crate::ids::{NodeId, PlaceId, Sym, SymbolId};
use crate::symbols::{Resolution, SymbolKind};
use crate::syntax::{self, View};
use crate::types::{ParamSig, TypeKind};

/// An argument given to a parameter that may carry a closure, at a call of a
/// function whose kept parameters may still grow (its walk isn't finished,
/// or it finished inside one that isn't): it escapes if that parameter turns
/// out kept.
#[derive(Copy, Clone, Debug)]
pub(crate) struct RecursiveArgument {
	/// The parameter.
	pub parameter: SymbolId,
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

	/// Whether `symbol` is a parameter that may carry a closure: the
	/// closures its value holds are the caller's.
	pub(crate) fn is_closure_parameter(&self, symbol: SymbolId) -> bool {
		let symbol = self.a.symbols.symbol(symbol);
		matches!(symbol.kind, SymbolKind::Parameter { .. })
			&& self.s.types.may_carry_closure(symbol.ty)
	}

	/// Bit `i`: the parameter `i` may carry a closure.
	pub(crate) fn closure_parameters(&self, params: &[ParamSig]) -> u32 {
		parameter_bits(params, |param| self.s.types.may_carry_closure(param.ty))
	}

	/// Whether the kept parameters of `declaration` may still grow: its walk
	/// isn't finished, or it finished inside one that isn't. Its calls record
	/// their arguments (`recursive_arguments`).
	pub(crate) fn kept_may_grow(&self, declaration: NodeId) -> bool {
		self.walking_functions.contains(&declaration)
			|| self.provisional_functions.contains(&declaration)
	}

	/// The parameters a direct call of `declaration` keeps: `stored`, its
	/// published bits, or none yet while its body is being walked (the bits
	/// of a cycle of functions start at "not kept" and only grow).
	pub(crate) fn kept_by_callee(&self, declaration: NodeId, stored: u32) -> u32 {
		if self.walking_functions.contains(&declaration) {
			0
		} else {
			stored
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

	/// `value` stored into `places`: it escapes, unless every place is a
	/// local of the function, where its closures escape but the parameters
	/// it carries stay with the function.
	pub(crate) fn escape_into(&mut self, value: NodeId, places: &[PlaceId], at: NodeId) {
		let local = !places.is_empty()
			&& places.iter().all(|&place| {
				self.place_symbol(place)
					.is_some_and(|symbol| self.is_function_local(symbol))
			});
		if local {
			self.escape_closures(self.evaluated_origins(value), at);
		} else {
			self.escape(value, at);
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

	/// The kept bits of a function's parameters, once its body is walked.
	/// For a declared function, the arguments recorded at calls of functions
	/// whose bits may still grow escape when their parameter is kept, which
	/// may keep more parameters, until nothing changes; the functions finished
	/// inside the outermost walk publish their bits again.
	pub(crate) fn finish_kept_parameters(
		&mut self,
		declaration: Option<NodeId>,
		params: &[(FnParam, ParamSig)],
	) -> u32 {
		if let Some(declaration) = declaration {
			// a finished function's parameters are only kept by these escapes
			if self.resolve_recursive_arguments() {
				let functions: Vec<NodeId> = self.provisional_functions.iter().copied().collect();
				for function in functions {
					self.publish_kept_parameters(function);
				}
			}
			if self.walking_functions.len() > 1 {
				self.provisional_functions.insert(declaration);
			} else {
				self.provisional_functions.clear();
				self.recursive_arguments.clear();
			}
		}
		parameter_bits(params, |(param, _)| {
			self.kept_parameters.contains(&param.symbol)
		})
	}

	/// The recorded arguments whose parameter is kept escape, until none is:
	/// whether one did.
	fn resolve_recursive_arguments(&mut self) -> bool {
		let mut escaped = false;
		loop {
			let (ready, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.recursive_arguments)
				.into_iter()
				.partition(|argument| self.kept_parameters.contains(&argument.parameter));
			self.recursive_arguments = waiting;
			if ready.is_empty() {
				return escaped;
			}
			escaped = true;
			for argument in ready {
				let name = self.a.symbols.symbol(argument.parameter).name;
				let callee = match self.view(argument.call) {
					View::Call { callee, .. } => callee,
					_ => argument.call,
				};
				self.escape_kept_argument(argument.value, argument.call, callee, Some(name));
			}
		}
	}

	/// Publishes the kept bits of a finished function again, when they grew.
	fn publish_kept_parameters(&mut self, declaration: NodeId) {
		let Some(info) = self.a.functions.get(&declaration).cloned() else {
			return;
		};
		let Some(sig) = info.sig else {
			return;
		};
		let mut sig = self.s.types.sig(sig);
		let stored = parameter_bits(&info.params, |param| {
			self.kept_parameters.contains(&param.symbol)
		});
		if sig.stored == stored {
			return;
		}
		sig.stored = stored;
		let ty = self.s.types.function(sig);
		let id = self.signature_id(ty);
		self.set_type(info.lambda, ty);
		for key in [info.lambda, declaration] {
			if let Some(info) = self.a.functions.get_mut(&key) {
				info.ty = ty;
				info.sig = id;
			}
		}
		if let Some(symbol) = info.symbol {
			self.a.symbols.symbol_mut(symbol).ty = ty;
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

/// Bit `i`: `keep` holds for the parameter `i` (at most 32 parameters).
pub(crate) fn parameter_bits<T>(params: &[T], keep: impl Fn(&T) -> bool) -> u32 {
	params
		.iter()
		.take(32)
		.enumerate()
		.filter(|(_, param)| keep(param))
		.fold(0, |bits, (index, _)| bits | 1 << index)
}
