//! A closure reads names of the enclosing body through captures. While it
//! cannot escape, these captures still designate the places of that body.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::LocalId;
use crate::scopes::{Body, LocalKind};
use crate::syntax;

impl<'tree> Checker<'tree> {
	/// Resolve candidates in the enclosing lexical scope. Only reads in
	/// the checked body become captures, so shadowing does not copy a value.
	pub(super) fn enclose(&self, body: &mut Body<'tree>, outer: &Body<'tree>, root: usize) {
		let mut pending = vec![root];
		let mut captures = Vec::new();
		while let Some(index) = pending.pop() {
			let node = syntax::node(self.tree, index);
			if let Some(name) = syntax::identifier(self.tree, index) {
				let text = self.text(name);
				if body.lookup(text).is_none()
					&& let Some(local) = outer.lookup(text)
					// The body reads a shared value itself, even when it is stored.
					&& (!outer.is_module(local) || outer.facts.references.contains(local))
					&& let Some(inner) = capture(body, outer, local, text, name.span())
				{
					captures.push((inner, local));
				}
			}
			pending.extend(node.children());
		}
		self.inherit_facts(body, outer, &captures);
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
				reference.share(body, local, root);
				if let Some(&view) = outer.access.views.get(&source) {
					body.access.views.insert(local, view);
				}
			}
			for mut write in outer.access.captures.changes(source) {
				write.source = self.environment(body, outer, write.source)?;
				body.access.captures.share(local, write);
			}
			for &source in outer.borrowed_captures.get(&source).into_iter().flatten() {
				let shared = self.environment(body, outer, source)?;
				body.borrowed_captures
					.entry(local)
					.or_default()
					.push(shared);
			}
		}
		Some(())
	}

	/// The name of an outer place in this body. One the source does not
	/// mention stays unread, so it adds no capture at run time.
	fn environment(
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
		known
			.map(|position| LocalId(position as u32))
			.or_else(|| capture(body, outer, source, "", outer.local(source)?.name_span))
	}
}

fn capture<'tree>(
	body: &mut Body<'tree>,
	outer: &Body<'tree>,
	source: LocalId,
	name: &'tree str,
	span: SourceSpan,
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
	Some(local)
}
