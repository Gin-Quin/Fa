//! What a function names in its program. A build moves these names when the function joins
//! another program.

use std::collections::{HashMap, HashSet};

use super::{
	Block, Call, Callee, Foreign, Function, FunctionId, Layouts, ModuleId, Outside, Passing, Start,
	Statement, Type, Value,
};

/// A function or a value of a module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reference<Function = FunctionId, Module = ModuleId> {
	Function(Function),
	Module(Module),
}

macro_rules! references {
	($statement:expr) => {
		match $statement {
			Statement::Expose { module, .. } => [Some(Reference::Module(module)), None],
			Statement::Defer { destructor, .. }
			| Statement::DeferChild { destructor, .. }
			| Statement::Finalize { destructor, .. }
			| Statement::Drop {
				destructor: Some(destructor),
				..
			} => [Some(Reference::Function(destructor)), None],
			Statement::Declare {
				value: Some(value), ..
			}
			| Statement::Assign { value, .. } => match value {
				Value::Module(module) => [Some(Reference::Module(module)), None],
				Value::Closure(function, _)
				| Value::Call(Call {
					callee: Callee::Function(function),
					..
				}) => [Some(Reference::Function(function)), None],
				Value::Start(start) => references!(start: start),
				_ => [None, None],
			},
			Statement::Call(Call {
				callee: Callee::Function(function),
				..
			}) => [Some(Reference::Function(function)), None],
			Statement::Start(start) => references!(start: start),
			_ => [None, None],
		}
	};
	(start: $start:ident) => {{
		let Start {
			function,
			destructor,
			..
		} = $start;
		let destructor = destructor.into_iter().next();
		[
			Some(Reference::Function(function)),
			destructor.map(Reference::Function),
		]
	}};
}

impl Statement {
	/// What the statement names, without the blocks inside it.
	pub fn references(&self) -> impl Iterator<Item = Reference> + use<> {
		let named = references!(self).map(|named| {
			named.map(|reference| match reference {
				Reference::Function(function) => Reference::Function(*function),
				Reference::Module(module) => Reference::Module(*module),
			})
		});
		named.into_iter().flatten()
	}

	fn references_mut(
		&mut self,
	) -> impl Iterator<Item = Reference<&mut FunctionId, &mut ModuleId>> {
		references!(self).into_iter().flatten()
	}
}

impl Block {
	fn each_reference(
		&mut self,
		visit: &mut impl FnMut(Reference<&mut FunctionId, &mut ModuleId>),
	) {
		for statement in &mut self.statements {
			statement.references_mut().for_each(&mut *visit);
			match statement {
				Statement::If {
					then_block: first,
					else_block: second,
					..
				}
				| Statement::Catch {
					body: first,
					handler: second,
					..
				} => {
					first.each_reference(visit);
					second.each_reference(visit);
				}
				Statement::Loop { body, .. } => body.each_reference(visit),
				_ => {}
			}
		}
	}
}

impl Function {
	/// Whether its code starts a task that can end after every handle: one that no handle holds, or
	/// an action, which its worker always finishes.
	pub fn detaches(&self) -> bool {
		let mut statements = self.body.all_statements();
		statements.any(|statement| {
			matches!(statement, Statement::Start(_))
				|| statement.start().is_some_and(|start| start.is_action)
		})
	}

	pub fn references(&self) -> impl Iterator<Item = Reference> {
		let callbacks = self.foreign().into_iter().flat_map(Foreign::callbacks);
		let written = self.body.all_statements().flat_map(Statement::references);
		callbacks.map(Reference::Function).chain(written)
	}

	/// Replaces what the function names, in the order of [`Function::references`].
	pub fn relocate(&mut self, references: &[Reference]) {
		let mut references = references.iter();
		let mut replace = |old: Reference<&mut _, &mut _>| match (old, references.next()) {
			(Reference::Function(old), Some(Reference::Function(new))) => *old = *new,
			(Reference::Module(old), Some(Reference::Module(new))) => *old = *new,
			_ => unreachable!("one reference of the same kind for each"),
		};
		if let Some(Outside::Foreign(foreign)) = &mut self.outside {
			for passing in &mut foreign.arguments {
				if let Passing::Code(callback) = passing {
					replace(Reference::Function(callback));
				}
			}
		}
		self.body.each_reference(&mut replace);
	}

	/// The types that the function writes. Those of its places are inside them.
	fn types(&self) -> impl Iterator<Item = &Type> {
		let locals = self.locals.iter().map(|local| &local.value_type);
		locals.chain([&self.result]).chain(&self.errors)
	}
}

impl Layouts {
	/// The layouts that a program needs, among those of several tables.
	pub fn needed<'a>(
		tables: &[&Self],
		functions: impl Iterator<Item = &'a Function>,
		modules: &'a [Type],
	) -> Self {
		if tables.iter().all(|table| table.definitions().len() == 0) {
			return Self::default();
		}
		let mut pending = Vec::new();
		let mut read = HashSet::new();
		let mut is_new = |ty: &Type| ty.address().is_none_or(|address| read.insert(address));
		let types = functions.flat_map(Function::types).chain(modules);
		let types = types.filter(|ty| is_new(ty));
		types.for_each(|ty| ty.each_layout(&mut |key| pending.push(key)));
		let mut needed = HashMap::new();
		while let Some(key) = pending.pop() {
			if needed.contains_key(&key) {
				continue;
			}
			let definition = tables.iter().find_map(|table| table.definition(key));
			let definition = definition.expect("a layout of one of the tables");
			definition.each_layout(&mut |key| pending.push(key));
			needed.insert(key, definition.clone());
		}
		Self::new(needed.into_iter().collect())
	}
}
