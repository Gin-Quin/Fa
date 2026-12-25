use crate::{Block, LocalId, Statement};

pub(crate) enum Step<'program> {
	Statement(&'program Statement),
	Else(&'program Block),
	/// The start of the handler of a `do … catch`, which declares its error.
	Handler(LocalId),
	End,
}

impl Block {
	/// Every statement of the block and of the blocks inside it, in the order of the text.
	pub fn all_statements(&self) -> impl Iterator<Item = &Statement> {
		walk(self).filter_map(|step| match step {
			Step::Statement(statement) => Some(statement),
			_ => None,
		})
	}
}

/// Keep nesting on the heap even for programs supplied directly by a lowering.
pub(crate) fn walk(block: &Block) -> impl Iterator<Item = Step<'_>> {
	let mut pending = Vec::new();
	let mut statements = block.statements.iter();
	std::iter::from_fn(move || {
		let Some(statement) = statements.next() else {
			let (step, remaining) = pending.pop()?;
			statements = remaining;
			return Some(step);
		};
		match statement {
			Statement::If {
				then_block,
				else_block,
				..
			} => {
				pending.push((Step::End, statements.clone()));
				pending.push((Step::Else(else_block), else_block.statements.iter()));
				statements = then_block.statements.iter();
			}
			Statement::Loop { body, .. } => {
				pending.push((Step::End, statements.clone()));
				statements = body.statements.iter();
			}
			Statement::Catch {
				body,
				error,
				handler,
			} => {
				pending.push((Step::End, statements.clone()));
				pending.push((Step::Handler(*error), handler.statements.iter()));
				statements = body.statements.iter();
			}
			_ => {}
		}
		Some(Step::Statement(statement))
	})
}
