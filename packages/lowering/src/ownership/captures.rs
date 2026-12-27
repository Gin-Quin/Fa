//! Only direct invocations and calls to non-storing parameters borrow
//! a closure. Follow generated names (including loop callback bindings)
//! and dependencies between closures back to their capture sites.

use std::collections::HashMap;

use fa_checker::checked::Types;
use fa_ir::{Callee, FunctionId, LocalId, Operand, Place, Program, Statement, Value};

use super::flow::Point;
use super::places::Read;
use super::{Access, Contracts, Flow, Notes, Places, called, value};

pub(super) fn escaping(
	flow: &Flow<'_>,
	notes: &Notes,
	contracts: &Contracts,
	types: &Types,
) -> Vec<bool> {
	let mut escapes = vec![false; notes.locals.len()];
	if !flow
		.steps
		.iter()
		.any(|statement| matches!(value(statement), Some(Value::Closure(..))))
	{
		return escapes;
	}
	let mut sources = vec![Vec::new(); escapes.len()];
	let mut pending = Vec::new();
	for &step in &flow.steps {
		let target = match step {
			Statement::Declare { local, .. } => Some(local.index()),
			Statement::Assign { place, .. } if place.path.is_empty() => Some(place.local.index()),
			_ => None,
		};
		if let Some(to) = target
			&& !notes.temporary[to]
			&& matches!(value(step), Some(Value::Closure(..)))
		{
			pending.push(to);
		}
		for (position, operand) in step.inputs().iter().enumerate() {
			let Some(place) = operand.place() else {
				continue;
			};
			if !place.path.is_empty() || !types.is_callback(notes.ty(place.local)) {
				continue;
			}
			let input = place.local.index();
			if let Some(callee) = called(step) {
				if notes.direct.contains(&place.local) || contracts.lends(callee, position) {
					continue;
				}
			} else if let Some(to) = target
				&& notes.temporary[to]
				&& (matches!(value(step), Some(Value::Use(_) | Value::Closure(..)))
					|| types.is_callback(notes.locals[to]))
			{
				sources[to].push(input);
				continue;
			}
			pending.push(input);
		}
	}
	while let Some(id) = pending.pop() {
		if !escapes[id] {
			escapes[id] = true;
			pending.extend(&sources[id]);
		}
	}
	escapes
}

/// A borrowed capture is read again when the closure runs. A later
/// argument can consume a value between these two points. Record only
/// the paths the body uses so it can still read a sibling of a move.
pub(super) fn delayed_reads(
	program: &Program,
	flow: &Flow<'_>,
	places: &Places,
	escaping: &[bool],
	accesses: &mut [Access],
) {
	let mut bodies = HashMap::new();
	let mut captures = HashMap::<LocalId, Vec<(Place, Point)>>::new();
	for (here, &step) in flow.steps.iter().enumerate() {
		let Statement::Declare {
			local,
			value: Some(value),
		} = step
		else {
			continue;
		};
		if escaping[local.index()] {
			continue;
		}
		let paths = match value {
			Value::Closure(id, inputs) if !inputs.is_empty() => {
				let reads = bodies
					.entry(*id)
					.or_insert_with(|| parameter_reads(program, *id));
				let mut paths = Vec::new();
				for read in reads.iter() {
					let Some(Operand::Place(input)) = inputs.get(read.local.index()) else {
						continue;
					};
					let mut path = input.clone();
					path.path.extend_from_slice(&read.path);
					paths.push((places.resolve(&path), here));
					if let Some(inner) = captures.get(&input.local) {
						paths.extend_from_slice(inner);
					}
				}
				// The closure needs no other part of the values that it borrows.
				let read = paths.iter().map(|(place, _)| Read::of(place));
				accesses[here].reads = read.collect();
				paths
			}
			// The closures of a generic callback are lent together.
			Value::Use(_) | Value::Record(_) => (value.inputs().iter())
				.filter_map(|operand| captures.get(&operand.place()?.local))
				.flatten()
				.cloned()
				.collect(),
			_ => continue,
		};
		if !paths.is_empty() {
			captures.insert(*local, paths);
		}
	}
	if captures.is_empty() {
		return;
	}
	for (step, access) in flow.steps.iter().zip(accesses) {
		let Some(call) = step.call() else { continue };
		let mut add = |local| {
			if let Some(paths) = captures.get(&local) {
				access.captured.extend_from_slice(paths);
			}
		};
		if let Callee::Indirect(local) = call.callee {
			add(local);
		}
		for place in call.arguments.iter().filter_map(Operand::place) {
			add(place.local);
		}
		let captured = access.captured.iter();
		(access.reads).extend(captured.map(|(place, _)| Read::of(place)));
	}
}

fn parameter_reads(program: &Program, id: FunctionId) -> Vec<Place> {
	let function = program.function(id);
	let flow = Flow::new(program, function);
	let places = Places::new(function, &flow);
	let mut paths = Vec::new();
	for step in flow.steps {
		let access = places.access(step);
		for place in access
			.reads
			.into_iter()
			.map(|read| read.place)
			.chain(access.writes)
		{
			if place.local.index() < function.parameter_count && !paths.contains(&place) {
				paths.push(place);
			}
		}
	}
	paths
}
