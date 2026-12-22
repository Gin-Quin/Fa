//! Reserve a local function's table at its declaration. Once this block
//! has been checked we know the required slots, so their closures can take
//! their copies at the original declaration, including inside a loop.

use std::rc::Rc;

use fa_parser::{Name, SourceSpan};

use super::{Argument, Callback, Context, Definition, Entry, Source, Template};
use crate::check::Checker;
use crate::checked::{ExpressionKind, LocalId, ObjectId, Statement, Type};
use crate::scopes::{Body, LocalKind};
use crate::syntax;
use crate::values::{Effects, Value};

impl<'tree> Checker<'tree> {
	pub(crate) fn generic_local(
		&mut self,
		body: &mut Body<'tree>,
		statement: usize,
		name: Name,
	) -> Option<(Statement, Effects)> {
		let formal = Template {
			name,
			owner: None,
			parameters: syntax::function_generics(self.tree, statement),
			definition: Definition::Function {
				statement,
				is_predicate: false,
			},
		};
		let id = self.types.callback_table();
		let context = Context::capture(self);
		self.generics.callbacks.insert(
			id,
			Callback {
				formal,
				context,
				source: Source::Local(Rc::new(body.clone())),
				entries: Vec::new(),
				reads: Vec::new(),
			},
		);
		let local = self.declare(body, name, LocalKind::Let, Some(Type::Object(id)))?;
		let value = Value::new(
			ExpressionKind::Object(Vec::new()),
			Type::Object(id),
			name.span(),
		);
		Some((
			Statement::Declare {
				local,
				value: value.expression,
			},
			Effects::NONE,
		))
	}

	pub(crate) fn finish_generic_locals(
		&mut self,
		body: &mut Body<'tree>,
		statements: &mut [Statement],
	) -> Option<()> {
		if self.generics.callbacks.is_empty() {
			return Some(());
		}
		for statement in statements {
			if let Statement::Declare { value, .. } = statement
				&& let Type::Object(id) = value.value_type
				&& let Some(callback) = self.generics.callbacks.get(&id)
				&& matches!(callback.source, Source::Local(_))
				&& let Definition::Function { statement, .. } = callback.formal.definition
			{
				*value = self.callback_argument(body, id, statement)?.expression;
			}
		}
		Some(())
	}

	pub(super) fn local_slot(
		&mut self,
		id: ObjectId,
		arguments: Vec<Argument>,
		statement: usize,
		scope: Rc<Body<'tree>>,
		context: Context,
		span: SourceSpan,
	) -> Option<(usize, Type)> {
		let mut scope = (*scope).clone();
		let mut declaration = None;
		let value = self.in_context(context, |checker| {
			let parameters = syntax::function_generics(checker.tree, statement);
			let slots = arguments
				.iter()
				.cloned()
				.map(|value| Some((value, span)))
				.collect();
			checker.bind_generic_arguments(parameters, slots, span)?;
			checker.with_declaration(&mut scope, statement, None, false, &mut declaration)
		})?;
		let ty = value.value_type();
		let position = self.types.callback_slot(id, ty);
		let callback = self.generics.callbacks.get_mut(&id)?;
		callback.entries.push(Entry {
			arguments,
			value: value.expression,
			declaration,
		});
		callback.reads.extend(
			scope
				.locals
				.iter()
				.enumerate()
				.filter_map(|(i, state)| state.is_read.then_some(LocalId(i as u32))),
		);
		Some((position, ty))
	}
}
