//! The conditional diagnostics: a diagnostic reported once its condition
//! is settled, if it holds (a parameter of a cycle used, a read after a
//! flush point or an iteration that a `watch` block reaches).

use crate::check::Walker;
use crate::diagnostics::codes::advanced::REF013;
use crate::ids::{NodeId, PlaceId, SymbolId};
use crate::modules::ResultBorrow;

impl Walker<'_> {
	/// Reports a diagnostic once per `key`, or as a flow diagnostic without
	/// one; with a condition, once it is settled, if it holds. A condition
	/// belongs to the flow round that made it (`end_conditionals`).
	pub(crate) fn report_when(
		&mut self,
		key: Option<(NodeId, &'static str)>,
		diagnostic: crate::diagnostics::Diagnostic,
		condition: Option<Condition>,
	) {
		match (condition, key) {
			(Some(condition), _) if self.quiet == 0 => {
				let conditional = Conditional {
					condition,
					key,
					round: self.current_round(),
					diagnostic,
				};
				self.tasks.conditional.push(conditional);
			}
			(Some(_), _) => {}
			(None, None) => self.report_flow(diagnostic),
			(None, Some(key)) if self.quiet == 0 && self.reported_once.insert(key) => {
				self.report(diagnostic)
			}
			(None, Some(_)) => {}
		}
	}

	/// A flow round starts (`push_flow_buffer`): the conditions its body
	/// makes in it are its own.
	pub(super) fn start_conditionals(&mut self) {
		self.tasks.rounds.0 += 1;
		let round = self.tasks.rounds.0;
		self.tasks.rounds.1.push(round);
	}

	/// A flow round ends (its buffer popped): a discarded one takes its
	/// conditions with it; a kept one gives them to the round around it in
	/// the same body, or keeps them for good (a function's walk is done).
	pub(super) fn end_conditionals(&mut self, keep: bool) {
		let Some(round) = self.tasks.rounds.1.pop() else {
			return;
		};
		let around = self.current_round();
		match keep {
			false => (self.tasks.conditional).retain(|waiting| waiting.round != Some(round)),
			true => (self.tasks.conditional.iter_mut())
				.filter(|waiting| waiting.round == Some(round))
				.for_each(|waiting| waiting.round = around),
		}
	}

	/// The open flow round of the current body, if any.
	fn current_round(&self) -> Option<u32> {
		match self.body.flow_buffers.is_empty() {
			true => None,
			false => self.tasks.rounds.1.last().copied(),
		}
	}

	/// The end of the file's walk: a read after a flush point, or a place
	/// lent across a wait, is reported if an effect of a `watch` block of
	/// the file reaches it, as a call with that effect would.
	pub(crate) fn finish_flushed_references(&mut self) {
		let effects = self.watch_effects.clone();
		for (n, place, always) in std::mem::take(&mut self.tasks.lent) {
			if always || (effects.iter()).any(|effect| self.may_overlap(effect.place, place)) {
				let text = self.place_text(place);
				let message = format!(
					"`{text}` may be changed by another task or a `watch` block while the code it is lent to waits: give it a copy"
				);
				let diagnostic = self.diagnostic(&REF013, n, message);
				self.report_when(Some((n, REF013.id)), diagnostic, None);
			}
		}
		// the cycles are settled: only the flushed reads are left
		for conditional in std::mem::take(&mut self.tasks.conditional) {
			let reached = match conditional.condition {
				Condition::Flushed(symbol, state) => {
					let state = self.facts.refs.get(state).clone();
					(effects.iter()).any(|effect| {
						self.change_reaches(symbol, &state, effect.place, effect.invalidates)
							.1
					})
				}
				Condition::Iterated(collection) => (effects.iter()).any(|effect| {
					self.iteration_breaks(collection, effect.place, effect.invalidates)
				}),
				Condition::Cycle(..) => false,
			};
			if reached {
				self.report_when(conditional.key, conditional.diagnostic, None);
			}
		}
	}
}

/// A parameter of a function of a cycle not yet settled, and where the
/// cycle settles (a position in `Walker::walking_functions`).
pub(super) type CycleParameter = (SymbolId, usize);

/// What a conditional diagnostic waits for.
pub(crate) enum Condition {
	/// A parameter of a cycle used at least so much
	/// (`Walker::finish_result_borrows`).
	Cycle(CycleParameter, ResultBorrow),
	/// A reference read after a flush point: an effect of a `watch` block
	/// of the file reaches it (`Walker::finish_flushed_references`).
	Flushed(SymbolId, crate::ids::RefStateId),
	/// A flush point in a loop over a collection: an effect of a `watch`
	/// block of the file changes it (`REF012`, the same).
	Iterated(PlaceId),
}

/// A diagnostic that holds once its condition does, reported once per `key`.
pub(crate) struct Conditional {
	pub(super) condition: Condition,
	/// Reported once per key; a flow diagnostic has none.
	pub(super) key: Option<(NodeId, &'static str)>,
	/// The open flow round of its body that made it (`None`: none).
	round: Option<u32>,
	pub(super) diagnostic: crate::diagnostics::Diagnostic,
}
