//! Commit each deletion before the next predicate. On a throw the
//! unvisited items and the item at which it failed are still present.

use fa_parser::SourceSpan;

use crate::array_methods::Change;
use crate::check::Checker;
use crate::checked::{
	ArithmeticOperator, Block, Builtin, Callee, ExpressionKind, Statement, TableKind, Type,
};
use crate::codes;
use crate::iteration::place_root;
use crate::scopes::{Body, LocalKind};
use crate::values::{Effects, Value, Wants};

use super::Inputs;

impl<'tree> Checker<'tree> {
	pub fn delete_where(
		&mut self,
		body: &mut Body<'tree>,
		mut collection: Value,
		mark: usize,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let ty = collection.value_type();
		if let Type::Table(id) = ty
			&& matches!(id.kind, TableKind::GrowingMap | TableKind::GrowingSet)
		{
			self.error(
				codes::GROWING_CHANGE,
				"A growing collection cannot remove entries",
				span,
			);
			return None;
		}
		self.argument_count("deleteWhere", span, arguments, ["callback"].into_iter())?;
		let Some(root) = place_root(&collection.expression).filter(|local| {
			body.local(*local)
				.is_some_and(|state| state.kind == LocalKind::Mutable)
		}) else {
			self.error(
				codes::MUTABLE_RECEIVER,
				"deleteWhere needs a mutable receiver",
				collection.span(),
			);
			return None;
		};
		let mut statements = Vec::new();
		let path = self.writable_path(body, &mut collection.expression, &mut statements)?;
		let inputs = Inputs::new(self, ty);
		let parameters = match inputs {
			Inputs::Array(item, _) | Inputs::Set(item) => vec![item],
			Inputs::Map(key, value) => vec![key, value],
		};
		let predicate = self.callback(body, arguments[0], parameters, Some(Type::Boolean))?;
		let effects = collection.effects.then(predicate.effects);
		if !effects.completes {
			statements.push(Statement::Expression(predicate.expression));
			return Some(Value::stopped(statements, effects, span));
		}
		self.check_alias(
			body,
			&collection.expression,
			&predicate.expression,
			"deleteWhere",
		)?;
		if body.invalidated(mark, root, &path, true) {
			self.error(
				codes::CONFLICTING_CHANGE,
				"An argument changes the receiving collection",
				span,
			);
			return None;
		}
		self.collection_write(body, root, &path, ty, span)?;
		let Type::Function(id) = predicate.value_type() else {
			unreachable!("predicate")
		};
		let signature = self.types.function(id);
		let count = signature.parameters.len();
		if signature.errors != Type::Never {
			self.fails(body, signature.errors, Some("callback"), span)?;
		}
		let local = self.bind_argument(body, predicate.value_type(), predicate, &mut statements)?;
		let function = self.local_value(body, local, span)?;

		// The range captures the original length. Each deletion shifts the
		// next entry into the same position, so only retained items advance it.
		let integer = Type::Integer(self.integer());
		let zero = Value::integer(0.into(), integer, span);
		let element = self.types.collection_item(ty)?;
		let loop_value = self.fold_collection(
			body,
			collection.clone(),
			zero,
			|checker, body, local, index, _, position| {
				let item =
					Value::array_read(collection.clone(), None, index.clone(), element, span);
				let mut args = Vec::new();
				inputs.arguments(&mut args, item, position);
				let test = function.invoke_callback(args, count, Type::Boolean, span);
				let one = Value::integer(1.into(), integer, span);
				let next = checker.binary(
					body,
					ArithmeticOperator::Add,
					index.clone(),
					one,
					Wants::Type(integer),
				)?;
				let remove = match ty {
					Type::Table(_) => Value::new(
						ExpressionKind::Call {
							callee: Callee::Builtin(Builtin::TableTake),
							arguments: vec![collection.expression, index.expression],
						},
						element,
						span,
					),
					_ => Change::Delete.call(vec![collection, index], Type::Void, span),
				};
				let kind = ExpressionKind::If {
					condition: Box::new(test.expression),
					then_block: Block {
						statements: vec![Statement::Expression(remove.expression)],
						result: None,
					},
					else_block: Some(Block {
						statements: vec![Statement::Assign {
							local,
							path: Vec::new(),
							value: next.expression,
						}],
						result: None,
					}),
				};
				Some(Value::new(kind, Type::Void, span).into_block().block)
			},
		)?;
		statements.push(Statement::Expression(loop_value.expression));
		let block = Block {
			statements,
			result: None,
		};
		Some(
			Value::new(ExpressionKind::Do(block), Type::Void, span)
				.with(None, effects.then(Effects::effect(false, true))),
		)
	}
}
