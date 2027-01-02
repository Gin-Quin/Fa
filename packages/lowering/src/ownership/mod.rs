//! Ownership runs after expression order and the control flow of calls,
//! matches, loops and handlers are explicit. Each store considers the
//! liveness of its source up to the next definite replacement.

mod captures;
mod cleanup;
mod flow;
mod iterations;
mod loans;
mod notes;
mod places;
mod projection;
mod temporaries;

use std::collections::{HashMap, HashSet};
use std::iter;
use std::ops::Range;
use std::sync::Arc;

use fa_checker::checked::{self, Category, Types};
use fa_checker::{Diagnostic, SourceMap, SourceSpan, codes};
use fa_ir::{
	Block, Builtin, Call, Callee, Function, FunctionId, LocalId, Operand, Ownership, Place,
	Program, Statement, Type, Value,
};

use flow::{Flow, Point};
pub(super) use iterations::Iteration;
pub(super) use loans::{Root, check as check_loans};
pub(super) use notes::{Notes, Site};
use places::{Access, Places, contains, overlap};
pub(super) use places::{written, written_name};

use crate::assembly::Assembly;

/// What each function does with its inputs, including one that an earlier build lowered.
pub(super) struct Contracts(Vec<Contract>);

struct Contract {
	/// What the function takes from the code around it, which only lends it.
	captured: usize,
	parameters: Vec<Parameter>,
}

struct Parameter {
	/// The function only calls or lends this callback.
	is_lent: bool,
	/// The type of the value that it owns.
	taken: Option<checked::Type>,
}

impl Contracts {
	pub(super) fn new(functions: &[checked::Function], lowered: &[Arc<Function>]) -> Self {
		let contract = |(function, lowered): (&checked::Function, &Arc<Function>)| {
			let body = &function.body;
			let parameters = body.parameters(function.parameter_count).map(|id| {
				let parameter = &body.locals[id.0 as usize];
				Parameter {
					is_lent: parameter.direct_function,
					taken: parameter.is_taken.then_some(parameter.value_type),
				}
			});
			let parameters: Vec<_> = parameters.collect();
			Contract {
				captured: lowered.parameter_count.saturating_sub(parameters.len()),
				parameters,
			}
		};
		Self(functions.iter().zip(lowered).map(contract).collect())
	}

	/// Gives nothing for a capture.
	fn parameter(&self, function: FunctionId, index: usize) -> Option<&Parameter> {
		let contract = &self.0[function.index()];
		contract
			.parameters
			.get(index.checked_sub(contract.captured)?)
	}

	fn lends(&self, callee: Callee, index: usize) -> bool {
		matches!(callee, Callee::Function(id)
			if self.parameter(id, index).is_none_or(|parameter| parameter.is_lent))
	}

	fn owned(&self, function: FunctionId, index: usize) -> Option<checked::Type> {
		self.parameter(function, index)?.taken
	}

	/// Whether the code that this statement runs owns the argument.
	fn takes(&self, caller: &Function, statement: &Statement, index: usize) -> bool {
		match called(statement) {
			Some(Callee::Function(id)) => self.owned(id, index).is_some(),
			Some(Callee::Indirect(local)) => caller
				.signature(local)
				.parameters
				.get(index)
				.is_some_and(|parameter| parameter.ownership == Ownership::Owned),
			_ => false,
		}
	}
}

/// Where the source writes each statement of the function.
pub(super) fn spans(
	program: &Program,
	function: FunctionId,
	sites: &[Site],
) -> impl Fn(&Statement) -> SourceSpan {
	let steps = Flow::new(program, program.function(function)).steps;
	let steps = steps.into_iter().map(|step| step as *const Statement);
	let spans: HashMap<_, _> = steps.zip(sites.iter().map(Site::span)).collect();
	move |statement| spans[&(statement as *const Statement)]
}

/// What a call or a task runs.
fn called(statement: &Statement) -> Option<Callee> {
	match statement.start() {
		Some(start) => Some(Callee::Function(start.function)),
		None => statement.call().map(|call| call.callee),
	}
}

