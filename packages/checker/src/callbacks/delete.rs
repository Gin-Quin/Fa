//! Commit each deletion before the next predicate. On a throw the
//! unvisited items and the item at which it failed are still present.

use fa_parser::SourceSpan;

use crate::array_methods::Change;
use crate::check::Checker;
use crate::checked::{
	ArithmeticOperator, Block, Builtin, Callee, ExpressionKind, Statement, TableKind, Type,
};
use crate::codes;
use crate::scopes::Body;
use crate::values::{Effects, Value, Wants};

use super::{CallbackUse, Inputs};

impl<'tree> Checker<'tree> {
	pub fn delete_where(
		&mut self,
		body: &mut Body<'tree>,
		mut collection: Value,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let ty = collection.value_type();
		let only_grows = match ty {
			Type::Table(id) => matches!(id.kind, TableKind::GrowingMap | TableKind::GrowingSet),
			Type::Array(id) => id.only_grows(),
			_ => false,
		};
		if only_grows {
			self.error(
				codes::GROWING_CHANGE,
				"A growing collection cannot remove entries",
				span,
			);
			return None;
		}
		let argument = self.single_argument("deleteWhere", span, arguments, "callback")?;
		let mut statements = Vec::new();
		let root = self.mutable_receiver(body, &mut collection, "deleteWhere", &mut statements)?;
		let path = self.writable_path(body, &mut collection.expression, &mut statements)?;
		let inputs = Inputs::new(self, ty);
		let parameters = match inputs {
			Inputs::Array(item, _) | Inputs::Set(item) => vec![item],
			Inputs::Map(key, value) => vec![key, value],
		};
		let usage = CallbackUse {
			elements: Some((&collection, 0)),
			..CallbackUse::borrowing(parameters, Some(Type::Boolean))
		};
		let predicate = self.callback(body, Some(&collection), argument, usage)?;
		let effects = collection.effects.then(predicate.effects);
		if !effects.completes {
			statements.push(Statement::Expression(predicate.expression));
			return Some(Value::stopped(statements, effects, span));
		}
		self.collection_write(body, root, &path, ty, span)?;
		self.exclusive_receiver(body, &collection, &predicate)?;
		let linked = self.linked_by(body, (root, &path), (ty, span))?;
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
		// next entry into the same position, so only retained items advance it. The slots of a
		// pool stay where they are.
		let integer = Type::Integer(self.integer());
		let zero = Value::integer(0.into(), integer, span);
		let element = self.types.collection_item(ty)?;
		let loop_value = self.fold_collection(
			body,
			collection.clone(),
			zero,
			|checker, body, local, kept, _, position| {
				let is_pool = ty.is_pool();
				let index = if is_pool { position.clone() } else { kept };
				let item =
					Value::array_read(collection.clone(), None, index.clone(), element, span);
				let mut args = Vec::new();
				inputs.arguments(&mut args, item, position);
				let args = checker.with_slots(&function, args);
				let test = function.invoke_callback(args, count, Type::Boolean, span);
				let one = Value::integer(1.into(), integer, span);
				let next = checker.binary(
					body,
					ArithmeticOperator::Add,
					index.clone(),
					one,
					Wants::Type(integer),
				)?;
				let mut leaving = Vec::new();
				checker.end_links(body, &linked, &index, &mut leaving)?;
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
				leaving.push(Statement::Expression(remove.expression));
				let kind = ExpressionKind::If {
					condition: Box::new(test.expression),
					then_block: Block {
						statements: leaving,
						result: None,
					},
					else_block: (!is_pool).then(|| Block {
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
			Value::new(ExpressionKind::Sequence(block), Type::Void, span)
				.with(None, effects.then(Effects::effect(false, true))),
		)
	}
}
