use crate::check::Checker;
use crate::checked::Type;
use crate::codes;
use crate::syntax::{self, Parameter};

impl<'tree> Checker<'tree> {
	pub(super) fn check_variadic(&mut self, parameters: &[usize]) -> Option<bool> {
		for (position, &index) in parameters.iter().enumerate() {
			if syntax::variadic(self.tree, index) {
				if position + 1 != parameters.len()
					|| matches!(
						syntax::parameter(self.tree, index),
						Parameter::Typed {
							default: Some(_),
							..
						}
					) {
					self.error(
						codes::VARIADIC_POSITION,
						"A variadic parameter comes last and has no default",
						self.span(index),
					);
					return None;
				}
				return Some(true);
			}
		}
		Some(false)
	}

	pub(super) fn formal_type(&mut self, index: usize, ty: Type) -> Type {
		if syntax::variadic(self.tree, index) {
			self.types.array(ty)
		} else {
			ty
		}
	}

	pub(super) fn variadic_arguments<'a>(
		&mut self,
		arguments: &'a [usize],
		fixed: usize,
		variadic: &str,
	) -> Option<(&'a [usize], &'a [usize])> {
		let mut named = false;
		for (position, &index) in arguments.iter().enumerate() {
			if let Some((name, _)) = syntax::supplied_argument(self.tree, index) {
				if self.text(name) == variadic {
					self.error(
						codes::NAMED_VARIADIC,
						"Pass variadic arguments by position",
						name.span(),
					);
					return None;
				}
				named = true;
			} else if position < fixed && syntax::spread(self.tree, index).is_some() {
				self.error(
					codes::INVALID_SPREAD,
					"Spread a collection only after all fixed arguments",
					self.span(index),
				);
				return None;
			}
		}
		let count = if named {
			arguments.len()
		} else {
			arguments.len().min(fixed)
		};
		Some(arguments.split_at(count))
	}
}