/// Decides the ownership of each function that has notes: the earlier build did it for others.
pub(super) fn analyze(
	assembly: &mut Assembly,
	mut notes: Vec<Option<Notes>>,
	contracts: &Contracts,
	types: &Types,
	map: &SourceMap,
	checks: Range<usize>,
) -> Result<(), Vec<Diagnostic>> {
	let program = &mut assembly.program;
	let mut diagnostics = Vec::new();
	for (i, notes) in notes.iter_mut().enumerate() {
		let Some(notes) = notes else { continue };
		temporaries::classify(program, i, notes, contracts, types);
		iterations::prepare(program, i, notes, contracts, types, map);
		let function = &program.functions[i];
		let flow = Flow::new(program, function);
		let analysis = Analysis::new(program, function, flow, notes, contracts, types, map);
		analysis
			.notes
			.lifetimes(types, function, &analysis.flow, &analysis.places);
		let mut decisions = analysis.decide(&mut diagnostics);
		notes.transferred = analysis.transferred(&decisions);
		for (decision, site) in decisions.iter_mut().zip(&mut notes.statements) {
			site.omit(std::mem::take(&mut decision.omitted));
		}
		let function = Arc::make_mut(&mut program.functions[i]);
		apply(&mut function.body, &mut decisions.into_iter());
	}
	if diagnostics.is_empty() {
		// Nothing runs the functions that only validate a declaration.
		notes[checks].fill_with(|| None);
		cleanup::insert(assembly, &mut notes, types);
		for (index, (piece, notes)) in assembly.functions.iter_mut().zip(notes).enumerate() {
			let Some(notes) = notes else { continue };
			if !notes.reversed.is_empty() {
				let function = Arc::make_mut(&mut assembly.program.functions[index]);
				let parameters = (0..function.parameter_count).map(|id| LocalId(id as u32));
				function.order_locals(parameters.collect());
			}
			let limited = notes.statements.iter().zip(0..);
			let limited = limited.filter(|(site, _)| site.changes_arguments);
			piece.limited = limited.map(|(_, point)| point).collect();
			piece.sites = Some(notes.statements);
		}
		Ok(())
	} else {
		Err(diagnostics)
	}
}

/// Tells most of the points without a next use at once, so that a long function takes a time in
/// proportion to its length.
struct Uses {
	/// The last point that reads or changes each local.
	last: Vec<Point>,
	/// Whether each point can be followed by one that is not after it.
	returns: Vec<bool>,
}

impl Uses {
	fn new(function: &Function, flow: &Flow, accesses: &[Access]) -> Self {
		let mut last = vec![0; function.locals.len()];
		for (point, access) in accesses.iter().enumerate() {
			let places = access.reads.iter().map(|read| &read.place);
			for place in places.chain(&access.writes) {
				last[place.local.index()] = point;
			}
		}
		let mut returns = vec![false; accesses.len()];
		// An edge back to an earlier point surrounds all those between.
		let mut start = accesses.len();
		for (point, edges) in flow.edges.iter().enumerate().rev() {
			let targets = [edges.success, edges.other].into_iter().flatten();
			start = targets.fold(start, Point::min);
			returns[point] = start <= point;
		}
		Self { last, returns }
	}

	fn may_follow(&self, here: Point, place: &Place) -> bool {
		self.returns[here] || self.last[place.local.index()] > here
	}
}

struct Analysis<'a> {
	contracts: &'a Contracts,
	escaping: Vec<bool>,
	function: &'a Function,
	flow: Flow<'a>,
	places: Places,
	accesses: Vec<Access>,
	uses: Uses,
	notes: &'a mut Notes,
	types: &'a Types,
	map: &'a SourceMap,
}

#[derive(Default)]
struct Decisions {
	moves: Vec<usize>,
	copies: Vec<usize>,
	borrows: Vec<usize>,
	omitted: Vec<(Place, fa_checker::checked::Type, fa_checker::checked::Type)>,
}

