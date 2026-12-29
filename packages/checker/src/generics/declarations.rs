//! Validate operations in generic code even when no concrete caller exists.
//! This pass follows the ordinary checker with an opaque type per unbounded
//! parameter, or each alternative of a constraint. Its instances are private
//! to the pass. Only diagnostics can reach the finished program.

use fa_parser::{Name, SourceSpan};

use super::{Argument, Definition, Instance, Template};
use crate::check::Checker;
use crate::checked::{Category, Field, MAXIMUM_DEPTH, Type};
use crate::codes;
use crate::syntax::{self, View};

impl<'tree> Checker<'tree> {
	pub fn abstract_parameter(&self, ty: Type) -> Option<Name> {
		self.generics.abstract_parameters.get(&ty).copied()
	}

	pub fn unconstrained_operation(&mut self, ty: Type, operation: &str, span: SourceSpan) -> bool {
		let Some(name) = self.abstract_parameter(ty) else {
			return false;
		};
		self.error(
			codes::GENERIC_OPERATION,
			format!(
				"The type parameter `{}` needs a constraint allowing `{operation}`",
				self.text(name)
			),
			span,
		);
		true
	}

	/// A method may store a field or an argument of its generic owner, even
	/// when the application never calls that method. Give the ownership
	/// pass the concrete bodies for owners with non-ordinary bindings.
	/// Visit only owners in the source application. Specializing a method
	/// can itself mention an unbounded sequence of different owners.
	pub(crate) fn check_member_ownership(&mut self) {
		let mut owners: Vec<_> = self.generics.members.keys().copied().collect();
		owners.sort_unstable();
		for owner in owners {
			let bindings = &self.generics.bindings[&Instance::Type(owner)];
			if !bindings.0.iter().any(|(_, argument)| match argument {
				Argument::Type(ty) => self.types.ownership(*ty) != Category::Ordinary,
				_ => false,
			}) {
				continue;
			}
			for member in self.generics.members[&owner].clone() {
				if !member.is_function() {
					continue;
				}
				self.in_scope(member.scope, |checker| {
					checker.type_scope = member.owner;
					checker.activate_type(owner);
					checker.validate_template(member);
				});
			}
		}
	}

	/// The program and its startup order have been detached from this checker.
	/// Keep the exact type table from before the abstract instances are added.
	pub fn check_generic_bodies(&mut self) {
		if self.generics.pending.is_empty() && self.generics.callbacks.is_empty() {
			return;
		}
		let types = self.types.clone();
		self.check_callback_bodies();
		let mut next = 0;
		while let Some(&template) = self.generics.pending.get(next) {
			next += 1;
			if self.revision.knows(self.modules.file_of(template.scope))
				|| self.modules.derived_scope() == Some(template.scope)
			{
				continue;
			}
			self.in_scope(template.scope, |checker| {
				if let Some(owner) = template.owner {
					checker.type_scope = Some(owner);
					checker.activate_type(owner);
				}
				checker.validate_template(template)
			});
		}
		self.types = types;
	}

	/// The bodies of the generic functions that write everything a caller sees.
	pub(crate) fn closed_templates(&self) -> impl Iterator<Item = usize> {
		self.names.templates().filter_map(|template| {
			let Definition::Function {
				statement,
				is_predicate: false,
			} = template.definition
			else {
				return None;
			};
			let signature = syntax::specialized_signature(self.tree, statement)?;
			let is_block = matches!(syntax::view(self.tree, signature.body), View::Block(_));
			is_block.then_some(signature.body)
		})
	}

