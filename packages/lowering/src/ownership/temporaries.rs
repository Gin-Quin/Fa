//! A compiler-introduced name can stand for a receiver or a narrowed
//! operand. Observing that name is not an owned store. Save a snapshot
//! only when its source can change before the observation.

use std::collections::HashMap;

use fa_checker::checked::{Category, Types};
use fa_ir::{
	Block, Constant, Local, LocalId, Operand, Ownership, Place, Program, Statement, Type, Value,
};

use super::{Flow, Places, has_data, places::overlap, value};

#[derive(Default, Clone, Copy)]
struct Use {
	eligible: bool,
	stored: bool,
	copied: bool,
	snapshot: bool,
	lookup: bool,
	/// Its type owns nothing: a store in it only takes the fields that it shows.
	plain: bool,
}

pub(super) fn classify(
	program: &mut Program,
	index: usize,
	notes: &mut super::Notes,
	types: &Types,
) {
	let function = &program.functions[index];
	let mut uses = vec![Use::default(); function.locals.len()];
	for (i, used) in uses.iter_mut().enumerate() {
		used.plain = types.ownership(notes.locals[i]) == Category::Ordinary;
		used.eligible = notes.temporary[i] && !used.plain;
	}
	for source in &notes.item_sources {
		uses[source.index()].stored = true;
	}
	if !uses.iter().any(|u| u.eligible) {
		return;
	}
	let flow = Flow::new(program, function);
	let places = Places::new(function, &flow);
	collect(&flow, &places, &mut uses);
	// A copy of a resource only takes the fields of a narrower type.
	for (used, &ty) in uses.iter_mut().zip(&notes.locals) {
		used.copied &= types.ownership(ty) != Category::Unique;
	}
	for &alias in &notes.lookups {
		let usage = &mut uses[alias.index()];
		usage.lookup = usage.stored && usage.eligible;
	}
	let positions = flow
		.steps
		.iter()
		.enumerate()
		.filter_map(|(i, statement)| {
			matches!(statement, Statement::Borrow {local, ..} if uses[local.index()].lookup)
				.then_some(i)
		})
		.collect::<Vec<_>>();
	let function = &mut program.functions[index];
	let mut sources = vec![None; function.locals.len()];
	prepare(
		&mut function.body,
		&mut function.locals,
		&uses,
		&mut sources,
	);
	if !positions.is_empty() {
		notes.expand_lookups(&positions);
	}
}

/// The local that a statement gives its whole value.
fn target(statement: &Statement) -> Option<LocalId> {
	match statement {
		Statement::Declare { local, .. } => Some(*local),
		Statement::Assign { place, .. } if place.path.is_empty() => Some(place.local),
		_ => None,
	}
}

fn collect(flow: &Flow<'_>, places: &Places, uses: &mut [Use]) {
	let mut last = vec![0; uses.len()];
	let mut writes = vec![Vec::new(); uses.len()];
	let mut renamed = Vec::new();
	for (i, &statement) in flow.steps.iter().enumerate() {
		for read in places.access(statement).reads {
			last[read.place.local.index()] = i;
		}
		let mut write = |place: &Place| {
			let place = places.resolve(place);
			writes[place.local.index()].push((i, place));
		};
		if let Statement::Assign { place, .. } = statement {
			uses[place.local.index()].stored = true;
			write(place);
		}
		if let Some(call) = statement.call() {
			for argument in &call.arguments {
				if let Operand::Borrow(place) = argument {
					write(place);
				}
			}
			if let Some(change) = call.array_change() {
				uses[change.place.local.index()].stored = true;
				write(change.place);
				if let Some(item) = change.value.and_then(Operand::place)
					&& item.path.is_empty()
				{
					uses[item.local.index()].stored = true;
				}
			}
			continue;
		}
		for input in statement.inputs() {
			if let Some(place) = input.place()
				&& place.path.is_empty()
			{
				let source = place.local.index();
				if matches!(input, Operand::Copy(_)) {
					uses[source].copied = true;
				} else if target(statement).is_some_and(|local| uses[local.index()].plain) {
					continue;
				} else if let Statement::Declare {
					local,
					value: Some(Value::Use(_)),
				} = statement
					&& uses[local.index()].eligible
				{
					renamed.push((source, local.index()));
				} else {
					uses[source].stored = true;
				}
			}
		}
	}
	// A second temporary only observes the first one, unless it is stored.
	for (source, name) in renamed.into_iter().rev() {
		uses[source].stored |= uses[name].stored;
	}
	// A forced receiver can precede an index or slice bound that writes
	// the source. Mutations before the receiver (such as the previous
	// rounds of a reduction) or after the read need no snapshot.
	for (i, statement) in flow.steps.iter().enumerate() {
		let Statement::Declare {
			local,
			value: Some(Value::Use(Operand::Place(place))),
		} = statement
		else {
			continue;
		};
		let usage = &mut uses[local.index()];
		if !usage.eligible || usage.stored {
			continue;
		}
		let source = places.resolve(place);
		let writes = &writes[source.local.index()];
		let next = writes.partition_point(|(point, _)| *point <= i);
		usage.snapshot = writes[next..]
			.iter()
			.take_while(|(point, _)| *point < last[local.index()])
			.any(|(_, p)| overlap(p, &source));
	}
}