/// Follow the same postorder as the builder. Both engines consume these
/// exact decisions, including moves from a nested record field.
fn apply(block: &mut Block, decisions: &mut impl Iterator<Item = Decisions>) {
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
				apply(first, decisions);
				apply(second, decisions);
			}
			Statement::Loop { body, .. } => apply(body, decisions),
			_ => {}
		}
		let decision = decisions.next().expect("decision per statement");
		for index in decision.borrows {
			let input = &mut statement.inputs_mut()[index];
			*input = Operand::Borrow(input.place().unwrap().clone());
		}
		for index in decision.copies {
			let input = &mut statement.inputs_mut()[index];
			*input = Operand::Copy(input.place().unwrap().clone());
		}
		for index in decision.moves {
			let input = &mut statement.inputs_mut()[index];
			*input = Operand::Move(input.place().unwrap().clone());
		}
	}
}

fn value(statement: &Statement) -> Option<&Value> {
	match statement {
		Statement::Declare {
			value: Some(value), ..
		}
		| Statement::Assign { value, .. } => Some(value),
		_ => None,
	}
}

/// Whether the function can end during the call: it fails, or its task is cancelled while it waits.
fn can_end(callee: Callee) -> bool {
	match callee {
		Callee::Function(_) | Callee::Indirect(_) => true,
		Callee::Builtin(builtin) => builtin.is_async(),
	}
}

/// Whether other tasks can run during the call.
fn waits(program: &Program, caller: &Function, call: &Call) -> bool {
	match call.callee {
		Callee::Function(id) => program.function(id).is_async,
		Callee::Indirect(local) => caller.signature(local).is_async,
		Callee::Builtin(builtin) => builtin.is_async(),
	}
}

impl<'a> Analysis<'a> {
	fn new(
		program: &Program,
		function: &'a Function,
		flow: Flow<'a>,
		notes: &'a mut Notes,
		contracts: &'a Contracts,
		types: &'a Types,
		map: &'a SourceMap,
	) -> Self {
		assert_eq!(flow.steps.len(), notes.statements.len());
		let places = Places::new(function, &flow);
		let mut accesses: Vec<_> = flow.steps.iter().map(|s| places.access(s)).collect();
		let escaping = captures::escaping(&flow, notes, contracts, types);
		captures::delayed_reads(program, &flow, &places, &escaping, &mut accesses);
		Self {
			uses: Uses::new(function, &flow, &accesses),
			contracts,
			escaping,
			function,
			flow,
			places,
			accesses,
			notes,
			types,
			map,
		}
	}

	/// A declaration followed unconditionally by its whole transfer has
	/// no exit where cleanup runs. Split at joins, branches and calls
	/// that could interrupt a sequence, by a failure or a cancellation.
	fn transferred(&self, decisions: &[Decisions]) -> Vec<bool> {
		let mut result = vec![false; self.function.locals.len()];
		let mut assigned = vec![false; result.len()];
		let mut declared = vec![None; result.len()];
		let mut start = 0;
		for (i, step) in self.flow.steps.iter().enumerate() {
			if let Statement::Assign { place, .. } = step {
				assigned[place.local.index()] = true;
			}
			for &moved in &decisions[i].moves {
				let place = step.inputs()[moved].place().unwrap();
				if place.path.is_empty() && declared[place.local.index()] == Some(start) {
					result[place.local.index()] = true;
				}
			}
			let edges = self.flow.edges[i];
			if edges.success != Some(i + 1)
				|| edges.other.is_some()
				|| step.call().is_some_and(|call| can_end(call.callee))
			{
				start = i + 1;
			}
			if let Statement::Declare {
				local,
				value: Some(_),
			} = step
				&& edges.success == Some(i + 1)
			{
				declared[local.index()] = Some(start);
			}
		}
		for (transferred, written) in result.iter_mut().zip(assigned) {
			*transferred &= !written;
		}
		result
	}

	fn decide(&self, diagnostics: &mut Vec<Diagnostic>) -> Vec<Decisions> {
		let mut decisions = Vec::new();
		for (here, &step) in self.flow.steps.iter().enumerate() {
			let mut decision = Decisions::default();
			for (index, input) in step.inputs().iter().enumerate() {
				let Some(place) = input.place() else { continue };
				if self.stores(step, index) {
					let stored = self.store(here, index, input, place, &mut decision);
					diagnostics.extend(stored.err());
					if called(step).is_some()
						&& matches!(input, Operand::Place(_))
						&& decision.moves.last() != Some(&index)
						&& self.contracts.takes(self.function, step, index)
					{
						decision.copies.push(index);
					}
				} else if matches!(value(step), Some(Value::Closure(..)))
					&& matches!(input, Operand::Place(_))
					&& place.path.is_empty()
				{
					decision.borrows.push(index);
				}
			}
			diagnostics.extend(self.outcome(here).err());
			decisions.push(decision);
		}
		decisions
	}

