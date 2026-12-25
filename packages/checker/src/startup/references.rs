//! Module references share the selection ABI of borrowed results. The
//! declaration evaluates its keys once. A reader imports both the selection
//! and the original module slot, even through a chain of namespace aliases.

use fa_parser::{Name, SourceSpan};

use super::{Initializer, State};
use crate::access::Code;
use crate::check::{Checker, checked_body};
use crate::checked::{Block, ExpressionKind, LocalId, Module, Returned, Selection, Statement};
use crate::codes;
use crate::references::ModuleReference;
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::syntax::{self, View};
use crate::values::Value;

impl<'tree> Checker<'tree> {
	pub(crate) fn read_module(
		&mut self,
		body: &mut Body<'tree>,
		name: Name,
		span: SourceSpan,
	) -> Option<Value> {
		let local = self.module_place(body, name, span)?;
		self.local_value(body, local, span)
	}

	/// A standalone reference is normally checked at its statement, where
	/// earlier assignments and index proofs are available. Do not lift it
	/// into an initializer for a use which is already forbidden.
	pub(crate) fn module_place(
		&mut self,
		body: &mut Body<'tree>,
		name: Name,
		span: SourceSpan,
	) -> Option<LocalId> {
		let value = self.globals.values.get(&name)?;
		if let State::Risky(code) = value.state {
			self.module_reference_error(code, span);
			return None;
		}
		if !matches!(
			body.return_rule,
			ReturnRule::TopLevel | ReturnRule::Initializer
		) && !value.required
			&& matches!(value.state, State::Pending)
			&& let View::Use {
				mutable, source, ..
			} = syntax::view(self.tree, value.index)
		{
			let indexed = self.in_declaration(name, |checker| {
				let View::Index { target, .. } = syntax::view(checker.tree, source) else {
					return false;
				};
				syntax::identifier(checker.tree, target)
					.and_then(|id| checker.modules.lookup(checker.text(id)))
					.and_then(|owner| checker.globals.values.get(&owner))
					.is_some_and(|v| v.kind == LocalKind::Mutable)
			});
			if mutable || indexed {
				self.module_reference_error(
					if mutable {
						codes::CAPTURED_MUTABLE_REFERENCE
					} else {
						codes::MODULE_REFERENCE
					},
					span,
				);
				return None;
			}
		}
		self.module_local(body, name)
	}

	pub(crate) fn module_reference_error(&mut self, code: &'static str, span: SourceSpan) {
		self.error(
			code,
			"This module reference may change before the function runs. Obtain it inside the function or pass it as an argument",
			span,
		);
	}

	pub(super) fn connect_reference(
		&mut self,
		body: &mut Body<'tree>,
		local: LocalId,
		name: Name,
	) -> Option<()> {
		if let Some(reference) = self.globals.references.get(&name).cloned() {
			let root = self.module_local(body, reference.owner)?;
			reference.install(body, local, root);
		}
		Some(())
	}

	pub(super) fn reference_initializers(
		&mut self,
		mut body: Body<'tree>,
		mut statements: Vec<Statement>,
		names: &[Name],
	) -> Option<Vec<Initializer>> {
		let first = *names.first()?;
		// In a pattern, only the first borrow evaluates the source. All
		// projections below it have fixed field names or literal indices.
		if names.len() > 1 {
			let source = statements.remove(0);
			let Statement::Borrow { local, .. } = source else {
				return None;
			};
			let init = self.selection_initializer(&body, vec![source], local, first)?;
			self.connect(&mut body, local, init);
		}
		let mut results = Vec::new();
		for &name in names {
			let local = body.lookup(self.text(name))?;
			self.share_reference(&body, local, name)?;
			results.push(self.selection_initializer(&body, statements.clone(), local, name)?);
		}
		Some(results)
	}

	/// Functions reach the place again from its owner.
	pub(super) fn share_reference(
		&mut self,
		body: &Body<'tree>,
		alias: LocalId,
		name: Name,
	) -> Option<Selection> {
		let state = body.local(alias)?;
		let root = state.item_of?;
		let owner = body.modules.iter().find(|(local, _)| *local == root)?.1;
		let reference = ModuleReference::new(body, alias, self.globals.name_of(owner))?;
		self.globals.values.get_mut(&name)?.kind = state.kind;
		self.globals.references.insert(name, reference);
		let owner = body.local(root)?.value_type?;
		body.facts.references.selection(alias, owner)
	}

	fn selection_initializer(
		&mut self,
		body: &Body<'tree>,
		statements: Vec<Statement>,
		local: LocalId,
		name: Name,
	) -> Option<Initializer> {
		let span = name.span();
		let slot = body.local(local)?;
		let ty = slot.value_type?;
		let root = slot.item_of?;
		let owner = body.local(root)?.value_type?;
		let selection = body.facts.references.selection(local, owner)?;
		let block = Block {
			statements,
			result: Some(Box::new(
				Value::new(ExpressionKind::Local(local), ty, span).expression,
			)),
		};
		let mut checked = checked_body(body.clone(), block)?;
		checked.returned = Some(Box::new(Returned {
			owner: Value::new(ExpressionKind::Local(root), owner, span).expression,
			selection,
		}));
		let id = self.generated_function("reference", span, 0, ty, checked);
		let module = Module {
			value_type: ty,
			initializer: Some(id),
			selection: Some(selection),
		};
		Some(Initializer {
			id: self.globals.store(name, module, Code::direct(id)),
			ty,
			interval: None,
		})
	}
}
