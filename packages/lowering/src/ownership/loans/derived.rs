//! What the derived values read, which the code that receives one does not see.

use std::collections::{BTreeMap, BTreeSet};

use fa_ir::{FunctionId, LocalId, ModuleId, Operand, Statement, Value};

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
	let computations = computations(code).collect();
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
			find_read(code, &computations, root, &mut read);
			let sources = roots
				.iter()
				.filter(|(_, root)| root.is_some_and(|root| read.contains(&root)));
			found.extend(sources.map(|&(source, _)| (callee, value, source)));
		}
	}
	found
}

/// The function that receives the operands of the statement as its first parameters.
pub(super) fn operands(statement: &Statement) -> Option<(FunctionId, &[Operand])> {
	if let Some(Value::Closure(id, captures)) = value(statement) {
		return Some((*id, captures));
	}
	statement.known_call()
}

/// Adds the places that a derived value of this function reads.
fn find_read(
	code: &Code<'_>,
	computations: &BTreeMap<Root, Closure<'_>>,
	value: Root,
	read: &mut BTreeSet<Root>,
) {
	if let Root::Local(local) = value
		&& let Some(sources) = code.sources.get(&local)
	{
		read.extend(sources.iter().map(|&source| Root::Local(source)));
	}
	let captures = computations.get(&value).map(|&(_, captures)| captures);
	for place in captures.into_iter().flatten().filter_map(Operand::place) {
		let root = code.spot(place).root;
		if root != value && read.insert(root) && code.is_derived(root) {
			find_read(code, computations, root, read);
		}
	}
}