	/// An `await` consumes the task of a place, whose handle stays there: its owner has no use
	/// left for it.
	fn outcome(&self, here: Point) -> Result<(), Diagnostic> {
		let step = self.flow.steps[here];
		let awaited = match step.call() {
			Some(call) if call.callee == Callee::Builtin(Builtin::TaskResult) => {
				call.arguments[0].place()
			}
			_ => None,
		};
		let Some(place) = awaited.and_then(|handle| self.places.source(handle.local)) else {
			return Ok(());
		};
		let span = self.notes.statements[here].span();
		if self.function.local(place.local).ownership != Ownership::Owned
			|| self.places.is_received(place.local)
		{
			return Err(self.cannot_take(Some(here), place, span, true));
		}
		match self.next_use(here, place) {
			Some((point, _, alias)) => Err(self.used_after_move(place, span, true, point, alias)),
			None => Ok(()),
		}
	}

	/// The category that arrives decides: an ordinary value is read, any
	/// other one moves unless the source asks for a copy.
	fn store(
		&self,
		here: Point,
		index: usize,
		input: &Operand,
		place: &Place,
		decision: &mut Decisions,
	) -> Result<(), Diagnostic> {
		// A static function stays in its place, where an observer can look at it.
		if self.function.local(place.local).is_static {
			return Ok(());
		}
		let site = &self.notes.statements[here];
		let source = site.input(index);
		let span = source.map_or_else(|| site.span(), |s| s.span);
		let mut category = self.category(place, source);
		let append = Callee::Builtin(Builtin::ArrayAppend);
		let is_spread = called(self.flow.steps[here]) == Some(append);
		let given = self.source(place, source);
		// An append stores the items of the collection, not the collection.
		let given = match is_spread {
			true => given.and_then(|ty| self.types.collection_item(ty)),
			false => given,
		};
		if let (Some(source), Some(target)) = (given, self.destination(here, index)) {
			category = self
				.projected(source, target, place, input, &mut decision.omitted)
				.map_err(|reason| {
					if reason == Category::Unique {
						self.unique_copy(place, span)
					} else {
						self.cannot_take(Some(here), place, span, false)
					}
				})?;
			if is_spread && !decision.omitted.is_empty() {
				return Err(self.unique_copy(place, span));
			}
		}
		match input {
			Operand::Copy(_) if category == Category::Unique => Err(self.unique_copy(place, span)),
			Operand::Place(_) if category == Category::Ordinary => Ok(()),
			Operand::Place(_) if self.notes.constants.contains(&place.local) => {
				decision.copies.push(index);
				Ok(())
			}
			Operand::Place(_) => {
				self.transfer(here, index, place, span, category)?;
				decision.moves.push(index);
				Ok(())
			}
			_ => Ok(()),
		}
	}

	fn category(&self, place: &Place, source: Option<notes::Source>) -> Category {
		let Some(ty) = place.value_type(self.function) else {
			return Category::Ordinary;
		};
		if !has_data(ty) {
			return Category::Ordinary;
		}
		if place.path.is_empty() {
			let declared = self.notes.locals[place.local.index()];
			let category = self.types.ownership(declared);
			if category == Category::Ordinary || source.is_none_or(|s| s.ty == declared) {
				return category;
			}
		}
		source.map_or_else(
			|| {
				if structure(ty) {
					Category::Structure
				} else {
					Category::Ordinary
				}
			},
			|s| self.types.ownership(s.ty),
		)
	}

