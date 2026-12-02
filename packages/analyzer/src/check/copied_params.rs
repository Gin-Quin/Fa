//! Generic code and the types that can't be copied (`design/decisions.md`,
//! "Generic copies from the copy decisions", E3g). One body serves every
//! instantiation (JavaScript erases generics), so ownership isn't decided
//! per instantiation: a type parameter is copied by its body when one of
//! the copies the compiler decides there is of a value that owns a value
//! of the parameter (`TypeStore::owned_params`): a stored value that isn't
//! fresh or moved (`lower::copies::transfer`: a copy, or a share, a second
//! owner of a value that can't be copied), an explicit `copy`, a capture of
//! a closure that escapes. Binding a copied parameter to a type that can't
//! be copied (`TypeStore::is_unique`) is `MEM003`, naming the copy. The
//! parameters of a generic function type are copied: the body of the
//! function given is not known where the type's value is called. The fact is
//! published in the interface (`Interface::copied_params`).

use rustc_hash::FxHashMap;

use crate::check::Walker;
use crate::diagnostics::codes::advanced::MEM003;
use crate::diagnostics::codes::types::CL030;
use crate::ids::{NodeId, ParamId};
use crate::lower::copies::{Transfer, transfer};
use crate::types::{Bindings, TypeFlags, TypeId, TypeStore};

/// Notes at `line` each type parameter a value of type `ty` owns (the
/// earliest line kept); whether one is new.
pub(crate) fn note_owned_params(
	types: &TypeStore,
	facts: &mut FxHashMap<ParamId, u32>,
	ty: TypeId,
	line: u32,
) -> bool {
	if !types.flags(ty).contains(TypeFlags::HAS_PARAM) {
		return false;
	}
	let before = facts.len();
	for param in types.owned_params(ty) {
		let earliest = facts.entry(param).or_insert(line);
		*earliest = (*earliest).min(line);
	}
	facts.len() != before
}

