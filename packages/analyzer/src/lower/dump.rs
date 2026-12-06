//! The text dump of the forms (design/resolved-forms.md §5.2): one entry per
//! node that has a form, every field in declaration order. The patterns of
//! this file name every field, so that a field added to a form does not
//! compile until the dump prints it (`tests/forms.rs` checks it).
//!
//! ```text
//!   31 When
//!      subject 3 : Integer
//!      arm range start=open end=7 inclusive=no => 9
//!      arm range start=11 end=12 inclusive=yes as 14 => 15
//!      arm equals "y" | is Integer => 17
//!      arm else => 19
//!   40 Compare
//!      first 34
//!      then < 37
//!      then <= 39
//! ```

use std::fmt::Write;

use crate::ids::NodeId;
use crate::lower::compare::Compare;
use crate::lower::when::{Decision, DecisionList, Literal, Test};
use crate::types::TypeStore;

/// Writes the entry of the `when` node `node`: its subject, then each arm's
/// tests (alternatives joined by `|`), its binding and its value.
pub fn when(out: &mut String, types: &TypeStore, node: NodeId, list: &DecisionList) {
	let DecisionList {
		subject,
		subject_type,
		decisions,
	} = list;
	let subject_type = types.display(*subject_type);
	let _ = writeln!(out, "  {} When", node.index());
	let _ = writeln!(out, "     subject {} : {subject_type}", subject.index());
	for Decision {
		tests,
		binding,
		value,
	} in decisions
	{
		out.push_str("     arm");
		if tests.is_empty() {
			out.push_str(" else");
		}
		for (position, test) in tests.iter().enumerate() {
			out.push_str(if position == 0 { " " } else { " | " });
			write_test(out, types, test);
		}
		if let Some(binding) = binding {
			let _ = write!(out, " as {}", binding.index());
		}
		let _ = writeln!(out, " => {}", value.index());
	}
}

/// Writes one test of an arm.
fn write_test(out: &mut String, types: &TypeStore, test: &Test) {
	let bound =
		|bound: &Option<NodeId>| bound.map_or("open".to_string(), |node| node.index().to_string());
	let _ = match test {
		Test::Equals(Literal::Integer(value)) => write!(out, "equals {value}"),
		Test::Equals(Literal::Float(value)) => write!(out, "equals {value:?}"),
		Test::Equals(Literal::String(text)) => write!(out, "equals {text:?}"),
		Test::Equals(Literal::Boolean(value)) => write!(out, "equals {value}"),
		Test::Equals(Literal::None) => write!(out, "equals none"),
		Test::InRange {
			start,
			end,
			inclusive,
		} => write!(
			out,
			"range start={} end={} inclusive={}",
			bound(start),
			bound(end),
			if *inclusive { "yes" } else { "no" }
		),
		Test::IsType(ty) => write!(out, "is {}", types.display(*ty)),
	};
}

/// Writes the entry of the comparison chain `node`: its first operand, then
/// each operator with the operand after it, in evaluation order.
pub fn compare(out: &mut String, node: NodeId, form: &Compare) {
	let Compare { first, rest } = form;
	let _ = writeln!(out, "  {} Compare", node.index());
	let _ = writeln!(out, "     first {}", first.index());
	for (operator, operand) in rest {
		let _ = writeln!(out, "     then {} {}", operator.symbol(), operand.index());
	}
}
