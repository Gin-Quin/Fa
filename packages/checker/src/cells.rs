//! Shared values: `@Cell { … }` is a handle, whose copies all designate the same contents. The
//! design is in `design/threads.md`.
//!
//! Only the standard library declares them, and a program its workers (`tasks/actions.rs`). A
//! handle has no place for the rest of the checker, so nothing follows what the other handles
//! change. A method of the library opens the contents with a name:
//!
//! ```fa
//! mutable use state = @contents(self)
//! ```

use fa_parser::{Name, SourceSpan};

use crate::check::Checker;
use crate::checked::{Category, ExpressionKind, ObjectId, Statement, Type};
use crate::codes;
use crate::scopes::{Body, LocalKind};
use crate::syntax::{self, View};
use crate::values::{Effects, Value, Wants};

impl<'tree> Checker<'tree> {
	/// Reports a mark that only the standard library can write.
	pub(crate) fn library_mark(&mut self, name: &str, span: SourceSpan) -> Option<()> {
		if self.modules.is_library(self.modules.file()) {
			return Some(());
		}
		let message = format!("Only the standard library can write `{name}`");
		self.error(codes::MISPLACED_MARK, message, span);
		None
	}

	/// The type of a declaration `@Cell { … }` or `Worker { … }` with these fields.
	pub(crate) fn cell_type(&mut self, object: ObjectId, span: SourceSpan) -> Option<Type> {
		let cell = Type::Cell(object);
		if !self.types.is_worker(cell) {
			self.library_mark(syntax::CELL, span)?;
		}
		// The fields of an open type are not known: its end checks the cells that it holds.
		if !(self.types).contains_type([cell], |held| self.is_open(held)) {
			self.check_cells(cell, span)?;
		}
		Some(cell)
	}

	/// Refuses a type that holds a cell on a value with one owner.
	pub(crate) fn check_cells(&mut self, ty: Type, span: SourceSpan) -> Option<()> {
		let mut unique = None;
		self.types.contains_type([ty], |held| {
			if let Type::Cell(object) = held {
				let mut fields = self.types.fields(object).iter();
				unique =
					fields.find(|field| self.types.ownership(field.value_type) == Category::Unique);
			}
			unique.is_some()
		});
		let Some(unique) = unique else {
			return match self.types.is_worker(ty) {
				true => self.check_worker(ty, span),
				false => Some(()),
			};
		};
		let mut unique = unique.value_type;
		// The program doesn't know the arrays that the library declares around its type.
		while let Type::Array(id) = unique {
			unique = self.types.item_type(id);
		}
		let message = format!(
			"{} has one owner, so a shared value can't hold it",
			self.describe(unique)
		);
		self.error(codes::SHARED_RESOURCE, message, span);
		None
	}

	/// Why the contents of a shared value have no name outside its methods.
	pub(crate) fn closed_contents(&self, ty: Type) -> String {
		let reason = match self.types.is_worker(ty) {
			true => {
				"a worker: only its methods change its contents, and the others read its public `state` fields"
			}
			false => "shared: only its methods read and change its contents",
		};
		format!("{} is {reason}", self.describe(ty))
	}

	/// The argument of `@contents(…)`.
	pub(crate) fn opened(&self, source: usize) -> Option<usize> {
		match syntax::view(self.tree, source) {
			View::Call {
				callee,
				arguments: &[cell],
			} if let View::Name(name) = syntax::view(self.tree, callee) => {
				(self.text(name) == syntax::CONTENTS).then_some(cell)
			}
			_ => None,
		}
	}

	/// `mutable use state = @contents(cell)`: the name stands for the contents, as a local of its
	/// own would.
	pub(crate) fn open_cell(
		&mut self,
		body: &mut Body<'tree>,
		name: Name,
		cell: usize,
		mutable: bool,
	) -> Option<(Statement, Effects)> {
		let span = self.span(cell);
		self.library_mark(syntax::CONTENTS, span)?;
		let cell = self.value(body, cell, Wants::Value)?;
		let Type::Cell(object) = cell.value_type() else {
			let message = format!("{} is not shared", self.describe(cell.value_type()));
			self.error(codes::TYPE_MISMATCH, message, span);
			return None;
		};
		let kind = match mutable {
			true => LocalKind::Mutable,
			false => LocalKind::Let,
		};
		let ty = Type::Object(object);
		let local = self.declare(body, name, kind, Some(ty))?;
		body.locals[local.0 as usize].is_borrowed = true;
		let contents = Value::new(
			ExpressionKind::Contents {
				cell: Box::new(cell.expression),
				changes: mutable,
			},
			ty,
			span,
		);
		let value = contents.expression;
		Some((Statement::Borrow { local, value }, cell.effects))
	}
}

impl Value {
	/// A new handle, the first one on this object.
	pub(crate) fn shared(self, object: ObjectId, span: SourceSpan) -> Self {
		let effects = self.effects;
		let kind = ExpressionKind::Share(Box::new(self.expression));
		Self::new(kind, Type::Cell(object), span).with(None, effects)
	}
}
