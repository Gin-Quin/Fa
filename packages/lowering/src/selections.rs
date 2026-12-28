//! A reference result crosses control-flow joins as a relative selection.
//! The caller resolves the selection against the already bound argument.

use fa_checker::checked::{self, Expression, ExpressionKind, Type};
use fa_ir::{LocalId, Operand, Ownership, Place, Selected, Statement, Value};

use super::{Builder, Destination, Projection};

impl Builder<'_> {
	fn selection_owner(
		&self,
		dependency: &checked::Dependent,
		parameter: impl FnOnce(usize) -> Place,
	) -> Place {
		let mut owner = match dependency.owner {
			checked::Owner::Parameter(i) => parameter(i),
			checked::Owner::Module(id) => {
				let local = self
					.modules
					.iter()
					.find(|(_, init)| *init == id)
					.expect("bound module owner")
					.0;
				self.bindings[&local].clone()
			}
		};
		for &(ty, index) in &dependency.fields {
			self.select(&mut owner, ty, index);
		}
		owner
	}

	pub(super) fn dependent_argument(
		&mut self,
		dependency: &checked::Dependent,
		operands: &[Operand],
		argument: &Expression,
	) -> Operand {
		let value = if matches!(argument.kind, ExpressionKind::None) {
			Value::Select(None)
		} else {
			let owner = self.selection_owner(dependency, |i| {
				operands[i].place().expect("checked owner").clone()
			});
			let (place, guard) = self.reference(argument);
			Value::Select(Some(Box::new(Selected {
				owner,
				place,
				guard,
			})))
		};
		let local = self.selection_local(dependency.input(), Some(value));
		Operand::Place(local.into())
	}

	pub(super) fn resolve_parameters(&mut self, count: usize) {
		for (i, source) in self.source[..count].iter().enumerate() {
			if let Some(dependent) = &source.dependent {
				let parameter =
					|position| self.bindings[&checked::LocalId(position as u32)].clone();
				let owner = self.selection_owner(dependent, parameter);
				let selection = Operand::Place(parameter(i));
				let local = self.local(Destination::Temporary, source.value_type);
				self.locals[local.index()].ownership = Ownership::Borrowed;
				self.emit(Statement::Resolve {
					local,
					owner,
					selection,
					rebind: false,
				});
				self.bindings
					.insert(checked::LocalId(i as u32), local.into());
			}
		}
	}

	pub(super) fn selection_local(
		&mut self,
		selection: checked::Selection,
		value: Option<Value>,
	) -> LocalId {
		let local = self.local(Destination::Temporary, Type::None);
		self.locals[local.index()].value_type = self.selection_type(selection);
		self.emit(Statement::Declare { local, value });
		local
	}

	/// All reachable exits have already been checked against the same
	/// owner. Each arm evaluates only its own indices and lookup guards.
	pub(super) fn select_result(&mut self, expression: &Expression, result: LocalId) {
		let value = match &expression.kind {
			ExpressionKind::If {
				condition,
				then_block,
				else_block,
			} => {
				let test = self.operand(condition);
				self.conditional(test, then_block, else_block.as_ref(), Some(result));
				return;
			}
			ExpressionKind::Catch {
				body,
				error,
				handler,
			} => {
				self.catch(body, *error, handler, Some(result));
				return;
			}
			ExpressionKind::Loop { body } => {
				self.repetition(None, body, Some(result));
				return;
			}
			ExpressionKind::Do(block) | ExpressionKind::Sequence(block) => {
				self.statements(block, Some(Destination::Assign(result.into())));
				return;
			}
			ExpressionKind::None => Value::Select(None),
			_ => {
				let returned = self.returned.expect("reference result");
				let owner = self.project(&returned.owner, Projection::Place);
				let (place, guard) = self.reference(expression);
				Value::Select(Some(Box::new(Selected {
					owner,
					place,
					guard,
				})))
			}
		};
		self.emit(Statement::Assign {
			place: result.into(),
			value,
		});
	}

	/// Fixed projections need only saved indices. A changing projection uses
	/// the same relative path representation as a returned reference.
	pub(super) fn project_reference(
		&mut self,
		alias: checked::LocalId,
		value: &Expression,
		rebind: bool,
	) -> bool {
		let source = &self.source[alias.0 as usize];
		let Some(selection) = source.projection.as_deref().copied() else {
			return false;
		};
		let (place, guard) = self.reference(value);
		let owner = self.binding(source.item_of.expect("reference owner"));
		let selected = Value::Select(Some(Box::new(Selected {
			owner: owner.clone(),
			place,
			guard,
		})));
		let key = self.selection_local(selection, Some(selected));
		let local = if rebind {
			self.binding(alias).local
		} else {
			let name = self.named(alias);
			let local = self.local(name, source.value_type);
			self.locals[local.index()].ownership = Ownership::Borrowed;
			self.expose(alias, Some(key));
			local
		};
		self.emit(Statement::Resolve {
			local,
			owner,
			selection: Operand::Place(key.into()),
			rebind,
		});
		true
	}

	pub(super) fn returned_place(
		&mut self,
		array: &Expression,
		mut index: &Expression,
		selection: checked::Selection,
	) -> Place {
		while let ExpressionKind::Sequence(block) = &index.kind {
			self.leading_statements(block);
			index = block.result.as_ref().expect("call after argument bindings");
		}
		if let ExpressionKind::Await(call) = &index.kind {
			self.awaits = true;
			index = call;
		}
		let call = match &index.kind {
			ExpressionKind::Call { callee, arguments } => self.call(*callee, arguments),
			ExpressionKind::IndirectCall { callee, arguments } => {
				self.indirect_call(callee, arguments)
			}
			_ => unreachable!("a selection comes from a call"),
		};
		let key = self.selection_local(selection, Some(Value::Call(call)));
		let owner = self.project(array, Projection::Place);
		let local = self.local(Destination::Temporary, index.value_type);
		self.locals[local.index()].ownership = Ownership::Borrowed;
		self.emit(Statement::Resolve {
			local,
			owner,
			selection: Operand::Place(key.into()),
			rebind: false,
		});
		local.into()
	}
}
