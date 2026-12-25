//! A closure reads names of the enclosing body through captures. While it
//! cannot escape, these captures still designate the places of that body.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{Integer, LocalId};
use crate::facts::Side;
use crate::intervals::Interval;
use crate::scopes::{Body, LocalKind};
use crate::syntax;

impl<'tree> Checker<'tree> {
	/// Resolve candidates in the enclosing lexical scope. Only reads in
	/// the checked body become captures, so shadowing does not copy a value.
	pub(super) fn enclose(
		&mut self,
		body: &mut Body<'tree>,
		outer: &Body<'tree>,
		root: usize,
		escapes: bool,
	) {
		let mut pending = vec![root];
		while let Some(index) = pending.pop() {
			let node = syntax::node(self.tree, index);
			if let Some(name) = syntax::identifier(self.tree, index) {
				let text = self.text(name);
				if body.lookup(text).is_some() {
					continue;
				}
				// The body reads a shared value itself, even when it is stored.
				let captured = outer.lookup(text).filter(|&local| {
					!outer.is_module(local) || outer.facts.references.contains(local)
				});
				if let Some(local) = captured {
					capture(body, outer, local, text, name.span(), escapes);
				} else if let Some(local) = self.connected_module(outer, text)
					&& outer.keeps(local)
					&& let Some(inner) = self.environment(body, outer, local)
				{
					adopt(body, outer, inner, local);
				}
			}
			pending.extend(node.children());
		}
	}

	/// Two captures can name one place, and a captured function can change
	/// another capture. Give the body the same knowledge as its environment.
	pub(super) fn share_environment(
		&mut self,
		body: &mut Body<'tree>,
		outer: &Body<'tree>,
	) -> Option<()> {
		let mut position = 0;
		while let Some(state) = body.locals.get(position) {
			let local = LocalId(position as u32);
			position += 1;
			let Some(source) = state.capture_from else {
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
			let mut writes = outer.access.captures.changes(source);
			for write in &mut writes {
				write.source = self.environment(body, outer, write.source)?;
				write.detach(body, |local| body.capture_of(local));
			}
			if !writes.is_empty() {
				body.access.captures.share(local, writes);
			}
			for &source in outer.borrowed_captures.get(&source).into_iter().flatten() {
				let shared = self.environment(body, outer, source)?;
				body.borrowed_captures
					.entry(local)
					.or_default()
					.push(shared);
			}
			self.share_code(body, outer, (local, source))?;
		}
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
			let name = self.globals.name_of(id)?;
			return self.module_local(body, name);
		}
		let known = body
			.locals
			.iter()
			.position(|state| state.capture_from == Some(source));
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
}

fn capture<'tree>(
	body: &mut Body<'tree>,
	outer: &Body<'tree>,
	source: LocalId,
	name: &'tree str,
	span: SourceSpan,
	escapes: bool,
) -> Option<LocalId> {
	let state = outer.local(source)?;
	let local = body
		.declare(name, span, LocalKind::Parameter, Some(state.value_type?))
		.ok()?;
	let inner = &mut body.locals[local.0 as usize];
	inner.capture_from = Some(source);
	if state.kind == LocalKind::Mutable {
		inner.kind = LocalKind::Mutable;
	}
	inner.direct_function = state.direct_function;
	inner.local_function = state.local_function.clone();
	// An escaping closure owns snapshots of all its captures.
	if escapes || outer.keeps(source) {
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