	fn validate_template(&mut self, template: Template<'tree>) -> Option<()> {
		// Even a type function whose result needs a concrete argument
		// must declare valid parameters and defaults.
		let outer = self.generics.active.clone();
		let fixed = self.fixed_slots(template);
		let choices = self.abstract_bindings_with(template.parameters, &fixed)?;
		if let Definition::Type { value } = template.definition
			&& !matches!(
				syntax::view(self.tree, value),
				View::Object(_) | View::NamedUnion { .. } | View::Enumeration(_)
			) {
			return Some(());
		}
		for bindings in choices {
			let mut key = bindings.0[outer.0.len()..]
				.iter()
				.map(|(_, value)| value.clone())
				.collect();
			self.generics.active = bindings;
			if let Definition::Function { statement, .. } = template.definition {
				self.abstract_callbacks(statement, &mut key)?;
			}
			let first_type = self.declared_types.len();
			let first_function = self.functions.len();
			if let Instance::Type(owner) = self.specialize(template, key)? {
				let _ = self.resolved(owner, template.name.span());
				// Visit the members of this symbolic owner once. Applications
				// inside a body do not schedule another copy of every member.
				if let Some(members) = self.generics.members.remove(&owner) {
					self.generics.pending.extend(members);
				}
			}
			self.check_declarations(first_type, first_function);
			self.check_bodies(first_function);
		}
		Some(())
	}

	pub(super) fn abstract_bindings(
		&mut self,
		parameters: &[usize],
	) -> Option<Vec<super::Bindings>> {
		self.abstract_bindings_with(parameters, &[])
	}

	fn abstract_bindings_with(
		&mut self,
		parameters: &[usize],
		fixed: &[Option<(Argument, SourceSpan)>],
	) -> Option<Vec<super::Bindings>> {
		let mut choices = vec![self.generics.active.clone()];
		let mut deferred = Vec::new();
		for (position, &parameter) in parameters.iter().enumerate() {
			let (name, bound, default) = syntax::generic_parameter(self.tree, parameter)?;
			if let Some(Some((value, span))) = fixed.get(position) {
				for choice in &mut choices {
					self.generics.active = choice.clone();
					let mut value = value.clone();
					if let Some(bound) = bound {
						self.check_bound(name, &mut value, bound, *span)?;
					}
					choice.0.push((name, value));
				}
				continue;
			}
			// A size or key set has no representative valid in every application.
			// Defer only what depends on it. Later parameters can still be checked.
			let needs_value = |index| {
				!deferred.is_empty()
					&& syntax::identifiers(self.tree, index)
						.iter()
						.any(|&used| deferred.contains(&self.text(used)))
			};
			if bound.is_some_and(needs_value) {
				deferred.push(self.text(name));
				continue;
			}
			let default = default.filter(|&index| !needs_value(index));
			if !self.type_parameter(name) {
				for choice in &choices {
					self.generics.active = choice.clone();
					if let Some(default) = default {
						let mut value = self.constant_argument(name, default, bound, None)?;
						if let Some(bound) = bound {
							self.check_bound(name, &mut value, bound, self.span(default))?;
						}
					} else if let Some(bound) = bound {
						self.constant_type(bound)?;
					}
				}
				deferred.push(self.text(name));
				continue;
			}
			let alternatives = match bound.map(|node| syntax::view(self.tree, node)) {
				Some(View::Union(nodes)) => nodes,
				_ => bound.as_slice(),
			};
			let mut next = Vec::new();
			for choice in choices {
				self.generics.active = choice;
				if let Some(default) = default {
					let mut value = self.read_argument(name, default)?;
					if let Some(bound) = bound {
						self.check_bound(name, &mut value, bound, self.span(default))?;
					}
				}
				if alternatives.is_empty() {
					// A distinct private field makes this parameter opaque to
					// structural conversions, including to a second parameter.
					let field = Field::new(format!("#%{}", name.start), Type::Never);
					let ty = Type::Object(self.types.add_object(vec![field]));
					self.generics.abstract_parameters.insert(ty, name);
					let mut context = self.generics.active.clone();
					context.0.push((name, Argument::Type(ty)));
					next.push(context);
				} else {
					for &alternative in alternatives {
						if next.len() >= MAXIMUM_DEPTH {
							self.error(
								codes::DEPTH_LIMIT,
								format!(
									"These constraints expand into more than {MAXIMUM_DEPTH} type combinations"
								),
								name.span(),
							);
							return None;
						}
						let ty = self.type_or_constraint(alternative, false)?;
						let mut context = self.generics.active.clone();
						context.0.push((name, Argument::Type(ty)));
						next.push(context);
					}
				}
			}
			choices = next;
		}
		Some(if deferred.is_empty() {
			choices
		} else {
			Vec::new()
		})
	}
}
