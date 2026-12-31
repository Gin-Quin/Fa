//! The rounds of a `for parallel` run at the same time, on several threads. A round only changes
//! what it declares and its own items, those at the position of its counter. The other rounds can't
//! look at these items.
//!
//! A round sees what the functions that it calls do, as any other caller. It knows nothing of a
//! function that comes from a parameter: the call that gives this one answers for it.

use std::collections::BTreeSet;
use std::ops::Range;

use fa_ir::{
	BinaryOperator, Callee, FunctionId, LocalId, ModuleId, Operand, Place, Statement,
	UnaryOperator, Value,
};

use super::super::flow::Point;
use super::super::value;
use super::code::{Root, Spot, Step};
use super::effects::Effects;
use super::uses::Act;
use super::walk::Walk;
use super::{Access, Problem, Refusal};

/// The statements of the rounds, with the locals that belong to each one.
struct Rounds {
	body: Range<Point>,
	counter: LocalId,
	own: BTreeSet<LocalId>,
}

/// The use of a place that several rounds can reach.
struct Shared {
	spot: Spot,
	point: Point,
	input: Option<usize>,
	/// It only asks how many items the place has, or whether one is there.
	counts: bool,
}

impl<'ir> Walk<'_, 'ir> {
	pub fn check_rounds(&mut self) {
		if !self.code.has_rounds {
			return;
		}
		for (point, &statement) in self.code.flow.steps.iter().enumerate() {
			let effects = self.effects(point, statement);
			self.summary.effects.add(&effects);
			self.summary.effects.runs.extend(effects.runs);
			for (changed, is_own) in self.changed_in_rounds(statement) {
				match is_own {
					true => self.check_followed(changed, point),
					// The callee has the error.
					false => _ = self.summary.in_rounds.insert(changed),
				}
			}
			self.check_functions(point, statement);
			let Statement::Loop {
				parallel: Some(parallel),
				body,
				..
			} = statement
			else {
				continue;
			};
			let body = point - body.all_statements().count()..point;
			let steps = self.code.flow.steps[body.clone()].iter();
			let own = steps.filter_map(|step| match step {
				Statement::Catch { error, .. } => Some(*error),
				_ => step.declared(),
			});
			let counter = parallel.counter;
			self.check_body(&Rounds {
				own: own.chain([counter, parallel.end]).collect(),
				body,
				counter,
			});
		}
	}

	fn check_body(&mut self, rounds: &Rounds) {
		let (mut read, mut changed, mut unknown) = (Vec::new(), Vec::new(), Vec::new());
		for point in rounds.body.clone() {
			let statement = self.code.flow.steps[point];
			let effects = self.effects_of_calls(point, statement);
			self.check_thread(rounds, point, statement, &effects);
			let counted = counted(statement).map(|place| self.code.spot(place));
			let shared = |mut spot: Spot| {
				spot.root = self.code.root(spot.root);
				Shared {
					spot,
					point,
					input: None,
					counts: false,
				}
			};
			for (spot, act, input) in self.accesses(statement) {
				let uses = match act {
					Act::Read => &mut read,
					_ => &mut changed,
				};
				let counts = counted.as_ref() == Some(&spot);
				uses.push(Shared {
					input,
					counts,
					..shared(spot)
				});
			}
			let whole = |module: ModuleId| shared(Spot::whole(Root::Module(module)));
			read.extend(effects.reads.iter().map(whole));
			unknown.extend(effects.changes.iter().map(whole));
			let captures_conflict = effects.changes_captured || {
				let is_shared = |change: &Shared| !rounds.owns(change.spot.root);
				effects.reads_captured && changed.iter().any(is_shared)
			};
			if captures_conflict {
				(self.refusals).push(refusal(Problem::RoundFunction, point, None, None));
			}
			self.summary.shared.extend(effects.runs);
		}
		changed.retain(|change| !rounds.owns(change.spot.root));
		let mut refused = BTreeSet::new();
		for change in &changed {
			self.check_followed(change.spot.clone(), change.point);
			let Some(own) = rounds.item(&change.spot) else {
				self.refuse(Problem::RoundChange, change, change.point);
				refused.insert((change.point, change.spot.root));
				continue;
			};
			let meets = |other: &&Shared| {
				other.spot.overlaps(&change.spot)
					&& rounds.item(&other.spot).as_ref() != Some(&own)
					&& !(other.counts && other.spot.is_above(&change.spot))
			};
			if let Some(other) = read.iter().chain(&changed).find(meets) {
				self.refuse(Problem::RoundRead, other, change.point);
			}
		}
		// The call shows most changes of the functions that it names.
		unknown.retain(|change| !refused.contains(&(change.point, change.spot.root)));
		for change in &unknown {
			self.refuse(Problem::RoundCallee, change, change.point);
		}
	}

	/// Refuses what belongs to one thread: tasks and observers. A reference declared outside would
	/// lead every round to another place.
	fn check_thread(
		&mut self,
		rounds: &Rounds,
		point: Point,
		statement: &'ir Statement,
		effects: &Effects,
	) {
		let is_shared = |local: LocalId| !rounds.own.contains(&local);
		let mut handled = self.handled_roots(statement).into_iter();
		let problem = match statement {
			_ if effects.is_tied || effects.starts => Problem::RoundThread,
			_ if handled.any(|root| !rounds.owns(root)) => Problem::RoundThread,
			Statement::Reborrow { local, .. }
			| Statement::ClearReference(local)
			| Statement::Resolve {
				local,
				rebind: true,
				..
			} if is_shared(*local) => Problem::RoundName,
			_ => return,
		};
		self.refusals.push(refusal(problem, point, None, None));
	}

	/// The places that the rounds of the functions called by the statement change, and whether each
	/// one belongs to this function. An unknown function can be any one of its type, and only
	/// changes the captured places that every thread can reach.
	fn changed_in_rounds(&self, statement: &'ir Statement) -> Vec<(Spot, bool)> {
		let mut changed = Vec::new();
		let mut add = |function: FunctionId,
		               captured: usize,
		               operands: &mut dyn Iterator<Item = &Operand>| {
			let parts = &self.known.summaries[function.index()].in_rounds;
			for (position, operand) in (captured..).zip(operands) {
				if let Some(place) = operand.place() {
					let given = self.lent_parts(place, (function, position), parts);
					changed.extend(given.map(|(given, _)| (given, true)));
				}
			}
			let of_modules = parts
				.iter()
				.filter(|part| matches!(part.root, Root::Module(_)));
			changed.extend(of_modules.map(|part| (part.clone(), false)));
		};
		if let Some((function, operands)) = statement.known_call() {
			add(function, 0, &mut operands.iter());
		}
		if let Some(Callee::Indirect(local)) = statement.callee() {
			if let Some((function, captures)) = self.lasting_closure(&local.into()) {
				add(function, 0, &mut captures.iter().chain(statement.inputs()));
			} else {
				let signature = self.code.function.signature(local);
				for &(captured, function) in &*self.functions_of(signature) {
					add(function, captured, &mut statement.inputs().iter());
				}
			}
		}
		let given = statement.inputs().iter().filter_map(Operand::place);
		for (_, (function, captures)) in given.filter_map(|place| self.code.closure(place)) {
			add(function, 0, &mut captures.iter());
		}
		changed
	}

	/// Refuses the change of a value that observers can follow, since they belong to one thread. The
	/// callers answer for a parameter.
	fn check_followed(&mut self, changed: Spot, point: Point) {
		if self.code.is_followed(&changed, self.known.codes) {
			(self.refusals).push(refusal(Problem::RoundSignal, point, None, None));
		} else if self.code.is_changeable(changed.root) {
			self.summary.in_rounds.insert(changed.seen_outside());
		}
	}

	/// Checks the functions that the statement gives to the rounds of another function.
	fn check_functions(&mut self, point: Point, statement: &'ir Statement) {
		let given = self.given(statement, |summary| &summary.shared);
		if given.is_empty() {
			return;
		}
		let changed_in_rounds = self.changed_in_rounds(statement);
		for (input, argument) in given {
			let Some(place) = argument.place() else {
				continue;
			};
			let mut effects = Effects::default();
			self.run_value(place, &[], &mut effects);
			let mut uses = Vec::new();
			self.captured(Some(place), None, &mut uses);
			let module = |module: ModuleId| Spot::whole(self.code.root(Root::Module(module)));
			let changes = effects.changes.iter().map(module);
			let mut changes = (uses.iter())
				.filter(|(_, act, _)| *act != Act::Read)
				.map(|(spot, ..)| spot.clone())
				.chain(changes);
			let changed = changes.next();
			let reads = (uses.iter().map(|(spot, ..)| spot.clone()))
				.chain(effects.reads.iter().map(module))
				.collect::<Vec<_>>();
			let conflict = changed_in_rounds.iter().find_map(|(changed, _)| {
				let mut changed = changed.clone();
				changed.root = self.code.root(changed.root);
				reads.iter().find(|read| read.overlaps(&changed)).cloned()
			});
			let is_unknown =
				effects.changes_captured || effects.reads_captured && !changed_in_rounds.is_empty();
			let problem = match argument {
				Operand::Forward(_) => Problem::Failing,
				_ if changed.is_some() || is_unknown => Problem::RoundFunction,
				_ if effects.is_tied || effects.starts => Problem::RoundThread,
				_ if conflict.is_some() => Problem::RoundRead,
				_ => {
					self.summary.shared.extend(effects.runs);
					continue;
				}
			};
			let spot = changed.or(conflict);
			(self.refusals).push(refusal(problem, point, Some(input), spot));
		}
	}

	fn refuse(&mut self, problem: Problem, used: &Shared, began: Point) {
		let spot = Some(used.spot.clone());
		self.refusals.push(Refusal {
			began,
			..refusal(problem, used.point, used.input, spot)
		});
	}
}

impl Rounds {
	fn owns(&self, root: Root) -> bool {
		matches!(root, Root::Local(local) if self.own.contains(&local))
	}

	/// The path to the item of the round that holds the place. A slice that the round declares can
	/// start anywhere.
	fn item(&self, spot: &Spot) -> Option<Vec<Step>> {
		let item = spot.round(self.counter)?;
		let is_fixed = match item.last() {
			Some(Step::Round(_, Some(slice))) => !self.own.contains(slice),
			_ => true,
		};
		is_fixed.then_some(item)
	}
}

fn refusal(problem: Problem, point: Point, input: Option<usize>, spot: Option<Spot>) -> Refusal {
	Refusal {
		problem,
		point,
		input,
		spot,
		access: Access::Change,
		began: point,
	}
}

/// The collection whose items the statement only counts.
fn counted(statement: &Statement) -> Option<&Place> {
	match value(statement)? {
		Value::Unary {
			operator: UnaryOperator::Length(_),
			operand,
			..
		}
		| Value::Binary {
			operator: BinaryOperator::IsLive,
			left: operand,
			..
		} => operand.place(),
		_ => None,
	}
}
