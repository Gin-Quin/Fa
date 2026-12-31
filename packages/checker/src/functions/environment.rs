//! A closure reads names of the enclosing body through captures. While it
//! cannot escape, these captures still designate the places of that body.

use fa_parser::SourceSpan;

use crate::access::Write;
use crate::check::Checker;
use crate::checked::{Integer, LocalId};
use crate::facts::Side;
use crate::intervals::Interval;
use crate::scopes::{Body, LocalKind, LocalState};
use crate::syntax;
use crate::tasks::INSTANCE;

impl<'tree> Checker<'tree> {
	/// Resolve candidates in the enclosing lexical scope. Only reads in
	/// the checked body become captures, so shadowing does not copy a value.
	/// An observer copies the values that it does not follow.
	pub(super) fn enclose(
		&mut self,
		body: &mut Body<'tree>,
		outer: &Body<'tree>,
		root: usize,
		escapes: bool,
	) {
		for name in self.names(root) {
			let text = self.text(name);
			if body.lookup(text).is_some() {
				continue;
			}
			// The body reads a shared value itself, even when it is stored.
			let captured = outer.lookup(text).filter(|&local| {
				!outer.is_module(local) && !self.is_bound_inside(outer, local, text)
			});
			if let Some(local) = captured {
				let is_snapshot = match body.is_lent {
					true => !outer.is_lasting(local),
					false => escapes || body.return_rule.observes() && !self.follows(outer, local),
				};
				capture(body, outer, local, text, name.span(), is_snapshot);
			} else if let Some(local) = self.connected_module(outer, text)
				&& outer.keeps(local)
				&& let Some(inner) = self.environment(body, outer, local)
			{
				adopt(body, outer, inner, local);
			}
		}
	}

	/// The tasks that this code of a component starts belong to the instance.
	pub(super) fn enclose_instance(
		&mut self,
		body: &mut Body<'tree>,
		outer: &Body<'tree>,
		root: usize,
		escapes: bool,
	) {
		if let Some(instance) = outer.lookup(INSTANCE)
			&& syntax::starts_task(self.tree, root)
		{
			let is_snapshot = !body.is_lent && (escapes || body.return_rule.observes());
			let span = self.span(root);
			capture(body, outer, instance, INSTANCE, span, is_snapshot);
		}
	}

	/// A cleanup function sees the reactive values of the run that it ends, those of the top of a
	/// file too.
	pub(super) fn keep_reactive_values(
		&mut self,
		body: &mut Body<'tree>,
		outer: &mut Body<'tree>,
		root: usize,
	) -> Option<()> {
		for name in self.names(root) {
			let text = self.text(name);
			let is_local = |local| !outer.is_module(local);
			if body.lookup(text).is_some() || outer.lookup(text).is_some_and(is_local) {
				continue;
			}
			if let Some(module) = self.reactive_named(outer, text) {
				let local = self.module_local(outer, module)?;
				capture(body, outer, local, text, name.span(), true);
			}
		}
		Some(())
	}

	/// Two captures can name one place, and a captured function can change
	/// another capture. Give the body the same knowledge as its environment
	/// about its locals from `position`.
	pub(crate) fn share_environment(
		&mut self,
		body: &mut Body<'tree>,
		outer: &Body<'tree>,
		mut position: usize,
	) -> Option<()> {
		body.facts.references.open(&outer.facts.references);
		while let Some(state) = body.locals.get(position) {
			let local = LocalId(position as u32);
			position += 1;
			let Some(source) = state.capture_from.filter(|_| !state.is_snapshot) else {
				continue;
			};
			if let Some(reference) = self.shared_reference(outer, source) {
				let root = self.environment(body, outer, reference.root())?;
				if reference.stays_present(outer, source)
					&& let Some(range) = outer.local(source)?.value_type.and_then(Interval::tracked)
				{
					// The alternatives after `none`, which comes first.
					let present = Interval {
						minimum: Integer::ONE,
						..range
					};
					body.facts.assign(local, Side::within(present));
				}
				reference.share(body, local, root);
				if let Some(&view) = outer.access.views.get(&source) {
					body.access.views.insert(local, view);
				}
			}
			let writes = outer.access.captures.changes(source);
			self.share_writes(body, outer, local, writes)?;
			let mut given = Vec::new();
			for &place in outer.access.captures.given(source) {
				let place = self.environment(body, outer, place)?;
				body.give_place(&self.types, place);
				given.push(place);
			}
			body.access.captures.give(local, given);
			for (&source, &is_followed) in
				outer.borrowed_captures.get(&source).into_iter().flatten()
			{
				let shared = self.environment(body, outer, source)?;
				body.borrow_captures(local, [(shared, is_followed)]);
			}
			self.share_code(body, outer, (local, source))?;
			self.share_derivation(body, outer, (local, source))?;
		}
		Some(())
	}

