//! Only the end of a body tells all that the function changes, but a recursive call needs it
//! before. Rehearse the body until a pass finds no more than its recursive calls assumed.

use fa_parser::Name;

use super::LocalDeclaration;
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
		declaration: &mut LocalDeclaration,
	) {
		for pass in 0.. {
			let known = declaration.function.clone();
			self.rehearse(|checker| {
				checker.lambda_body(&mut outer.clone(), index, expected, false, declaration)
			});
			let Some(found) = &mut declaration.function else {
				declaration.function = known;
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
		let mut names = self.names(index).into_iter();
		names.any(|found| self.text(found) == name)
	}

	/// The names that some code writes, whatever they designate.
	pub(crate) fn names(&self, index: usize) -> Vec<Name> {
		let mut names = Vec::new();
		let mut pending = vec![index];
		while let Some(index) = pending.pop() {
			names.extend(syntax::identifier(self.tree, index));
			pending.extend(syntax::node(self.tree, index).children());
		}
		names
	}
}
