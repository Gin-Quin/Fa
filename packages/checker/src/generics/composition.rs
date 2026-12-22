//! An unannotated named composition inherits the first step's generic
//! parameters. Resolve this after imports, before reading any signatures.
//! A concrete chain gets an ordinary forwarding declaration.

use std::collections::HashMap;

use fa_parser::Name;

use super::{Argument, Declaration, Definition, Instance, Template};
use crate::check::Checker;
use crate::checked::FunctionId;
use crate::syntax::{self, View};

#[derive(Clone, Copy)]
pub(super) struct Candidate {
	name: Name,
	statement: usize,
	scope: usize,
	first: usize,
}

#[derive(Clone, Copy)]
pub(super) struct Composition<'tree> {
	statement: usize,
	first: Template<'tree>,
}

impl<'tree> Checker<'tree> {
	pub(crate) fn defer_composition(&mut self, name: Name, statement: usize) -> bool {
		let Some((None, expression)) = syntax::function_expression(self.tree, statement) else {
			return false;
		};
		let View::Compose([first, ..]) = syntax::view(self.tree, expression) else {
			return false;
		};
		if !matches!(
			syntax::view(self.tree, *first),
			View::Name(_) | View::Access(_)
		) {
			return false;
		}
		self.generics.chains.push(Candidate {
			name,
			statement,
			scope: self.modules.current,
			first: *first,
		});
		true
	}

	pub(crate) fn declare_compositions(&mut self) {
		let chains = std::mem::take(&mut self.generics.chains);
		let mut following: HashMap<Name, Vec<Candidate>> = HashMap::new();
		let mut ready = Vec::new();
		for chain in &chains {
			let Some(first) =
				self.in_scope(chain.scope, |c| c.referenced_declaration(None, chain.first))
			else {
				continue;
			};
			if let Some(template) = self.template_named(first)
				&& template.is_function()
				&& !template.parameters.is_empty()
			{
				ready.push(template);
			}
			following.entry(first).or_default().push(*chain);
		}
		while let Some(first) = ready.pop() {
			let Some(chains) = following.remove(&first.name) else {
				continue;
			};
			for Candidate {
				name,
				scope,
				statement,
				..
			} in chains
			{
				// Bind constraints and defaults where the first step declares
				// them. The composed expression has its own declaration scope.
				let template = Template { name, ..first };
				self.generics
					.templates
					.insert((name, None, scope), template);
				self.generics
					.compositions
					.insert(name, Composition { first, statement });
				self.generics.pending.push(template);
				ready.push(template);
			}
		}
		for chain in chains {
			if !self.generics.compositions.contains_key(&chain.name) {
				self.in_scope(chain.scope, |c| {
					c.reserve_function(chain.name, false, chain.statement, None)
				});
			}
		}
	}

	pub(crate) fn composed_first(&self, function: usize) -> Option<FunctionId> {
		self.generics.first_steps.get(&function).copied()
	}

	pub(super) fn instantiate_chain(
		&mut self,
		chain: Composition<'tree>,
		key: (Declaration, Vec<Argument>),
	) -> Option<Instance> {
		let Instance::Function(first) = self.specialize(chain.first, key.1.clone())? else {
			return None;
		};
		let (name, _, _) = key.0;
		Some(self.in_declaration(name, |checker| {
			let template = Template {
				scope: checker.modules.current,
				name,
				owner: None,
				parameters: chain.first.parameters,
				definition: Definition::Function {
					statement: chain.statement,
					is_predicate: false,
				},
			};
			checker
				.generics
				.first_steps
				.insert(checker.functions.len(), FunctionId(first as u32));
			checker.instantiate(template, key)
		}))
	}
}
