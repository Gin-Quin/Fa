//! A named composition inherits its first step's generic parameters. A
//! partial application fixes some of them. Resolve both after imports and
//! before reading signatures, so references may point forward or across files.

use std::collections::HashMap;

use fa_parser::Name;

use super::{Argument, Context, Declaration, Definition, Instance, Slots, Template, Usage};
use crate::check::Checker;
use crate::checked::FunctionId;
use crate::scopes::{Body, ReturnRule};
use crate::syntax::{self, Parameter, View};
use crate::values::Wants;

#[derive(Clone, Copy)]
pub(super) struct Candidate {
	name: Name,
	statement: usize,
	scope: usize,
	first: usize,
}

#[derive(Clone)]
pub(super) struct Adapter<'tree> {
	statement: usize,
	first: Template<'tree>,
	pub(super) composed: bool,
	pub(super) bound: Vec<Name>,
	pub(super) fixed: Slots,
}

impl<'tree> Checker<'tree> {
	pub(crate) fn defer_adapter(&mut self, name: Name, statement: usize) -> bool {
		let Some((None, expression)) = syntax::function_expression(self.tree, statement) else {
			return false;
		};
		let first = match syntax::view(self.tree, expression) {
			View::Compose([first, ..]) => *first,
			View::Partial { function, .. } => function,
			_ => return false,
		};
		let target = syntax::application(self.tree, first).map_or(first, |(target, _)| target);
		if !matches!(
			syntax::view(self.tree, target),
			View::Name(_) | View::Access(_)
		) {
			return false;
		}
		self.generics.candidates.push(Candidate {
			name,
			statement,
			scope: self.modules.current,
			first,
		});
		true
	}

	pub(crate) fn declare_adapters(&mut self) {
		let candidates = std::mem::take(&mut self.generics.candidates);
		let mut following: HashMap<Name, Vec<Candidate>> = HashMap::new();
		let mut ready = Vec::new();
		for candidate in &candidates {
			let Some(first) = self.in_scope(candidate.scope, |c| {
				let first = syntax::application(c.tree, candidate.first)
					.map_or(candidate.first, |(target, _)| target);
				c.referenced_declaration(None, first)
			}) else {
				continue;
			};
			if let Some(template) = self.template_named(first)
				&& template.is_function()
				&& !template.parameters.is_empty()
			{
				ready.push(template);
			}
			following.entry(first).or_default().push(*candidate);
		}
		while let Some(first) = ready.pop() {
			let Some(followers) = following.remove(&first.name) else {
				continue;
			};
			for candidate in followers {
				let Candidate { name, scope, .. } = candidate;
				let Some(adapter) = self.in_scope(scope, |c| c.adapter(candidate, first)) else {
					continue;
				};
				// Bind constraints and defaults where the first step declares
				// them. The composed expression has its own declaration scope.
				let template = Template { name, ..first };
				self.generics
					.templates
					.insert((name, None, scope), template);
				self.generics.adapters.insert(name, adapter);
				self.generics.pending.push(template);
				ready.push(template);
			}
		}
		for candidate in candidates {
			if !self.generics.adapters.contains_key(&candidate.name) {
				self.in_scope(candidate.scope, |c| {
					c.reserve_function(candidate.name, false, candidate.statement, None, 0)
				});
			}
		}
	}

	fn adapter(&mut self, candidate: Candidate, first: Template<'tree>) -> Option<Adapter<'tree>> {
		let statement = candidate.statement;
		let (_, expression) = syntax::function_expression(self.tree, statement)?;
		let source = self.generics.adapters.get(&first.name);
		let mut adapter = Adapter {
			statement,
			first,
			composed: source.is_some_and(|s| s.composed),
			bound: source.map(|s| s.bound.clone()).unwrap_or_default(),
			fixed: source.map(|s| s.fixed.clone()).unwrap_or_default(),
		};
		let span = self.span(expression);
		if let Some((_, explicit)) = syntax::application(self.tree, candidate.first) {
			adapter.fixed = self.explicit_arguments(first, explicit, span)?;
			if adapter.fixed.iter().all(Option::is_some) {
				return None;
			}
			// A fixed constant belongs to the adapter's definition. Resolve
			// it now, while the caller still names that scope.
			let caller = Context::capture(self);
			self.in_scope(first.scope, |checker| {
				for (&parameter, slot) in first.parameters.iter().zip(&mut adapter.fixed) {
					let Some((argument, _)) = slot else { continue };
					let (name, bound, _) = syntax::generic_parameter(checker.tree, parameter)?;
					if let Argument::Supplied(node) = argument {
						*argument = checker.constant_argument(name, *node, bound, Some(&caller))?;
					}
					checker.generics.active.0.push((name, argument.clone()));
				}
				Some(())
			})?;
		}
		if let View::Partial { arguments, .. } = syntax::view(self.tree, expression) {
			let names = arguments
				.iter()
				.map(|&index| syntax::supplied_argument(self.tree, index).map(|(name, _)| name))
				.collect::<Option<Vec<_>>>()?;
			adapter.bound.extend(names);
			let body = Body::new(ReturnRule::FieldDefault);
			if adapter.fixed.is_empty() {
				adapter.fixed = self.fixed_slots(first);
			}
			self.infer_arguments(
				first,
				Usage::Call(&body, arguments, 0, Wants::Value),
				&mut adapter.fixed,
				span,
			)?;
			if adapter.fixed.iter().all(Option::is_some) {
				return None;
			}
		} else {
			adapter.composed = true;
		}
		Some(adapter)
	}

	pub(super) fn remaining_inputs(&self, parameters: &[usize], bound: &[Name]) -> Vec<usize> {
		parameters
			.iter()
			.copied()
			.filter(|&node| {
				!matches!(syntax::parameter(self.tree, node), Parameter::Typed { name, .. }
				if bound.iter().any(|&given| self.text(given) == self.text(name)))
			})
			.collect()
	}

	pub(super) fn fixed_slots(&self, template: Template) -> Slots {
		if let Some(adapter) = self.generics.adapters.get(&template.name)
			&& !adapter.fixed.is_empty()
		{
			return adapter.fixed.clone();
		}
		vec![None; template.parameters.len()]
	}

	pub(super) fn visible_parameters(&self, template: Template) -> Vec<usize> {
		let fixed = self
			.generics
			.adapters
			.get(&template.name)
			.map_or(&[][..], |a| &a.fixed[..]);
		template
			.parameters
			.iter()
			.enumerate()
			.filter_map(|(i, &parameter)| {
				(!fixed.get(i).is_some_and(Option::is_some)).then_some(parameter)
			})
			.collect()
	}

	pub(crate) fn adapted_first(&self, function: usize) -> Option<FunctionId> {
		self.generics.first_steps.get(&function).copied()
	}

	pub(super) fn instantiate_adapter(
		&mut self,
		adapter: Adapter<'tree>,
		key: (Declaration, Vec<Argument>),
	) -> Option<Instance> {
		let Instance::Function(first) = self.specialize(adapter.first, key.1.clone())? else {
			return None;
		};
		let (name, _, _) = key.0;
		Some(self.in_declaration(name, |checker| {
			let template = Template {
				scope: checker.modules.current,
				name,
				owner: None,
				parameters: adapter.first.parameters,
				definition: Definition::Function {
					statement: adapter.statement,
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
