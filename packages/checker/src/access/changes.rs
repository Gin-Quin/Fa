//! Express a concrete write in the function's public vocabulary, then
//! infer its effect or check it against the paths the function declares.

use fa_parser::SourceSpan;

use super::{Access, Base, Effect, Root, Selection, Step, Term};
use crate::check::Checker;
use crate::checked::{Integer, LocalId, Owner, PathStep, Type};
use crate::codes;
use crate::facts::Side;
use crate::references::{Change, Removal};
use crate::scopes::{Body, ReturnRule};

impl<'tree> Checker<'tree> {
	pub(super) fn symbolic(body: &Body, side: Side) -> Option<Term> {
		if let Some(origin) = side.origin {
			for i in 0..body.access.parameters {
				if let Some(base) = body.facts.read(LocalId(i as u32)).and_then(|s| s.origin)
					&& base.parameter().0 == origin.parameter().0
				{
					let term = if matches!(
						body.locals[i].value_type,
						Some(Type::Array(_) | Type::Table(_))
					) {
						Base::Count(i)
					} else {
						Base::Parameter(i)
					};
					return Some(Term {
						base: term,
						offset: origin.parameter().1 - base.parameter().1,
					});
				}
			}
		}
		(side.interval.minimum == side.interval.maximum).then_some(Term {
			base: Base::Zero,
			offset: side.interval.minimum,
		})
	}

	pub(crate) fn record_change(
		&mut self,
		body: &mut Body,
		root: LocalId,
		path: &[PathStep],
		change: &Change,
		span: SourceSpan,
	) -> Option<()> {
		if body.access.variadic == Some(root) && path.is_empty() {
			self.variadic_write(span);
		}
		// Nothing outside designates an element that the body itself added.
		if let Some(depth) = body.facts.references.own_element(path) {
			let is_removed = depth + 1 == path.len() && matches!(change, Change::Element);
			if !is_removed {
				return Some(());
			}
			return self.record_change(body, root, &path[..depth], &Change::RetainItems, span);
		}
		if let Some(source) = body.local(root)?.capture_from {
			// An unnamed capture stands for a place that this body reaches
			// only through another function.
			let state = body.local(root)?;
			if state.is_snapshot && (body.is_lent || body.return_rule.observes()) {
				let place = match body.is_lent {
					true => " at the top of the component",
					false => "",
				};
				let message = format!(
					"This code has its own copy of `{}`, so the change would be lost: declare it with `state`{place}",
					state.name
				);
				self.error(codes::CAPTURE_WRITE, message, span);
				return None;
			}
			if !state.name.is_empty() {
				body.mark_read(root);
			}
			body.access.captures.record(source, path, change, span);
			return Some(());
		}
		let declared = body.local(root)?.value_type?;
		let Some(root) = self.named_root(body, root) else {
			return Some(());
		};
		let mut steps = self.written_path(body, path);
		match change {
			Change::RetainItems => steps.push(Step::Count),
			Change::Capacity => steps.push(Step::Capacity),
			Change::Table { key, removed } => {
				if !removed {
					let mut count = steps.clone();
					count.push(Step::Count);
					self.cover_effect(
						body,
						Effect {
							declared,
							root,
							path: count,
							invalidates: false,
						},
						span,
					)?;
				}
				steps.push(Step::Item(key.written(body)));
			}
			Change::Remove(bounds) => {
				steps.push(Step::Item(Selection::removed(body, root, bounds)))
			}
			Change::Assign
			| Change::Replace
			| Change::Payload
			| Change::Element
			| Change::Cancel => {}
		}
		let actual = Effect {
			declared,
			root,
			path: steps,
			invalidates: matches!(
				change,
				Change::Remove(_) | Change::Element | Change::Table { removed: true, .. }
			),
		};
		self.cover_effect(body, actual, span)
	}

	/// How a signature names the storage of a local, when the caller can reach it.
	pub(super) fn named_root(&self, body: &Body, local: LocalId) -> Option<Root> {
		if (local.0 as usize) < body.access.parameters {
			return Some(Root::Parameter(local.0 as usize));
		}
		if let Some(ty) = body.access.requirement(local) {
			return Some(Root::Requirement(ty));
		}
		let &(_, id) = body.modules.iter().find(|&&(slot, _)| slot == local)?;
		(body.return_rule != ReturnRule::TopLevel).then(|| Root::Module(self.globals.name_of(id)))
	}

	pub(super) fn written_path(&self, body: &Body, path: &[PathStep]) -> Vec<Step> {
		let mut steps = Vec::new();
		for (depth, step) in path.iter().enumerate() {
			// A map is stored as pairs. In a signature `table[key]`
			// already names the value, without the internal tuple field.
			if matches!(step, PathStep::Field(_, 1))
				&& depth != 0
				&& matches!(path[depth - 1], PathStep::Index(Type::Table(id), _) if id.is_map())
			{
				continue;
			}
			steps.push(match step {
				PathStep::Field(Type::Object(object), field) => {
					Step::Field(self.types.fields(*object)[*field].name.clone())
				}
				PathStep::Shared(field) => Step::Field(field.name.clone()),
				PathStep::Index(_, index) => Step::Item(index.written(body)),
				_ => continue,
			});
		}
		steps
	}

