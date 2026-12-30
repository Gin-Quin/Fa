//! `for parallel`: a loop whose rounds several threads share. The [ownership pass] checks what the
//! rounds change.
//!
//! [ownership pass]: ../../../design/lowering.md

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{Parallel, Range, Target, Type};
use crate::codes;
use crate::iteration::Count;
use crate::scopes::Body;
use crate::statements::initialize;
use crate::syntax;
use crate::values::{Value, Wants};

impl<'tree> Checker<'tree> {
	/// The number of threads that `parallel(threads = …)` asks for, if it does.
	pub(crate) fn threads(
		&mut self,
		body: &mut Body<'tree>,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Option<Value>> {
		if self.target != Target::Native {
			self.error(
				codes::NATIVE_ONLY,
				"A JavaScript program has a single thread for this loop: `for parallel` needs the native target. Write `for`",
				span,
			);
			return None;
		}
		let mut threads = None;
		for &argument in arguments {
			match syntax::supplied_argument(self.tree, argument) {
				Some((name, value)) if self.text(name) == "threads" && threads.is_none() => {
					let wants = Wants::Type(Type::Integer(self.integer()));
					threads = Some(self.value(body, value, wants)?);
				}
				_ => {
					self.error(
						codes::UNKNOWN_ARGUMENT,
						"`parallel` only takes a number of threads: write `parallel(threads = 4)`",
						self.span(argument),
					);
					return None;
				}
			}
		}
		Some(threads)
	}

	/// Lets the threads share the rounds of a loop that knows their number.
	pub(crate) fn share_rounds(
		&mut self,
		body: &mut Body<'tree>,
		count: &mut Count,
		threads: Option<Value>,
	) -> Option<()> {
		let span = count.counter.range.span();
		let is_known = matches!(*count.counter.range, Range::Direct { end: Some(_), .. });
		if !is_known || count.counter.code_point.is_some() || count.stages.is_some() {
			self.error(
				codes::NOT_ITERABLE,
				"The threads share the rounds before they run: give `for parallel` a collection, or a range written with its end",
				span,
			);
			return None;
		}
		let threads = match threads {
			Some(threads) => {
				let effects = threads.effects;
				let local = body.temporary(threads.span(), threads.value_type())?;
				let (declaration, _) = initialize(self, body, local, threads, None);
				count.prefix.insert(0, declaration);
				count.counter.effects = effects.then(count.counter.effects);
				Some(local)
			}
			None => None,
		};
		count.parallel = Some(Parallel { threads });
		Some(())
	}

	/// What would leave a round for something else than the next one.
	pub(crate) fn stays_in_round(
		&mut self,
		body: &Body,
		construct: &str,
		span: SourceSpan,
	) -> Option<()> {
		if !body.in_rounds {
			return Some(());
		}
		let message = format!(
			"{construct} can't be used in a `for parallel`, whose rounds run at the same time"
		);
		self.error(codes::PARALLEL_ROUND, message, span);
		None
	}
}
