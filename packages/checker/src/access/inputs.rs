//! A conditional in a borrowing position creates a temporary value.
//! It may select a freshly constructed resource, but it may not silently
//! take an existing resource from a place to create that temporary.

use crate::check::Checker;
use crate::checked::{
	Block, Callee, Category, Expression, ExpressionKind, LocalId, Statement, Type, Visit,
};
use crate::codes;
use crate::iteration::place_root;
use crate::scopes::Body;
use crate::values::Value;

impl Checker<'_> {
	/// A result built for this call and an explicit copy have their own
	/// storage. A literal or a place selected by a conditional would lose
	/// the change. Every arm that produces a value must pass the same test.
	pub(crate) fn fresh_input(&self, body: &Body, expr: &Expression) -> bool {
		let fresh = |result: &Expression| {
			result.value_type == Type::Never || self.fresh_input(body, result)
		};
		let branch = |block: &Block| block.result.as_deref().is_none_or(fresh);
		match &expr.kind {
			ExpressionKind::Copy(_)
			| ExpressionKind::Call {
				callee: Callee::Function(_),
				..
			}
			| ExpressionKind::IndirectCall { .. } => true,
			ExpressionKind::Field { object, field } => {
				fresh(object)
					&& self
						.mutable_path(&[crate::checked::PathStep::Field(object.value_type, *field)])
			}
			ExpressionKind::Index { array, .. }
				if matches!(array.value_type, Type::Array(_))
					|| matches!(array.value_type, Type::Table(id) if id.is_map()) =>
			{
				fresh(array)
			}
			ExpressionKind::If {
				then_block,
				else_block,
				..
			} => branch(then_block) && else_block.as_ref().is_none_or(branch),
			ExpressionKind::Catch { body, handler, .. } => branch(body) && branch(handler),
			ExpressionKind::Fallback { left, right } => fresh(left) && fresh(right),
			ExpressionKind::ObjectAlternative(_, value) => fresh(value),
			ExpressionKind::Do(block) | ExpressionKind::Sequence(block) => branch(block),
			ExpressionKind::Loop { body } => !body.any(
				&mut |visit| matches!(visit, Visit::Statement(Statement::Break(Some(value))) if !fresh(value)),
			),
			ExpressionKind::Local(id) => body.local(*id).is_some_and(|s| {
				s.name.is_empty()
					&& s.item_of.is_none()
					&& !s.is_module_value
					&& !s.is_provider
					&& s.capture_from.is_none()
					&& !body.modules.iter().any(|(slot, _)| slot == id)
			}),
			_ => false,
		}
	}

	fn check_borrowed_input(&mut self, body: &Body, value: &Value) {
		let expr = &value.expression;
		if self.selects_resource(body, expr) {
			self.error(
				codes::UNIQUE_COPY,
				"This expression would copy a resource for a borrow. Borrow its place directly or create a fresh value in each branch",
				expr.span,
			);
		}
	}

	/// A branch can give a resource of which the borrow only sees some fields.
	/// Its owner is declared around the conditional, to live as long as the borrow.
	pub(crate) fn borrow_input(
		&mut self,
		body: &mut Body,
		value: &mut Value,
	) -> Option<Vec<LocalId>> {
		self.check_borrowed_input(body, value);
		let mut owners = Vec::new();
		self.keep_owners(body, &mut value.expression, &mut owners)?;
		if !owners.is_empty() {
			let statements = owners.iter().copied().map(Statement::Reserve).collect();
			enclose(&mut value.expression, statements);
		}
		Some(owners)
	}

	fn keep_owners(
		&self,
		body: &mut Body,
		expr: &mut Expression,
		owners: &mut Vec<LocalId>,
	) -> Option<()> {
		// Any other result takes the data it shows from its owner.
		if self.types.ownership(expr.value_type) != Category::Ordinary {
			return Some(());
		}
		let results = match &mut expr.kind {
			ExpressionKind::If {
				then_block,
				else_block,
				..
			} => [
				then_block.result.as_deref_mut(),
				else_block.as_mut().and_then(|b| b.result.as_deref_mut()),
			],
			ExpressionKind::Catch { body, handler, .. } => {
				[body.result.as_deref_mut(), handler.result.as_deref_mut()]
			}
			ExpressionKind::Fallback { left, right } => [Some(&mut **left), Some(&mut **right)],
			ExpressionKind::Do(block) | ExpressionKind::Sequence(block) => {
				[block.result.as_deref_mut(), None]
			}
			_ => return Some(()),
		};
		for result in results.into_iter().flatten() {
			if self.types.ownership(result.value_type) == Category::Unique {
				keep_owner(body, result, owners)?;
			} else {
				self.keep_owners(body, result, owners)?;
			}
		}
		Some(())
	}

	fn selects_resource(&self, body: &Body, expr: &Expression) -> bool {
		let selected = |result: &Expression| {
			if let Some(root) = place_root(result) {
				// For example, the lowering of `pop` produces a temporary
				// containing a fresh value, not a borrow of the collection.
				body.local(root)
					.is_some_and(|s| !s.name.is_empty() || s.item_of.is_some())
					&& self.types.ownership(result.value_type) == Category::Unique
			} else {
				self.selects_resource(body, result)
			}
		};
		let branch = |block: &Block| block.result.as_deref().is_some_and(selected);
		match &expr.kind {
			ExpressionKind::If {
				then_block,
				else_block,
				..
			} => branch(then_block) || else_block.as_ref().is_some_and(branch),
			ExpressionKind::Catch { body, handler, .. } => branch(body) || branch(handler),
			ExpressionKind::Fallback { left, right } => selected(left) || selected(right),
			ExpressionKind::Do(block) | ExpressionKind::Sequence(block) => branch(block),
			ExpressionKind::Loop { body } => body.any(&mut |visit| {
				matches!(visit, Visit::Statement(Statement::Break(Some(value))) if selected(value))
			}),
			_ => false,
		}
	}
}

/// Assigns the complete value behind a selected field to a new owner.
fn keep_owner(body: &mut Body, expr: &mut Expression, owners: &mut Vec<LocalId>) -> Option<()> {
	match &mut expr.kind {
		ExpressionKind::Field { object: source, .. }
		| ExpressionKind::SharedField { object: source, .. } => {
			return keep_owner(body, source, owners);
		}
		ExpressionKind::Sequence(block) => {
			return match &mut block.result {
				Some(result) => keep_owner(body, result, owners),
				None => Some(()),
			};
		}
		// A selected item leaves its collection, a name already has its owner.
		ExpressionKind::Index { .. } | ExpressionKind::Local(_) => return Some(()),
		_ => {}
	}
	let owner = body.temporary(expr.span, expr.value_type)?;
	let name = Expression {
		kind: ExpressionKind::Local(owner),
		..*expr
	};
	let assign = Statement::Assign {
		local: owner,
		path: Vec::new(),
		value: std::mem::replace(expr, name),
	};
	enclose(expr, vec![assign]);
	owners.push(owner);
	Some(())
}

fn enclose(expr: &mut Expression, statements: Vec<Statement>) {
	let kind = std::mem::replace(&mut expr.kind, ExpressionKind::None);
	let result = Some(Box::new(Expression { kind, ..*expr }));
	expr.kind = ExpressionKind::Sequence(Block { statements, result });
}