fn prepare(block: &mut Block, locals: &mut [Local], uses: &[Use], sources: &mut [Option<Place>]) {
	let mut expand = false;
	for statement in &mut block.statements {
		match statement {
			Statement::If {
				then_block: first,
				else_block: second,
				..
			}
			| Statement::Catch {
				body: first,
				handler: second,
				..
			} => {
				prepare(first, locals, uses, sources);
				prepare(second, locals, uses, sources);
			}
			Statement::Loop { body, .. } => prepare(body, locals, uses, sources),
			Statement::Borrow { local, .. } if uses[local.index()].lookup => expand = true,
			_ => {}
		}
		recover_fields(statement, locals, sources);
		let Some(target) = target(statement) else {
			continue;
		};
		let usage = uses[target.index()];
		if !usage.eligible || !has_data(&locals[target.index()].value_type) {
			continue;
		}
		if usage.copied
			&& matches!(
				value(statement),
				Some(Value::Record(_) | Value::Tag(..) | Value::Array(_) | Value::Use(_))
			) {
			// A copy around an aggregate or conditional covers its inputs.
			for operand in statement.inputs_mut() {
				if let Operand::Place(place) = operand {
					*operand = Operand::Copy(place.clone());
				}
			}
		}
		if !usage.stored {
			observe(statement, target, usage.snapshot, locals, sources);
		}
	}

	if expand {
		expand_lookups(block, locals, uses);
	}
}

/// Destructuring saves its input once before selecting fields. Recover an
/// unchanged place so a field can move independently of its siblings.
/// Explicit references never enter this table.
fn recover_fields(statement: &mut Statement, locals: &[Local], sources: &[Option<Place>]) {
	for input in statement.inputs_mut() {
		if let Operand::Place(place) = input
			&& !place.path.is_empty()
			&& let Some(source) = &sources[place.local.index()]
			&& place
				.resolve_from(&locals[place.local.index()].value_type, |_, _| {})
				.is_some_and(has_data)
		{
			let mut field = source.clone();
			field.path.append(&mut place.path);
			*place = field;
		}
	}
}

/// A name that is only read needs no storage of its own. Choose between
/// a snapshot, a borrow and a read-only view of fewer fields.
fn observe(
	statement: &mut Statement,
	target: LocalId,
	snapshot: bool,
	locals: &mut [Local],
	sources: &mut [Option<Place>],
) {
	let Statement::Declare {
		value: Some(Value::Use(Operand::Place(place))),
		..
	} = statement
	else {
		return;
	};
	let place = place.clone();
	let observed = &locals[target.index()].value_type;
	let Some(source) = place.resolve_from(&locals[place.local.index()].value_type, |_, _| {})
	else {
		if snapshot {
			statement.inputs_mut()[0] = Operand::Copy(place);
		}
		return;
	};
	let loses_tag = source != observed && matches!(observed, Type::Tagged(_));
	if snapshot || loses_tag {
		statement.inputs_mut()[0] = Operand::Copy(place);
		return;
	}
	let stored = source.alternatives();
	let same_layout = observed
		.alternatives()
		.iter()
		.all(|member| stored.contains(member));
	if !same_layout {
		// The owner, including its hidden fields, stays in place.
		locals[target.index()].ownership = Ownership::View;
		return;
	}
	if source == observed && place.indices().next().is_none() {
		sources[target.index()] = Some(place.clone());
	}
	locals[target.index()].ownership = Ownership::Borrowed;
	*statement = Statement::Borrow {
		local: target,
		place,
		guard: None,
	};
}

/// A stored lookup transfers from the actual owner on the success edge.
/// On a miss, the result stays `none`. The usual move analysis checks
/// both paths, including further uses of the same collection.
fn expand_lookups(block: &mut Block, locals: &mut [Local], uses: &[Use]) {
	let mut aliases = HashMap::new();
	for statement in std::mem::take(&mut block.statements) {
		let Statement::Borrow {
			local,
			mut place,
			guard: Some(condition),
		} = statement
		else {
			block.statements.push(statement);
			continue;
		};
		// Each `?.` of a chain names its receiver. Only its owner can give a part.
		if let Some(Place { local, path }) = aliases.get(&place.local) {
			place.local = *local;
			place.path.splice(0..0, path.iter().cloned());
		}
		aliases.insert(local, place.clone());
		if !uses[local.index()].lookup {
			block.statements.push(Statement::Borrow {
				local,
				place,
				guard: Some(condition),
			});
			continue;
		}
		locals[local.index()].ownership = Ownership::Owned;
		block.statements.push(Statement::Declare {
			local,
			value: Some(Value::Use(Operand::Constant(Constant::None))),
		});
		block.statements.push(Statement::If {
			condition,
			then_block: Block {
				statements: vec![Statement::Assign {
					place: local.into(),
					value: Value::Use(Operand::Place(place)),
				}],
			},
			else_block: Block::default(),
		});
	}
}