	fn stores(&self, step: &Statement, index: usize) -> bool {
		if let Statement::Declare { local, .. } = step
			&& self.function.local(*local).ownership == Ownership::View
		{
			return false;
		}
		if called(step).is_some() {
			// Ordinary and mutable parameters both borrow. An insertion
			// stores its final argument in the receiver.
			let change = step.call().and_then(|call| call.array_change());
			return change
				.is_some_and(|change| change.value.is_some() && index + 1 == step.inputs().len())
				|| self.contracts.takes(self.function, step, index);
		}
		if let Some(Value::Closure(..)) = value(step)
			&& let Statement::Declare { local, .. } = step
			&& !self.escaping[local.index()]
		{
			return false;
		}
		true
	}

	fn transfer(
		&self,
		here: Point,
		index: usize,
		place: &Place,
		span: SourceSpan,
		category: Category,
	) -> Result<(), Diagnostic> {
		let step = self.flow.steps[here];
		let unique = category == Category::Unique;
		if unique && matches!(value(step), Some(Value::Closure(..))) {
			return Err(self.unique_copy(place, span));
		}
		let owner = self.function.local(place.local);
		let mut unit = place.clone();
		places::whole_collection(&mut unit);
		if matches!(step, Statement::Start(_)) && owner.ownership != Ownership::Owned {
			return Err(self.lent_to_detached(place, span));
		}
		// The function can take a part of what it changes, and give it another value.
		let is_changed = owner.ownership == Ownership::Mutable
			&& place.local.index() < self.function.parameter_count
			&& !unique;
		if self.slot(place).1
			|| self.places.modules[place.local.index()]
			|| owner.ownership != Ownership::Owned && !is_changed
		{
			return Err(self.cannot_take(Some(here), place, span, unique));
		}
		// Reads of a sibling operand take place before the transfer.
		// Two transfers in a single aggregate still need distinct owners.
		let stored_again = step.inputs().iter().enumerate().any(|(i, input)| {
			i > index
				&& self.stores(step, i)
				&& matches!(input, Operand::Place(p) if overlap(&unit, p)
					&& self.category(p, self.notes.statements[here].input(i)) != Category::Ordinary)
		});
		let mut captured = self.accesses[here].captured.iter();
		if let Some(&(_, reader)) = captured.find(|(read, _)| overlap(read, &unit)) {
			return Err(self.used_after_move(place, span, unique, reader, None));
		}
		if let Some(lent) = self.lent_with(step, &unit) {
			return Err(self.taken_with(place, lent, span));
		}
		let receiving = step.call().and_then(|call| call.array_change());
		if stored_again
			|| receiving.is_some_and(|c| overlap(c.place, &unit))
			|| self.enters_itself(here, &unit)
			|| self.may_be_shown(here, &unit)
		{
			return Err(self.cannot_take(Some(here), place, span, unique));
		}
		if let Some((point, read, alias)) = self.next_use(here, &unit) {
			let whole = unit.path.len() > read.path.len() && contains(read, &unit);
			return Err(if unique || whole {
				self.used_after_move(place, span, unique, point, alias)
			} else {
				self.cannot_take(Some(here), place, span, false)
			});
		}
		if is_changed && let Some(point) = self.seen_without(here, &unit) {
			return Err(self.left_empty(here, place, &unit, span, point));
		}
		Ok(())
	}

	/// Where the caller can see its value before this place has another one.
	fn seen_without(&self, here: Point, place: &Place) -> Option<Point> {
		let mut points = iter::once(here).chain(self.reached(here, place));
		points.find(|&point| {
			let edges = self.flow.edges[point];
			edges.interrupts || edges.ends && !self.replaces(point, place)
		})
	}

	/// An owner cannot move into one of its own parts.
	fn enters_itself(&self, here: Point, owner: &Place) -> bool {
		let Statement::Assign { place, .. } = self.flow.steps[here] else {
			return false;
		};
		match &self.accesses[here].writes {
			Some(written) => written != owner && contains(owner, written),
			None => contains(owner, &self.places.resolve(place)),
		}
	}