	/// A recursive call uses again all that the body captures.
	pub(super) fn share_recursion(
		&mut self,
		body: &mut Body<'tree>,
		outer: &Body<'tree>,
		own: LocalId,
	) -> Option<()> {
		let captures: Vec<_> = (0..body.locals.len() as u32)
			.map(LocalId)
			.filter(|local| body.locals[local.0 as usize].capture_from.is_some())
			.collect();
		for &source in &captures {
			body.borrow_nested(own, source);
		}
		body.access.recurses(own, captures);
		let known = body.local(own)?.local_function.as_ref();
		let (writes, followed) = known.map_or_else(Default::default, |known| {
			(known.writes.clone(), known.followed.clone())
		});
		for source in followed {
			let followed = self.environment(body, outer, source)?;
			body.borrow_captures(own, [(followed, true)]);
		}
		self.share_writes(body, outer, own, writes)
	}

	fn share_writes(
		&mut self,
		body: &mut Body<'tree>,
		outer: &Body<'tree>,
		local: LocalId,
		mut writes: Vec<Write>,
	) -> Option<()> {
		for write in &mut writes {
			write.source = self.environment(body, outer, write.source)?;
			write.detach(body, body, |local| body.capture_of(local));
		}
		body.access.captures.share(local, writes);
		Some(())
	}

	/// The name of an outer place in this body. One the source does not
	/// mention stays unread, so it adds no capture at run time.
	pub(crate) fn environment(
		&mut self,
		body: &mut Body<'tree>,
		outer: &Body<'tree>,
		source: LocalId,
	) -> Option<LocalId> {
		if let Some(&(_, id)) = outer.modules.iter().find(|(local, _)| *local == source) {
			return self.module_at(body, id);
		}
		let known = body.locals.iter().position(|state| {
			state.capture_from == Some(source) && (!state.is_snapshot || state.is_instance)
		});
		known.map(|position| LocalId(position as u32)).or_else(|| {
			capture(
				body,
				outer,
				source,
				"",
				outer.local(source)?.name_span,
				false,
			)
		})
	}

	/// The name in the source, also of a place that this code only gives to another function.
	pub(crate) fn written_name(&self, state: &LocalState) -> &'tree str {
		&self.tree.source[state.name_span.start..state.name_span.end]
	}
}

fn capture<'tree>(
	body: &mut Body<'tree>,
	outer: &Body<'tree>,
	source: LocalId,
	name: &'tree str,
	span: SourceSpan,
	is_snapshot: bool,
) -> Option<LocalId> {
	let state = outer.local(source)?;
	let is_snapshot = is_snapshot || state.is_instance;
	let local = body
		.declare(name, span, LocalKind::Parameter, state.value_type)
		.ok()?;
	let is_async = body.is_async;
	let inner = &mut body.locals[local.0 as usize];
	inner.capture_from = Some(source);
	inner.is_snapshot = is_snapshot;
	inner.from_field = state.from_field;
	inner.holds_snapshot = is_snapshot || state.holds_snapshot;
	inner.is_instance = state.is_instance;
	inner.is_given = !is_snapshot && outer.is_given(source);
	inner.in_component = !is_snapshot && outer.is_lasting(source);
	// The code reads the place again after each wait.
	inner.is_followed = is_async && inner.in_component;
	inner.kind = match state.kind {
		kind if kind.is_reactive() && !is_snapshot => kind,
		kind if kind.is_mutable() => LocalKind::Mutable,
		_ => inner.kind,
	};
	inner.direct_function = state.direct_function;
	inner.local_function = state.local_function.clone();
	if is_snapshot || outer.keeps(source) {
		adopt(body, outer, local, source);
	}
	Some(local)
}

/// The value of the capture cannot change before a call of the closure. All
/// that is known when the closure is created still holds in its body.
fn adopt(body: &mut Body, outer: &Body, capture: LocalId, source: LocalId) {
	body.access.captures.keep(capture);
	body.facts.adopt(capture, &outer.facts, source);
	for known in outer.observations.iter().filter(|o| o.root == source) {
		let span = body.locals[capture.0 as usize].name_span;
		if let Some(slot) = body.observe(capture, known.fields.clone(), known.declared, span) {
			body.facts.adopt(slot, &outer.facts, known.slot);
		}
	}
}
