//! The order of evaluation of the arguments of a call (values brief §4.2,
//! types brief §4.2.4): `Analysis::call` gives the arguments in parameter
//! order (named arguments moved to their parameter, defaults filled in),
//! but they are evaluated in the order they are written. A backend builds
//! the values in that order, then passes them in parameter order (with
//! temporaries when the two orders differ and a value has effects).

use fa_parser::TypedSyntaxTree;

use crate::analysis::{Analysis, Argument};
use crate::ids::NodeId;
use crate::syntax::{self, NodeList, View};
use crate::types::{FnSig, PathRoot, TypeKind, TypeStore};

/// The value nodes of a call's arguments (`Argument::Given`, and every
/// value of an `Argument::Variadic`), each with the index of its parameter,
/// in parameter order.
pub fn argument_values(arguments: &[Argument]) -> Vec<(usize, NodeId)> {
	let mut values = Vec::new();
	for (parameter, argument) in arguments.iter().enumerate() {
		match argument {
			Argument::Given(value) => values.push((parameter, *value)),
			Argument::Variadic(items) => values.extend(items.iter().map(|&item| (parameter, item))),
			Argument::Default | Argument::Missing | Argument::Receiver(_) => {}
		}
	}
	values
}

/// The position of each value node among the written arguments of the call
/// (`written`: the argument nodes as written, a named argument `name =
/// value` holding its value): the rank in the order of evaluation.
/// `usize::MAX` for a node that isn't written there.
pub fn written_positions(
	tree: &TypedSyntaxTree,
	written: NodeList<'_>,
	values: &[NodeId],
) -> Vec<usize> {
	let spans: Vec<(usize, usize)> = written
		.iter()
		.map(|argument| {
			let span = tree.spans[argument.index()];
			(span.start, span.end.max(span.start + 1))
		})
		.collect();
	values
		.iter()
		.map(|value| {
			let start = tree.spans[value.index()].start;
			spans
				.iter()
				.position(|&(from, to)| from <= start && start < to)
				.unwrap_or(usize::MAX)
		})
		.collect()
}

/// The parameter that owns the returned reference, including a receiver.
pub fn reference_owner_position(types: &TypeStore, signature: FnSig) -> Option<usize> {
	match types.path_data(signature.reference?).0.root {
		PathRoot::Param(index) => Some(index as usize),
		PathRoot::SelfParam => Some(0),
		_ => None,
	}
}

/// The argument that owns the reference returned by a call.
pub fn reference_owner_argument(
	tree: &TypedSyntaxTree,
	analysis: &Analysis,
	types: &TypeStore,
	call: NodeId,
) -> Option<NodeId> {
	let View::Call { callee, .. } = syntax::view(tree, call) else {
		return None;
	};
	let TypeKind::Function(sig) = types.kind(analysis.type_of(callee)) else {
		return None;
	};
	let index = reference_owner_position(types, types.sig(sig))?;
	match analysis.call(call)?.arguments.get(index)? {
		Argument::Given(value) => Some(*value),
		Argument::Receiver(access) => match syntax::view(tree, *access) {
			View::Access { target, .. } => Some(target),
			_ => None,
		},
		_ => None,
	}
}

/// A moved name or field that another parameter borrows from. Resolve
/// the dependent references before the move clears their owner's place.
/// Only a simple place can wait, never an expression with effects.
pub fn moves_reference_owner(
	tree: &TypedSyntaxTree,
	analysis: &Analysis,
	types: &TypeStore,
	call: NodeId,
	value: NodeId,
) -> bool {
	if analysis.moved_reads.is_empty() {
		return false;
	}
	let mut read = value;
	while let View::Group(inner) = syntax::view(tree, read) {
		read = inner;
	}
	if !analysis.moved_reads.contains(&read) {
		return false;
	}
	let (View::Call { callee, .. }, Some(info)) = (syntax::view(tree, call), analysis.call(call))
	else {
		return false;
	};
	let TypeKind::Function(sig) = types.kind(analysis.type_of(callee)) else {
		return false;
	};
	let params = types.params(types.sig(sig).params);
	let skip = info.arguments.len().saturating_sub(params.len());
	params
		.iter()
		.filter_map(|param| param.reference)
		.any(|path| {
			let PathRoot::Param(index) = types.path_data(path).0.root else {
				return false;
			};
			let position = skip + index as usize;
			info.owns(position)
				&& matches!(info.arguments.get(position), Some(Argument::Given(node)) if *node == value)
		})
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::analysis::Callee;

	#[test]
	fn named_arguments_are_evaluated_in_the_written_order() {
		let source =
			"function move = (x: Integer, y: Integer) => x - y\nconsole.log(move(y = 1, x = 2))\n";
		let (session, file) = crate::analyze_source(source);
		let tree = session.tree(file);
		let analysis = session.analysis(file);
		let (call, written) = (0..tree.nodes.len())
			.map(NodeId::new)
			.find_map(|n| match (syntax::view(tree, n), analysis.call(n)) {
				(View::Call { arguments, .. }, Some(info))
					if matches!(info.callee, Callee::Function(_)) =>
				{
					Some((info.clone(), arguments))
				}
				_ => None,
			})
			.expect("the call of `move`");
		let values = argument_values(&call.arguments);
		assert_eq!(values.iter().map(|&(p, _)| p).collect::<Vec<_>>(), [0, 1]);
		let nodes: Vec<NodeId> = values.iter().map(|&(_, node)| node).collect();
		// `x = 2` is written second, `y = 1` first
		assert_eq!(written_positions(tree, written, &nodes), [1, 0]);
	}
}