	/// No path goes through a narrowed union, since a caller can pass another
	/// alternative. The function then changes the whole union.
	fn nameable(&self, mut effect: Effect) -> Effect {
		let mut ty = effect.declared;
		for (depth, step) in effect.path.iter().enumerate() {
			if matches!(ty, Type::Union(_)) && matches!(step, Step::Field(_) | Step::Item(_)) {
				effect.path.truncate(depth);
				effect.invalidates = false;
				break;
			}
			let Some(next) = self.step_type(ty, step) else {
				break;
			};
			ty = next;
		}
		effect
	}

	/// A reference parameter designates an element of its owner. The same change,
	/// named from this owner.
	pub(super) fn owner_effect(&self, access: &Access, effect: &Effect) -> Option<Effect> {
		let Root::Parameter(position) = effect.root else {
			return None;
		};
		let is_removal = effect.invalidates && effect.path.is_empty();
		let dependent = access
			.dependent(position)
			.filter(|dependent| is_removal || dependent.changes_with_owner(&self.types))?;
		let fields = dependent.fields.iter().filter_map(|&(ty, field)| {
			let Type::Object(object) = ty else {
				return None;
			};
			Some(Step::Field(self.types.fields(object)[field].name.clone()))
		});
		Some(Effect {
			root: match dependent.owner {
				Owner::Parameter(owner) => Root::Parameter(owner),
				Owner::Module(id) => Root::Module(self.globals.name_of(id)),
			},
			path: fields
				.chain([Step::Item(Selection::every())])
				.chain(effect.path.iter().cloned())
				.collect(),
			..effect.clone()
		})
	}

	pub(super) fn cover_effect(
		&mut self,
		body: &mut Body,
		actual: Effect,
		span: SourceSpan,
	) -> Option<()> {
		let root = actual.root;
		let above = self.owner_effect(&body.access.interface, &actual);
		let mut covered = false;
		for (index, effect) in body.access.interface.changes.iter().enumerate() {
			let removed = match effect.path.is_empty() {
				true => self.owner_effect(&body.access.interface, effect),
				false => Some(effect.clone()),
			};
			if effect.covers(&actual)
				|| above.as_ref().is_some_and(|above| effect.covers(above))
				|| (removed.and_then(|effect| effect.count()))
					.is_some_and(|count| count.covers(&actual))
			{
				if let Some(&(written, _)) = body.access.declarations.get(index) {
					// The effects that a declaration implies stand for it.
					let implied = body.access.declarations.iter_mut();
					implied
						.filter(|(span, _)| *span == written)
						.for_each(|one| one.1 = true);
				}
				covered = true;
			}
		}
		if covered {
			return Some(());
		}
		let is_inferred = body.access.infer
			|| match root {
				// The callers have no word for it, so they read this body first.
				Root::Module(name) => body.access.infer_unwritten && !self.modules.can_name(name),
				Root::Events => body.access.infer_unwritten || !body.is_declared_function(),
				_ => false,
			};
		if is_inferred {
			let effect = self.nameable(actual);
			body.access.interface.changes.push(effect);
			return Some(());
		}
		if (body.access.interface.changes.iter()).any(|effect| effect.allows(&actual)) {
			return Some(());
		}
		let (code, message) = if actual.invalidates {
			(
				codes::INVALIDATION_NOT_COVERED,
				"Declare the elements this operation can invalidate with `invalidates`",
			)
		} else if body.access.interface.changes.iter().any(|effect| {
			effect.root == root
				|| above
					.as_ref()
					.is_some_and(|above| effect.root == above.root)
		}) {
			(
				codes::MUTATION_NOT_COVERED,
				"This write is outside the declared mutation path",
			)
		} else {
			let message = match root {
				Root::Module(_) if body.return_rule == ReturnRule::Initializer => {
					"This runs while the values of the files start, in an order that the code around it doesn't give, so it can't change one of them. Change it in a function, which the entry code calls"
				}
				Root::Module(name) if !self.modules.can_name(name) => {
					"This changes a private value of another file, which `mutates` can't name. Write the body as one expression, `() => do { … }`: its changes are inferred"
				}
				Root::Events => {
					"This runs event handlers, which can change what `mutates` can't name. Write the body as one expression, `() => do { … }`: its changes are inferred"
				}
				_ => "Declare the place this function changes with `mutates`",
			};
			(codes::MUTATION_NOT_DECLARED, message)
		};
		self.error(code, message, span);
		None
	}
}

impl Selection {
	fn removed(body: &Body, root: Root, bounds: &Removal) -> Self {
		if bounds.pop
			&& let Root::Parameter(position) = root
		{
			return Self::One(Term {
				base: Base::Count(position),
				offset: -Integer::ONE,
			});
		}
		let Some(first) = Checker::symbolic(body, bounds.written) else {
			return Self::every();
		};
		let Some(last) = bounds.last else {
			return Self::Range {
				start: Some(first),
				end: None,
				inclusive: false,
			};
		};
		let Some(end) = Checker::symbolic(body, last) else {
			return Self::every();
		};
		if first == end {
			Self::One(first)
		} else {
			Self::Range {
				start: Some(first),
				end: Some(end),
				inclusive: true,
			}
		}
	}
}
