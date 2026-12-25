//! Only the end of a body tells all that the function changes, but a recursive call needs it
//! before. Rehearse the body until a pass finds no more than its recursive calls assumed.

use super::LocalFunction;
use crate::access::Write;
use crate::check::Checker;
use crate::checked::{FunctionType, Type};
use crate::scopes::{Body, Rehearsal};
use crate::syntax;

/// The passes that can each find longer paths, before one stands for the others.
pub(super) const EXACT_PASSES: usize = 3;

impl<'tree> Checker<'tree> {
	/// Leave in `declaration` what the calls of the function by its own name assume.
	pub(super) fn rehearse_local(
		&mut self,
		outer: &Body<'tree>,
		index: usize,
		expected: Option<&FunctionType>,
		declaration: &mut Option<LocalFunction>,
	) {
		let syntax::View::Function { name, .. } = syntax::view(self.tree, index) else {
			return;
		};
		if !self.mentions(index, self.text(name)) {
			return;
		}
		for pass in 0.. {
			let known = declaration.clone();
			self.rehearse(|checker| {
				checker.lambda_body(&mut outer.clone(), index, expected, false, declaration)
			});
			let Some(found) = declaration else {
				*declaration = known;
				return;
			};
			let Some(mut known) = known else {
				continue;
			};
			let writes = known.writes.len();
			Write::include_repeated(&mut known.writes, &found.writes);
			let (Type::Function(id), Type::Function(assumed)) = (found.public, known.public) else {
				return;
			};
			let mut signature = self.types.function(id).clone();
			let assumed = &self.types.function(assumed).contract.access;
			let access = signature
				.contract
				.access
				.repeated(assumed, pass < EXACT_PASSES);
			let stable = access == **assumed
				&& known.borrowed == found.borrowed
				&& known.writes.len() == writes;
			*signature.contract.access = access;
			found.public = self.types.function_type(signature);
			found.writes = known.writes;
			if stable {
				return;
			}
		}
	}

	/// Only what the pass returns or finds remains, as for a loop.
	pub(super) fn rehearse<T>(&mut self, pass: impl FnOnce(&mut Self) -> T) -> T {
		let rehearsing = self.loops.rehearsing.replace(Rehearsal::Loop);
		let result = pass(self);
		self.loops.rehearsing = rehearsing;
		result
	}

	/// Any use of the name can be a call, also as a member.
	pub(super) fn mentions(&self, index: usize, name: &str) -> bool {
		let mut pending = vec![index];
		while let Some(index) = pending.pop() {
			if syntax::identifier(self.tree, index).is_some_and(|found| self.text(found) == name) {
				return true;
			}
			pending.extend(syntax::node(self.tree, index).children());
		}
		false
	}
}