	/// Whether a function written before this point uses a place of a component. It can have given
	/// this place to an element, which reads it at any time.
	fn may_be_shown(&self, here: Point, owner: &Place) -> bool {
		let names = |input: &Operand| {
			(input.place()).is_some_and(|place| overlap(owner, &self.places.resolve(place)))
		};
		let uses = |step: &&Statement| {
			let captured = match (value(step), called(step)) {
				(Some(Value::Closure(..)), _) => usize::MAX,
				(_, Some(Callee::Function(id))) => self.contracts.0[id.index()].captured,
				_ => 0,
			};
			step.inputs().iter().take(captured).any(names)
		};
		self.notes.lasting.contains(&owner.local) && self.flow.steps[..here].iter().any(uses)
	}

	/// The part of the owner that a call reads while it takes the owner.
	fn lent_with(&self, step: &Statement, owner: &Place) -> Option<Place> {
		called(step)?;
		let inputs = step.inputs().iter().enumerate();
		let inputs = inputs.filter(|&(index, _)| !self.stores(step, index));
		let mut lent = inputs.flat_map(|(_, input)| match input {
			Operand::Gather(parts) => parts.iter().map(|part| &part.place).collect(),
			_ => input.place().into_iter().collect::<Vec<_>>(),
		});
		let is_read_first = |place: &Place| {
			(place.value_type(self.function)).is_some_and(fa_ir::Type::is_immediate)
		};
		lent.find(|place| !is_read_first(place) && overlap(owner, &self.places.resolve(place)))
			.map(|place| self.places.resolve(place))
	}

	/// The program doesn't write the names of the library.
	fn name(&self, place: &Place) -> String {
		match self.notes.asked_at {
			Some(_) => places::UNNAMED.to_owned(),
			None => places::name(self.function, place),
		}
	}

	fn taken_with(&self, owner: &Place, lent: Place, span: SourceSpan) -> Diagnostic {
		let owner = self.name(owner);
		let is_unique = self.category(&lent, None) == Category::Unique;
		let lent = self.name(&lent);
		let advice = match is_unique {
			true => "Read what it needs before the call".to_owned(),
			false => format!("Give it a copy (`copy {lent}`)"),
		};
		let message = format!("The call takes `{owner}`, so it can't use `{lent}` too. {advice}");
		Diagnostic::error(message, span).with_code(codes::ARGUMENT_ALIAS)
	}

	/// Report at the later use, with the move beside it. The next round of a loop has no source.
	fn used_after_move(
		&self,
		place: &Place,
		moved: SourceSpan,
		unique: bool,
		reader: Point,
		alias: Option<LocalId>,
	) -> Diagnostic {
		let used = self.notes.statements[reader].span();
		if used.end == 0 {
			return self.cannot_take(None, place, moved, unique);
		}
		let name = self.name(place);
		let line = self.map.file_position("", moved.start).1 + 1;
		let alias = alias
			.map(|alias| places::written_name(self.function.local(alias)))
			.filter(|alias| !alias.starts_with('%'));
		let (code, message) = if let Some(alias) = alias {
			(
				codes::INVALIDATED_REFERENCE,
				format!(
					"`{alias}` refers to `{name}` moved on line {line}. Use the reference before the move"
				),
			)
		} else {
			let fix = if unique {
				"Use its new owner or replace the moved value"
			} else {
				"Copy the field at the move or assign it again before this use"
			};
			(
				codes::MOVED_VALUE,
				format!("`{name}` may have moved on line {line}. {fix}"),
			)
		};
		Diagnostic::error(message, used)
			.with_code(code)
			.with_related(moved, format!("`{name}` moves here"))
	}

	fn cannot_take(
		&self,
		here: Option<usize>,
		place: &Place,
		span: SourceSpan,
		unique: bool,
	) -> Diagnostic {
		let name = self.name(place);
		let is_unnamed = name.starts_with("this value");
		if unique {
			let message = if is_unnamed {
				"This resource already has an owner. Borrow it with `use` or remove the item with `take`".to_owned()
			} else {
				format!(
					"`{name}` must have a single owner. Transfer an owned value or remove the item with `take`"
				)
			};
			return Diagnostic::error(message, span).with_code(codes::MOVED_VALUE);
		}
		let message = if is_unnamed {
			"This store needs an independent structure. Write `copy` before the value that it takes, as in `(copy rows).filter(…)`".to_owned()
		} else if here
			.is_some_and(|here| matches!(value(self.flow.steps[here]), Some(Value::Closure(..))))
		{
			format!(
				"This function keeps a value of its own for `{name}`. Copy it in a variable before the function, `let kept = copy {name}`, and use this variable inside"
			)
		} else {
			let is_place = !places::is_derived(&self.function.local(place.local).value_type);
			let borrow = match is_place {
				true => " or borrow the original with `use`",
				false => "",
			};
			format!("This store needs an independent structure. Write `copy {name}`{borrow}")
		};
		Diagnostic::error(message, span).with_code(codes::REQUIRED_COPY)
	}

