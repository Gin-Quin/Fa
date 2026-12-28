//! What the derived values read, which the code that receives one does not see.

use std::collections::{BTreeMap, BTreeSet};

use fa_ir::{Callee, FunctionId, LocalId, ModuleId, Operand, Statement, Value};

use super::super::value;
use super::code::{Closure, Code, Root};

/// The function that computes each derived value of the modules.
pub(super) type Derivations = BTreeMap<ModuleId, usize>;

pub(super) fn derivations(codes: &[Code<'_>]) -> Derivations {
	let codes = codes.iter().filter(|code| code.exposes_modules());
	let derived = codes.flat_map(|code| {
		let derived = computations(code);
		derived.filter_map(|(value, (compute, _))| Some((code.module(value)?, compute.index())))
	});
	derived.collect()
}

/// Finds which other parameters of a function the derived value of a parameter reads. The code that
/// gives both knows it, so the pass starts from the callers.
pub(super) fn name_sources(codes: &mut [Code<'_>], order: &[usize]) {
	let mut is_settled = false;
	while !is_settled {
		is_settled = true;
		for &caller in order.iter().rev() {
			for (callee, value, source) in given(&codes[caller]) {
				let sources = codes[callee.index()].sources.entry(value).or_default();
				is_settled &= !sources.insert(source);
			}
		}
	}
}

/// The derived values that the function declares, with the code that computes each one.
fn computations<'a, 'ir>(code: &'a Code<'ir>) -> impl Iterator<Item = (Root, Closure<'ir>)> + 'a {
	code.flow.steps.iter().filter_map(|step| {
		let observation = step.observation().filter(|found| found.is_derived)?;
		let (_, closure) = code.closure(&observation.code.into())?;
		Some((code.spot(observation.observer).root, closure))
	})
}

/// The derived values that the function gives to others, each one with a parameter of the same
/// function that receives a place that it reads.
fn given(code: &Code<'_>) -> Vec<(FunctionId, LocalId, LocalId)> {
	let mut found = Vec::new();
	let mut locals = (0..code.function.locals.len() as u32).map(LocalId);
	if !locals.any(|local| code.is_derived(Root::Local(local))) {
		return found;
	}
	for step in &code.flow.steps {
		let Some((callee, operands)) = operands(step) else {
			continue;
		};
		let roots = operands
			.iter()
			.map(|operand| Some(code.spot(operand.place()?).root));
		let roots: Vec<_> = (0..).map(LocalId).zip(roots).collect();
		for &(value, root) in &roots {
			let Some(root) = root.filter(|&root| code.is_derived(root)) else {
				continue;
			};
			let mut read = BTreeSet::new();
			find_read(code, root, &mut read);
			let sources = roots
				.iter()
				.filter(|(_, root)| root.is_some_and(|root| read.contains(&root)));
			found.extend(sources.map(|&(source, _)| (callee, value, source)));
		}
	}
	found
}

/// The function that receives the operands of the statement as its first parameters.
fn operands<'ir>(statement: &'ir Statement) -> Option<(FunctionId, &'ir [Operand])> {
	if let Some(Value::Closure(id, captures)) = value(statement) {
		return Some((*id, captures));
	}
	if let Some(start) = statement.start() {
		return Some((start.function, &start.arguments));
	}
	let call = statement.call()?;
	match call.callee {
		Callee::Function(id) => Some((id, &call.arguments)),
		Callee::Indirect(_) | Callee::Builtin(_) => None,
	}
}

/// Adds the places that a derived value of this function reads.
fn find_read(code: &Code<'_>, value: Root, read: &mut BTreeSet<Root>) {
	if let Root::Local(local) = value
		&& let Some(sources) = code.sources.get(&local)
	{
		read.extend(sources.iter().map(|&source| Root::Local(source)));
	}
	let mut captures: Vec<_> = computations(code)
		.filter(|&(root, _)| root == value)
		.flat_map(|(_, (_, captures))| captures)
		.collect();
	while let Some(capture) = captures.pop() {
		let Some(place) = capture.place() else {
			continue;
		};
		let root = code.spot(place).root;
		if let Some((_, (_, inner))) = code.closure(place) {
			captures.extend(inner);
		} else if root != value && read.insert(root) && code.is_derived(root) {
			find_read(code, root, read);
		}
	}
}
