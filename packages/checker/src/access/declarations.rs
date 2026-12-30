//! Resolve the paths in `mutates` and `invalidates` while the function's
//! parameter names and the declaring module are in scope.

use super::{Base, Effect, Root, Selection, Step, Term};
use crate::check::Checker;
use crate::checked::{ArithmeticOperator, Integer, LocalId, PathStep, Type};
use crate::codes;
use crate::expressions::signed;
use crate::scopes::{Body, LocalKind};
use crate::syntax::{self, View};

impl<'tree> Checker<'tree> {
	pub(crate) fn declare_access(
		&mut self,
		start: &mut Body<'tree>,
		parameters: usize,
		mutations: &[usize],
		invalidations: &[usize],
		infer: bool,
	) -> Option<()> {
		start.access.parameters = parameters;
		start.access.infer = infer;
		for (ty, span) in std::mem::take(&mut start.access.default_needs) {
			let local = self.requirement_local(start, ty, span)?;
			start.mark_read(local);
		}
		for (paths, invalidates) in [(mutations, false), (invalidations, true)] {
			for &node in paths {
				let span = self.span(node);
				let Some((root, ty, steps)) = self.signature_path(start, node, true) else {
					self.error(
						codes::EFFECT_PATH,
						"Name an existing parameter or mutable module value and a path inside it",
						span,
					);
					return None;
				};
				let reference = match root {
					Root::Parameter(position) => start.access.interface.dependent(position),
					_ => None,
				};
				if reference.is_some_and(|dependent| dependent.is_read_only(&self.types)) {
					self.error(
						codes::READ_ONLY_ELEMENT,
						"Set elements and map keys are read-only",
						span,
					);
					return None;
				}
				let reference = reference.is_some();
				if invalidates && steps.is_empty() && !reference {
					self.error(
						codes::INVALIDATE_OWNER,
						"Invalidate an element of this owner, or declare `mutates` on the owner",
						span,
					);
					return None;
				}
				if !reference
					&& matches!(root, Root::Parameter(_) | Root::Requirement(_))
					&& !self.types.has_places(ty)
					// C changes the value behind the pointer.
					&& !matches!(ty, Type::Pointer(_))
				{
					self.error(
						codes::FLAT_PARAMETER,
						"A scalar parameter is read-only. Return its new value instead",
						span,
					);
					return None;
				}
				let implied = self.implied_effects(start, (root, &steps), invalidates)?;
				start.access.interface.changes.push(Effect {
					declared: ty,
					root,
					path: steps,
					invalidates,
				});
				start.access.declarations.push((span, false));
				for (root, path) in implied {
					let declared = self.effect_root(start, root)?;
					start.access.interface.changes.push(Effect {
						declared,
						root,
						path,
						invalidates: false,
					});
					start.access.declarations.push((span, true));
				}
			}
		}
		for (effect, span) in std::mem::take(&mut start.access.defaults) {
			self.cover_effect(start, effect, span)?;
		}
		for (position, state) in start.locals.iter_mut().take(parameters).enumerate() {
			if infer || start.access.interface.may_change(&self.types, position) {
				state.kind = LocalKind::Mutable;
			}
		}
		Some(())
	}