	/// The function takes a part of a parameter, and can give it back without this part.
	fn left_empty(
		&self,
		here: Point,
		place: &Place,
		unit: &Place,
		span: SourceSpan,
		seen: Point,
	) -> Diagnostic {
		if !self.reached(here, unit).any(|p| self.replaces(p, unit)) {
			return self.cannot_take(Some(here), place, span, false);
		}
		let (name, part) = (self.name(place), self.name(unit));
		let message = format!(
			"The function takes `{name}`, and can end or wait before `{part}` has another value. Assign it on every path, or write `copy {name}`"
		);
		let error = Diagnostic::error(message, span).with_code(codes::REQUIRED_COPY);
		let seen = self.notes.statements[seen].span();
		match seen.end {
			0 => error,
			_ => error.with_related(seen, format!("`{part}` can have no value here")),
		}
	}

	fn lent_to_detached(&self, place: &Place, span: SourceSpan) -> Diagnostic {
		let name = self.name(place);
		let message = format!(
			"A task that nothing keeps can't use `{name}`. Keep the task and await it, or give it a value that it owns"
		);
		Diagnostic::error(message, span).with_code(codes::DETACHED_LOAN)
	}

	fn unique_copy(&self, place: &Place, span: SourceSpan) -> Diagnostic {
		let name = self.name(place);
		Diagnostic::error(
			format!("`{name}` owns a unique value. Transfer its owner instead of copying it"),
			span,
		)
		.with_code(codes::UNIQUE_COPY)
	}

	/// A source is live if a path reaches an overlapping read before a
	/// covering write. Follow a failed call with the original destination.
	/// Loop heads can be visited from both the entry and the back edge.
	fn next_use(&self, here: Point, place: &Place) -> Option<(Point, &Place, Option<LocalId>)> {
		if !self.uses.may_follow(here, place) {
			return None;
		}
		self.reached(here, place).find_map(|point| {
			let access = &self.accesses[point];
			if let Some(read) = access.reads.iter().find(|r| overlap(&r.place, place)) {
				return Some((point, &read.place, read.alias));
			}
			// Replacing a descendant needs its ancestor's storage.
			let written = access.writes.as_ref()?;
			(contains(place, written) && written != place).then_some((point, written, None))
		})
	}

	/// The points that the function can reach after this one with the same value in the place.
	fn reached(&self, here: Point, place: &Place) -> impl Iterator<Item = Point> {
		let mut pending = Vec::new();
		let mut visited = HashSet::new();
		let mut last = here;
		iter::from_fn(move || {
			let edges = self.flow.edges[last];
			pending.extend(edges.other);
			if !self.replaces(last, place) {
				pending.extend(edges.success);
			}
			last = iter::from_fn(|| pending.pop()).find(|&point| visited.insert(point))?;
			Some(last)
		})
	}

	fn replaces(&self, point: Point, place: &Place) -> bool {
		let written = self.accesses[point].writes.as_ref();
		written.is_some_and(|written| contains(written, place))
	}
}

fn has_data(ty: &Type) -> bool {
	(ty.alternatives().iter())
		.any(|t| matches!(t, Type::Task(_) | Type::Observer) || t.fields().is_some())
}

fn structure(ty: &Type) -> bool {
	ty.alternatives().iter().any(|t| match t {
		Type::Array(..) | Type::Set(_) | Type::Map(_) | Type::Bytes | Type::Recursive(_) => true,
		_ => t
			.fields()
			.is_some_and(|fields| fields.iter().any(|f| structure(&f.value_type))),
	})
}