impl Walker<'_> {
	/// A copy of a value of type `ty` at a node: each type parameter it
	/// owns is copied by its body (the earliest line kept).
	pub(crate) fn note_generic_copy(&mut self, n: NodeId, ty: TypeId) {
		let line = self.line_of(n) as u32;
		note_owned_params(&self.s.types, &mut self.copied_params, ty, line);
	}

	/// A copy of a value of type `ty` at a node: an explicit `copy`, a spread,
	/// a built-in that copies the items of its source, a binding of a
	/// pattern. Notes the type parameters it copies, and answers whether the
	/// value owns one that can't be copied (`MEM003`, reported by the caller
	/// with the way out of its form).
	pub(crate) fn copies_unique(&mut self, n: NodeId, ty: TypeId) -> bool {
		self.note_generic_copy(n, ty);
		self.s.types.owns_unique(ty)
	}

	/// The bindings of an instantiation, checked at the end of the file.
	pub(super) fn note_param_bindings(&mut self, n: NodeId, bindings: &Bindings) {
		for (&param, &ty) in bindings.params.iter().zip(&bindings.types) {
			if !ty.is_unset() {
				self.param_bindings.push((n, param, ty));
			}
		}
	}

	/// After the moves are known (`finish_moves`): the stored values that
	/// are copied or shared, then the copies propagated along the generic
	/// calls (`outer<Value>` binding the copied `Item` of `same` to `Value`
	/// copies `Value` at the call), the bindings refused, and the fact
	/// published.
	pub(super) fn finish_copied_params(&mut self) {
		let mut sites: Vec<NodeId> = self
			.copy_sites
			.iter()
			.copied()
			.filter(|&site| {
				let ty = self.a.type_of(site);
				self.s.types.flags(ty).contains(TypeFlags::HAS_PARAM)
			})
			.collect();
		sites.sort_unstable();
		for site in sites {
			if matches!(
				transfer(&self.tree, &self.a, site, false),
				Transfer::Copy | Transfer::Share
			) {
				self.note_generic_copy(site, self.a.type_of(site));
			}
		}
		let bindings = std::mem::take(&mut self.param_bindings);
		let mut copied = std::mem::take(&mut self.copied_params);
		self.spread_along_bindings(&mut copied, &bindings);
		self.copied_params = copied;
		let mut framed = std::mem::take(&mut self.framed_params);
		self.spread_along_bindings(&mut framed, &bindings);
		self.framed_params = framed;
		self.report_framed_bindings(&bindings);
		for (n, param, ty) in bindings {
			let Some(&line) = self.copied_params.get(&param) else {
				continue;
			};
			if !self.s.types.is_unique(ty) {
				continue;
			}
			let given = self.display(ty);
			let name = self.param_name(param);
			let place = self.copy_place(param, line);
			let message = match self.param_owner(param) {
				// the key of a generic function type's parameters (type_expr.rs)
				owner if owner == "this function type" => format!(
					"`{given}` can't be copied, but the function given for the generic function type of {place} may copy its `{name}`: give it a value that can be copied, or give the parameter a function type without generic parameters (`(value: {given}) => …`)"
				),
				owner => format!(
					"`{given}` can't be copied, but `{owner}` copies its `{name}` ({place}): give it a value that can be copied, or make `{owner}` borrow its `{name}` instead of storing or returning it"
				),
			};
			let diagnostic = self.diagnostic(&MEM003, n, message);
			self.report_once_on(n, diagnostic);
		}
		// what an earlier analysis of the file published is replaced
		let reachable = match self.copied_params.is_empty() && self.framed_params.is_empty() {
			true => Default::default(),
			false => self.published_params(),
		};
		let publish = |facts: &FxHashMap<ParamId, u32>| -> FxHashMap<ParamId, u32> {
			(facts.iter())
				.filter(|(param, _)| reachable.contains(param))
				.map(|(&param, &line)| (param, line))
				.collect()
		};
		let copied = publish(&self.copied_params);
		let framed = publish(&self.framed_params);
		let interface = &mut self.s.source_file_mut(self.file).interface;
		interface.copied_params = copied;
		interface.framed_params = framed;
	}

	/// A fact of type parameters (copied, or leaving the frame) along the
	/// generic calls: `outer<Value>` binding the copied `Item` of `same` to
	/// `Value` copies `Value` at the call.
	fn spread_along_bindings(
		&self,
		facts: &mut FxHashMap<ParamId, u32>,
		bindings: &[(NodeId, ParamId, TypeId)],
	) {
		let mut changed = true;
		while changed {
			changed = false;
			for &(n, param, ty) in bindings {
				if facts.contains_key(&param) {
					let line = self.line_of(n) as u32;
					changed |= note_owned_params(&self.s.types, facts, ty, line);
				}
			}
		}
	}

	/// `CL030`: a type parameter whose values leave the frame of its
	/// function (`framed_params`) bound to a type holding an iterator.
	fn report_framed_bindings(&mut self, bindings: &[(NodeId, ParamId, TypeId)]) {
		for &(n, param, ty) in bindings {
			let Some(&line) = self.framed_params.get(&param) else {
				continue;
			};
			if !self.s.types.contains_iterator(ty)
				|| self.s.types.flags(ty).contains(TypeFlags::HAS_UNKNOWN)
				|| !self.reported_once.insert((n, CL030.id))
			{
				continue;
			}
			let name = self.param_name(param);
			let message = format!(
				"an iterator reads its collection while it runs, but `{}` keeps its `{name}` outside the function ({}): consume the iterator before the call, ex: `.toArray()`",
				self.param_owner(param),
				self.copy_place(param, line)
			);
			let diagnostic = self.diagnostic(&CL030, n, message);
			self.report(diagnostic);
		}
	}

	/// The declaration of a type parameter.
	fn param_owner(&self, param: ParamId) -> String {
		// the key of a declaration's type parameters is `{name}#generics` (generics.rs)
		let key = self.s.types.decl_name(self.s.types.param(param).owner);
		key.split('#').next().unwrap_or(key).to_string()
	}

	/// Where a parameter is copied: its line, and its module when it is
	/// another one.
	fn copy_place(&self, param: ParamId, line: u32) -> String {
		let module = self
			.s
			.types
			.decl_key_data(self.s.types.param(param).owner)
			.module;
		let path = self.s.types.module_path(module);
		if path == self.s.module(self.file) {
			format!("line {line}")
		} else {
			format!("line {line} of `{path}`")
		}
	}
}
