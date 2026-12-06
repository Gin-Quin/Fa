//! The form `Compare` of a comparison chain (design/resolved-forms.md §1.5).
//!
//! `first` is evaluated; then, for each pair in order, its operand is
//! evaluated **exactly once**, compared with the value before it, and the
//! chain stops at the first comparison that is false: `a < b() <= c` calls
//! `b` once, and its value is the right side of `a < b()` and the left side
//! of `b() <= c`.

use smallvec::SmallVec;

use fa_parser::TypedSyntaxTree;

use crate::ids::NodeId;
use crate::syntax::{self, CompareOp, CompareOps, NodeList, View};

/// A comparison chain `first op operand op operand…`.
#[derive(Clone, Debug, PartialEq)]
pub struct Compare {
	/// The first operand, evaluated first.
	pub first: NodeId,
	/// Each operator with the operand after it, in written order.
	pub rest: SmallVec<[(CompareOp, NodeId); 2]>,
}

impl Compare {
	/// The form of the operands and operators of a `View::Comparison`.
	pub fn new(operands: NodeList<'_>, operators: CompareOps<'_>) -> Self {
		let first = operands.first().expect("a comparison has an operand");
		let rest = operators.iter().zip(operands.skip(1).iter()).collect();
		Compare { first, rest }
	}

	/// Each comparison, in order: the operand before, the operator and the
	/// operand after (a middle operand is the after of one and the before of
	/// the next: one evaluation, two uses).
	pub fn pairs(&self) -> impl Iterator<Item = (NodeId, CompareOp, NodeId)> + '_ {
		let befores =
			std::iter::once(self.first).chain(self.rest.iter().map(|&(_, operand)| operand));
		befores
			.zip(&self.rest)
			.map(|(before, &(operator, after))| (before, operator, after))
	}
}

/// The form of node `n`, if it is a comparison chain.
pub fn form(tree: &TypedSyntaxTree, n: NodeId) -> Option<Compare> {
	match syntax::view(tree, n) {
		View::Comparison {
			operands,
			operators,
		} => Some(Compare::new(operands, operators)),
		_ => None,
	}
}