	pub(super) fn signature_path(
		&mut self,
		start: &mut Body<'tree>,
		mut node: usize,
		changing: bool,
	) -> Option<(Root, Type, Vec<Step>)> {
		let mut steps = Vec::new();
		let span = self.span(node);
		let name = loop {
			match syntax::view(self.tree, node) {
				View::Name(name) => break self.text(name),
				View::Access(parts) => {
					for &part in parts[1..].iter().rev() {
						let name = self.text(syntax::identifier(self.tree, part)?);
						steps.push(Step::Field(name.to_owned()));
					}
					node = parts[0];
				}
				View::Index { target, index } => {
					let selection = if let Some(range) = syntax::range(self.tree, index) {
						Selection::Range {
							start: match range.start {
								Some(i) => Some(self.term(start, i)?),
								None => None,
							},
							end: match range.end {
								Some(i) => Some(self.term(start, i)?),
								None => None,
							},
							inclusive: range.inclusive,
						}
					} else {
						Selection::One(self.term(start, index)?)
					};
					steps.push(Step::Item(selection));
					node = target;
				}
				_ => return None,
			}
		};
		let (root, local) = if let Some(local) = start.lookup(name) {
			if let Some(ty) = start.access.requirement(local) {
				(Root::Requirement(ty), local)
			} else if start.is_parameter(local) {
				(Root::Parameter(local.0 as usize), local)
			} else {
				return None;
			}
		} else {
			let global = self.global_named(start, name)?;
			if changing && !self.modules.can_write(global) {
				return None;
			}
			let local = self.module_local(start, global)?;
			if changing
				&& !matches!(
					start.local(local)?.kind,
					LocalKind::ReadOnlyModule(_) | LocalKind::Mutable | LocalKind::State
				) {
				return None;
			}
			let (owner, paths) = start.expand_paths(&self.types, local, &[]);
			let [prefix] = paths.as_slice() else {
				return None;
			};
			let id = start.modules.iter().find(|&&(id, _)| id == owner)?.1;
			// A module alias names its owner's fields in both the
			// declaration and the body, even through a second alias.
			for step in prefix.iter().rev() {
				steps.push(match step {
					PathStep::Field(Type::Object(object), field) => {
						Step::Field(self.types.fields(*object)[*field].name.clone())
					}
					PathStep::Shared(field) => Step::Field(field.name.clone()),
					_ => return None,
				});
			}
			(Root::Module(self.globals.name_of(id)), owner)
		};
		steps.reverse();
		let ty = start.local(local)?.value_type?;
		let mut current = ty;
		for position in 0..steps.len() {
			let step = &mut steps[position];
			if let Type::Object(object) = current
				&& self.types.is_tuple(object)
				&& let Step::Item(Selection::One(Term {
					base: Base::Zero,
					offset,
				})) = step
			{
				*step = Step::Field(offset.to_string());
			}
			if let Step::Field(name) = step
				&& current != Type::String
				&& current.has_count(name)
			{
				*step = Step::Count;
			} else if matches!(current, Type::Array(_) | Type::Table(_))
				&& matches!(step, Step::Field(name) if name == "capacity")
			{
				*step = Step::Capacity;
			}
			let Some(next) = self.step_type(current, step) else {
				let Step::Field(name) = step.clone() else {
					return None;
				};
				let is_last = position + 1 == steps.len();
				let place = (root, &steps[..position]);
				let (root, steps) = self
					.side_effect(start, place, (current, &name), span)
					.filter(|_| is_last)?;
				let ty = self.effect_root(start, root)?;
				return Some((root, ty, steps));
			};
			current = next;
		}
		Some((root, ty, steps))
	}

	pub(crate) fn effect_root(&mut self, start: &mut Body<'tree>, root: Root) -> Option<Type> {
		let local = match root {
			Root::Parameter(position) => LocalId(position as u32),
			Root::Module(name) => self.module_local(start, name)?,
			Root::Requirement(ty) => return Some(ty),
			Root::Events => return None,
		};
		start.local(local)?.value_type
	}

	pub(crate) fn step_type(&self, ty: Type, step: &Step) -> Option<Type> {
		match (ty, step) {
			(Type::Object(id), Step::Field(name)) => Some(
				self.types
					.fields(id)
					.iter()
					.find(|f| f.name == *name)?
					.value_type,
			),
			(Type::Tagged(id), Step::Field(_)) => {
				self.step_type(Type::Object(self.types.object_payload(id)?), step)
			}
			(Type::Array(id), Step::Item(_)) => Some(self.types.item_type(id)),
			(Type::Table(id), Step::Item(_)) => Some(self.types.map_pair(id)?.1),
			(Type::Array(_) | Type::Table(_), Step::Count | Step::Capacity) => {
				Some(Type::Integer(self.integer()))
			}
			_ => None,
		}
	}

	fn term(&self, start: &Body, mut node: usize) -> Option<Term> {
		let position = |node| {
			let name = self.text(syntax::identifier(self.tree, node)?);
			let index = start.lookup(name)?.0 as usize;
			(index < start.access.parameters).then_some(index)
		};
		let mut offset = Integer::ZERO;
		if let View::Arithmetic {
			operator,
			operands: [base, delta],
		} = syntax::view(self.tree, node)
		{
			let View::Integer(literal) = syntax::view(self.tree, *delta) else {
				return None;
			};
			offset = match operator {
				ArithmeticOperator::Add => signed(literal),
				ArithmeticOperator::Subtract => -signed(literal),
				_ => return None,
			};
			node = *base;
		}
		let base = match syntax::view(self.tree, node) {
			View::Name(_) => Base::Parameter(position(node)?),
			View::Integer(literal) => {
				offset += signed(literal);
				Base::Zero
			}
			View::String(key) => Base::Key(key.to_owned()),
			View::Access([base, field])
				if matches!(
					self.text(syntax::identifier(self.tree, *field)?),
					"length" | "size"
				) =>
			{
				Base::Count(position(*base)?)
			}
			_ => return None,
		};
		Some(Term { base, offset })
	}

	pub(crate) fn finish_access(&mut self, function: usize, body: &Body) {
		for &(span, used) in &body.access.declarations {
			if !used {
				self.error(
					codes::UNUSED_EFFECT,
					"This effect covers no change made by the function. Remove it",
					span,
				);
			}
		}
		if let Some(signature) = &mut self.functions[function].signature {
			*signature.contract.access = body.access.interface.clone();
		}
	}
}
