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
//! A closure borrows only in a closed form (decided by Fable, 2026-12-02):
//! every use of it is direct ([`Walker::is_direct_use`]), the callee of a
//! call or an argument given to a parameter that is not *kept*. A lambda,
//! the name of a function or of a parameter anywhere else escapes, or keeps
//! the parameter ([`Walker::keep_named`]), at the end of the lambda's check
//! or where the name resolves: no flow of values is followed, and no type is
//! tested. A parameter used by an escaping closure is kept too, and the
//! provenance of values (`CallableOrigin::Parameter`, `provenance.rs`) still
//! keeps a parameter whose value reaches a place that outlives the call. The
//! fact belongs to the declaration, not to a function type: the set of kept
//! parameter symbols, published with the parameters in the file's interface
//! (`Parameter::kept`). At a call, the argument of a kept parameter escapes
//! by its kind ([`Walker::keep_direct`]), and so does every argument of a
//! function value, a union member or a conversion. A call of a function
//! whose kept parameters may still grow records its arguments: from "not
//! kept", the parameters of a cycle only grow until nothing changes.

use std::sync::Arc;

use fa_parser::TypedSyntaxTree;

use crate::analysis::Callee;
use crate::check::Walker;
use crate::flow::values::{CallableOrigin, ValueOrigins};
use crate::ids::{NodeId, PlaceId, Sym, SymbolId, TypeId};
use crate::symbols::{Resolution, SymbolKind};
use crate::syntax::{self, View};
use crate::types::TypeKind;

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

	/// Whether `n` (a lambda or a name) is in a direct position (decided by
	/// Fable, 2026-12-02): the callee or an argument of a call, through
	/// parentheses, `try`, a named argument and the value of a `do` block; or
	/// the lambda of a `function` declaration, which is not a use. A closure
	/// used anywhere else copies.
	pub(crate) fn is_direct_use(&self, n: NodeId) -> bool {
		let mut node = n;
		while let Some(parent) = self.parent(node) {
			match self.view(parent) {
				View::Group(_) | View::Try(_) | View::Do(_) => {}
				View::Block { statements }
					if statements.last() == Some(node)
						&& self
							.parent(parent)
							.is_some_and(|outer| matches!(self.view(outer), View::Do(_))) => {}
				View::Assignment {
					target,
					annotation: None,
					value: Some(value),
				} if value == node && matches!(self.view(target), View::Name(_)) => {
					return self
						.parent(parent)
						.is_some_and(|call| matches!(self.view(call), View::Call { .. }));
				}
				// `read<Integer>` is the function, not a call of it
				View::Call { .. } if self.is_generic_application(parent) => {}
				View::Call { .. } => return true,
				// the value of a `function` declaration is its own lambda; a
				// function it renames is used as a value (it copies)
				View::Function { .. } | View::ExportFunction { .. } => {
					return matches!(self.view(n), View::Lambda { .. });
				}
				_ => return false,
			}
			node = parent;
		}
		false
	}

	/// Whether the call `n` applies generic arguments (`read<Integer>`).
	fn is_generic_application(&self, n: NodeId) -> bool {
		syntax::is_angle_application(&self.tree, n)
			|| self
				.a
				.has_flags(n, crate::analysis::NodeFlags::GENERIC_APPLICATION)
	}

	/// The closure an argument designates, through the wrappers of a direct
	/// position ([`Self::is_direct_use`]).
	fn direct_operand(&self, mut n: NodeId) -> NodeId {
		loop {
			n = match self.view(n) {
				View::Group(inner) | View::Try(inner) => inner,
				View::Call { callee, .. } if self.is_generic_application(n) => callee,
				View::Assignment {
					value: Some(value), ..
				} => value,
				View::Do(body) => match self.view(body) {
					View::Block { statements } => match statements.last() {
						Some(last) => last,
						None => return n,
					},
					_ => return n,
				},
				_ => return n,
			};
		}
	}

	/// The argument `value` of a parameter that the callee keeps, or of a
	/// callee that may keep it: the closure it designates by its kind
	/// escapes (a lambda, a function), or the parameter it names is kept.
	pub(crate) fn keep_direct(&mut self, value: NodeId, at: NodeId) {
		let operand = self.direct_operand(value);
		match self.view(operand) {
			View::Lambda { .. } => self.escape_closure(operand, at),
			View::Name(_) => {
				if let Resolution::Local(symbol) = self.a.resolution(operand) {
					self.keep_named(symbol, at);
				}
			}
			_ => {}
		}
	}

	/// A started call (`start f(…)`): the parameters it calls or is given
	/// outlive the call; the task binds its other arguments to the frame
	/// (tasks.rs).
	pub(crate) fn keep_started_parameters(&mut self, call: NodeId) {
		let tree = Arc::clone(&self.tree);
		let View::Call { callee, arguments } = syntax::view(&tree, call) else {
			return;
		};
		for value in std::iter::once(callee).chain(arguments.iter()) {
			let operand = self.direct_operand(value);
			if let Resolution::Local(symbol) = self.a.resolution(operand)
				&& matches!(
					self.a.symbols.symbol(symbol).kind,
					SymbolKind::Parameter { .. }
				) {
				self.kept_parameters.insert(symbol);
			}
		}
	}

	/// A name used outside a direct position, or given to a parameter that
	/// is kept: the function it names escapes, the parameter it names is
	/// kept (no type test: only a closure can be bound to it directly).
	pub(crate) fn keep_named(&mut self, symbol: SymbolId, at: NodeId) {
		match self.a.symbols.symbol(symbol).kind {
			SymbolKind::Function => {
				if let Some(declaration) = self.direct_function(symbol)
					&& let Some(lambda) = self.a.functions.get(&declaration).map(|info| info.lambda)
				{
					self.escape_closure(lambda, at);
				}
			}
			SymbolKind::Parameter { .. } => {
				self.kept_parameters.insert(symbol);
			}
			_ => {}
		}
	}

	/// Whether a value of type `ty` may carry a closure
	/// (`TypeStore::may_carry_closure`), answered once per type for the check
	/// of the file.
	pub(crate) fn carries_closure(&mut self, ty: TypeId) -> bool {
		if let Some(&answer) = self.closure_types.get(&ty) {
			return answer;
		}
		let answer = self.s.types.may_carry_closure(ty);
		self.closure_types.insert(ty, answer);
		answer
	}

	/// Whether `symbol` is a parameter (or a method's `self`) that may carry
	/// a closure: the closures its value holds are the caller's.
	pub(crate) fn is_closure_parameter(&mut self, symbol: SymbolId) -> bool {
		let symbol = self.a.symbols.symbol(symbol);
		let (kind, ty) = (symbol.kind, symbol.ty);
		matches!(
			kind,
			SymbolKind::Parameter { .. } | SymbolKind::SelfParameter
		) && self.carries_closure(ty)
	}

	/// Whether the kept parameters of `declaration` may still grow: its walk
	/// isn't finished, or it finished inside one that isn't. Its calls record
	/// their arguments (`recursive_arguments`).
	pub(crate) fn kept_may_grow(&self, declaration: NodeId) -> bool {
		self.walking_functions.contains(&declaration)
			|| self.provisional_functions.contains(&declaration)
	}

	/// The values given for parameters reach a place that outlives the call:
	/// the function-typed parameters among their origins are kept.
	pub(crate) fn keep_parameters_of(
		kept: &mut rustc_hash::FxHashSet<SymbolId>,
		origins: &ValueOrigins,
	) {
		for closure in &origins.closures {
			if let CallableOrigin::Parameter(symbol) = closure.callable {
				kept.insert(symbol);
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
			self.escape_closures(self.evaluated_origin_id(value), at);
		} else {
			self.escape(value, at);
		}
	}

	/// Why an argument escapes: the callee keeps its parameter `name`, is a
	/// built-in keeping it, or is a function value (named by the diagnostics
	/// of escaping closures).
	pub(crate) fn kept_reason(&self, callee: NodeId, kind: Callee, name: Option<Sym>) -> String {
		let text = self.tree.text(callee.index());
		match (name, kind) {
			(Some(name), _) => format!(
				"`{text}` keeps its parameter `{}`",
				self.s.types.syms.resolve(name)
			),
			(None, Callee::Builtin(_)) => format!("`{text}` keeps its argument"),
			(None, _) => format!("`{text}` is a function value, which may keep its arguments"),
		}
	}

	/// The argument `value` of a parameter (`name`) that the callee keeps
	/// escapes; its diagnostics name the callee and the parameter.
	pub(crate) fn escape_kept_argument(
		&mut self,
		value: NodeId,
		call: NodeId,
		callee: NodeId,
		kind: Callee,
		name: Option<Sym>,
	) {
		let why = self.kept_reason(callee, kind, name);
		let saved = self.kept_by.replace(why);
		self.escape(value, call);
		self.keep_direct(value, call);
		self.kept_by = saved;
	}

	/// Once a declared function's body is walked: the arguments recorded at
	/// calls of functions whose kept parameters may still grow escape when
	/// their parameter is kept, which may keep more parameters, until nothing
	/// changes. The outermost walk ends the cycle.
	pub(crate) fn finish_kept_parameters(&mut self, declaration: Option<NodeId>) {
		let Some(declaration) = declaration else {
			return;
		};
		self.resolve_recursive_arguments();
		if self.walking_functions.len() > 1 {
			self.provisional_functions.insert(declaration);
		} else {
			self.provisional_functions.clear();
			self.recursive_arguments.clear();
		}
	}

	/// The recorded arguments whose parameter is kept escape, until none is.
	fn resolve_recursive_arguments(&mut self) {
		loop {
			let (ready, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.recursive_arguments)
				.into_iter()
				.partition(|argument| self.kept_parameters.contains(&argument.parameter));
			self.recursive_arguments = waiting;
			if ready.is_empty() {
				return;
			}
			for argument in ready {
				let name = self.a.symbols.symbol(argument.parameter).name;
				let callee = match self.view(argument.call) {
					View::Call { callee, .. } => callee,
					_ => argument.call,
				};
				let kind = self
					.a
					.calls
					.get(&argument.call)
					.map_or(Callee::Value, |info| info.callee);
				self.escape_kept_argument(argument.value, argument.call, callee, kind, Some(name));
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
