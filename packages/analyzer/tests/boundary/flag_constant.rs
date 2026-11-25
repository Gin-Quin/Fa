// A flag constant of `NodeFlags` (made by `bitflags!`) read in an unmarked function.
#![deny(deprecated, unfulfilled_lint_expectations)]

use fa_analyzer::analysis::{Analysis, NodeFlags};
use fa_analyzer::ids::NodeId;

fn moved(analysis: &Analysis, node: NodeId) -> bool {
	analysis.has_flags(node, NodeFlags::MOVE)
}

fn main() {
	let _ = moved;
}
