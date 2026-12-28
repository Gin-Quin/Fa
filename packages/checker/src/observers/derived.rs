//! A `derived` value is another one as soon as something that it reads changes. What the body
//! knows of it goes with each such change.

use std::collections::BTreeSet;
use std::rc::Rc;

use fa_parser::{Name, SourceSpan};
use rustc_hash::FxHashSet as HashSet;

use crate::check::Checker;
use crate::checked::{
	self, Callee, ComparisonOperator, Expression, ExpressionKind, Field, FunctionId, FunctionType,
	Local, LocalId, ModuleId, PathStep, Statement, Type, Visit,
};
use crate::codes;
use crate::facts::Side;
use crate::references::Change;
use crate::scopes::{Body, LocalKind};
use crate::syntax::{self, View};
use crate::values::{Effects, Value};

/// What a `derived` value reads, itself or through other ones.
#[derive(Clone)]
pub(crate) struct Derivation {
	pub compute: FunctionId,
	/// The type of the object that keeps it: see [`Local::is_derived`].
	pub place: Type,
	/// The places of the body that declares it.
	places: BTreeSet<LocalId>,
	modules: BTreeSet<ModuleId>,
	/// It calls functions of the program, which can read any module value.
	reads_modules: bool,
}

/// A `derived` declaration.
pub(crate) struct Derived {
	pub compute: Expression,
	pub ty: Type,
	pub derivation: Derivation,
}

impl Derivation {
	fn new(compute: FunctionId, place: Type) -> Self {
		Self {
			compute,
			place,
			places: BTreeSet::new(),
			modules: BTreeSet::new(),
			reads_modules: false,
		}
	}

	/// Whether it can read one of these module values.
	pub(crate) fn reads(&self, module: impl Fn(ModuleId) -> bool) -> bool {
		self.reads_modules || self.modules.iter().copied().any(module)
	}

	fn include(&mut self, other: &Self) {
		self.places.extend(&other.places);
		self.modules.extend(&other.modules);
		self.reads_modules |= other.reads_modules;
	}
}

impl<'tree> Checker<'tree> {
	pub(crate) fn derived_statement(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
		name: Name,
	) -> Option<(Statement, Effects)> {
		let derived = self.derived_value(body, index);
		let ty = derived.as_ref().map(|derived| derived.ty);
		let local = self.declare(body, name, LocalKind::Derived, ty)?;
		let Derived {
			compute,
			ty,
			derivation,
		} = derived?;
		body.derived.insert(local, Rc::new(derivation));
		if let Some(range) = self.fact_range(ty) {
			let is_union = matches!(ty, Type::Union(_));
			body.facts
				.declare(local, range, Side::within(range), is_union);
		}
		Some((
			Statement::Derive { local, compute },
			Effects::effect(false, true),
		))
	}

	/// The value of the declaration at `index`.
	pub(crate) fn derived_value(
		&mut self,
		body: &mut Body<'tree>,
		index: usize,
	) -> Option<Derived> {
		let View::Declaration {
			name,
			type_expression,
			value,
			..
		} = syntax::view(self.tree, index)
		else {
			return None;
		};
		let text = self.text(name);
		let written = type_expression.map(|written| self.written_in(body, written, false));
		let Some(value) = value else {
			self.error(
				codes::NO_INITIALIZER,
				format!("`derived {text}` needs a value: write `derived {text} = …`"),
				name.span(),
			);
			return None;
		};
		if self.declares_lambda(name, value) || matches!(written, Some(None)) {
			return None;
		}
		let expected = FunctionType::of_block(written.flatten().unwrap_or(Type::Void));
		let compute = self.lending(body, index, |checker, body| {
			checker.lambda(body, index, Some(&expected), written.is_none())
		})?;
		let Type::Function(id) = compute.value_type() else {
			return None;
		};
		let signature = self.types.function(id).clone();
		let is_pure = signature.requirements().is_empty()
			&& signature.contract.access.changes_nothing()
			&& body.access.captures.called(&compute.expression).is_empty();
		if !is_pure {
			self.impure_derived(name);
			return None;
		}
		let example = format!("derived {text}: Integer? = none");
		let ty = self.named_type(
			signature.result,
			self.span(value),
			written,
			&format!("`{text}`"),
			&example,
		)?;
		let mut compute = compute.expression;
		let place = self.derived_place(ty);
		let derivation = self.derivation(body, &compute, place)?;
		self.store_computed(&mut compute, (name, ty), &derivation);
		if self.loops.rehearsing.is_none() {
			self.derived.push((name, derivation.compute));
		}
		if derivation.reads_modules {
			self.needs_program();
		}
		Some(Derived {
			compute,
			ty,
			derivation,
		})
	}

	fn derived_place(&mut self, value: Type) -> Type {
		let fields = vec![
			Field::new("value".to_owned(), self.optional(value)),
			Field::new("observer".to_owned(), self.subscription()),
		];
		Type::Object(self.types.add_object(fields))
	}

	/// Completes the function of a derived value: it stores the value in the object that keeps
	/// it, its last capture, and says whether this value differs from the one before. Only one
	/// that has no parts can be the same.
	fn store_computed(
		&mut self,
		compute: &mut Expression,
		(name, ty): (Name, Type),
		derivation: &Derivation,
	) {
		let optional = self.optional(ty);
		let is_flat = !self.types.may_have_places(ty) && self.comparable(ty, ty);
		compute.value_type = self.add_signature(FunctionType::of_block(Type::Boolean));
		self.types.computation = Some(compute.value_type);
		compute.span = name.span();
		let text = self.text(name);
		// A rehearsal keeps no function.
		let entry = self.functions.get_mut(derivation.compute.0 as usize);
		let Some(function) = entry.and_then(|entry| entry.checked.as_mut()) else {
			return;
		};
		function.result = Type::Boolean;
		let checked::Body { locals, block, .. } = &mut function.body;
		let Some(result) = block.result.take() else {
			return;
		};
		let mut add = |local| {
			locals.push(local);
			LocalId(locals.len() as u32 - 1)
		};
		let kept = add(Local {
			name: text.to_owned(),
			is_capture: true,
			writes_through: true,
			..Local::plain(derivation.place)
		});
		let next = add(Local::plain(ty));
		let changed = add(Local::plain(Type::Boolean));
		let value = |kind, ty| Value::new(kind, ty, result.span).expression;
		let is_other = if is_flat {
			let object = Box::new(value(ExpressionKind::Local(kept), derivation.place));
			let before = value(ExpressionKind::Field { object, field: 0 }, optional);
			ExpressionKind::Comparison {
				first: Box::new(before),
				rest: vec![(
					ComparisonOperator::NotEqual,
					value(ExpressionKind::Local(next), ty),
				)],
			}
		} else {
			ExpressionKind::Boolean(true)
		};
		block.result = Some(Box::new(value(
			ExpressionKind::Local(changed),
			Type::Boolean,
		)));
		let is_other = value(is_other, Type::Boolean);
		let stored = value(ExpressionKind::Local(next), ty);
		block.statements.extend([
			Statement::Declare {
				local: next,
				value: *result,
			},
			Statement::Declare {
				local: changed,
				value: is_other,
			},
			Statement::Assign {
				local: kept,
				path: vec![PathStep::Field(derivation.place, 0)],
				value: stored,
			},
		]);
	}

	fn impure_derived(&mut self, name: Name) {
		let message = format!(
			"`{}` can only compute a value. Its code, or a function that it calls, prints, changes something outside, starts a task, uses `requires` or reads a `mutable` module value: do this in a `watch` block",
			self.text(name)
		);
		self.error(codes::IMPURE_DERIVED, message, name.span());
	}

	/// The program can compute a derived value again, skip it, or compute it earlier. The
	/// signatures of the functions have already said what they change. What a function kept in a
	/// value does is not known here.
	pub(crate) fn check_derived(&mut self) {
		let derived = std::mem::take(&mut self.derived);
		let others: HashSet<_> = derived.iter().map(|(_, id)| id.0 as usize).collect();
		for (name, compute) in derived {
			let mut pending = vec![compute.0 as usize];
			let mut seen = others.clone();
			let mut is_pure = true;
			while let Some(node) = pending.pop().and_then(|function| self.graph.get(function)) {
				is_pure &= !node.acts;
				let called = node.calls.iter().chain(&node.destroys);
				pending.extend(called.filter(|&&function| seen.insert(function)));
			}
			if !is_pure {
				self.impure_derived(name);
			}
		}
	}

	/// What this function reads around it and in the modules.
	fn derivation(&self, body: &Body, compute: &Expression, place: Type) -> Option<Derivation> {
		let ExpressionKind::Closure(function, _) = compute.kind else {
			return None;
		};
		let mut derivation = Derivation::new(function, place);
		let mut pending = vec![compute];
		let mut seen = BTreeSet::new();
		while let Some(closure) = pending.pop() {
			let ExpressionKind::Closure(function, captures) = &closure.kind else {
				derivation.reads_modules = true;
				continue;
			};
			if !seen.insert(*function) {
				continue;
			}
			self.read_code(*function, &mut derivation);
			for capture in captures {
				let source = match capture.kind {
					ExpressionKind::Local(source) => Some(source),
					// A copied value never changes again.
					_ => None,
				};
				if let Some(closure) = source.and_then(|source| body.closure(source)) {
					pending.push(closure);
				} else if matches!(capture.value_type, Type::Function(_)) {
					derivation.reads_modules = true;
				} else if let Some(source) = source {
					self.read_place(body, source, &mut derivation);
				}
			}
		}
		Some(derivation)
	}

	fn read_place(&self, body: &Body, local: LocalId, derivation: &mut Derivation) {
		let (root, _) = body.expand_paths(&self.types, local, &[]);
		if let Some(derived) = body.derived.get(&root) {
			derivation.include(derived);
		} else if let Some(module) = body.module(root) {
			derivation.modules.insert(module);
		} else {
			derivation.places.insert(root);
		}
	}

	/// The module values that this code reads. A function of the program can read any of them:
	/// its own body may not be checked yet.
	fn read_code(&self, function: FunctionId, derivation: &mut Derivation) {
		let mut pending = vec![function];
		let mut seen = BTreeSet::new();
		while let Some(function) = pending.pop() {
			let entry = self.functions.get(function.0 as usize);
			let written_here = entry.filter(|entry| entry.signature.is_none());
			let Some(code) = written_here.and_then(|entry| entry.checked.as_ref()) else {
				derivation.reads_modules = true;
				continue;
			};
			for &(_, module) in &code.body.modules {
				match self.globals.derivation(module) {
					Some(derived) => derivation.include(derived),
					None => _ = derivation.modules.insert(module),
				}
			}
			code.body.block.any(&mut |visit| {
				let Visit::Expression(expression) = visit else {
					return false;
				};
				match &expression.kind {
					ExpressionKind::Closure(id, _)
					| ExpressionKind::Call {
						callee: Callee::Function(id),
						..
					} if seen.insert(*id) => pending.push(*id),
					_ => {}
				}
				derivation.reads_modules |= self.types.holds_function(expression.value_type)
					&& !holds_known_code(expression, code.parameter_count);
				false
			});
		}
	}

	/// The same derived value, in the code of a closure that reads it.
	pub(crate) fn share_derivation(
		&mut self,
		body: &mut Body<'tree>,
		outer: &Body<'tree>,
		(capture, source): (LocalId, LocalId),
	) -> Option<()> {
		if let Some(derived) = outer.derived.get(&source) {
			let mut derived = Derivation::clone(derived);
			let places = std::mem::take(&mut derived.places).into_iter();
			derived.places = places
				.map(|place| self.environment(body, outer, place))
				.collect::<Option<_>>()?;
			body.derived.insert(capture, Rc::new(derived));
		}
		Some(())
	}

	/// The derived values that read this place are other ones from now on.
	pub(crate) fn change_derived(
		&mut self,
		body: &mut Body,
		root: LocalId,
		span: SourceSpan,
	) -> Option<()> {
		let derived: Vec<_> = body.derived.keys().copied().collect();
		for local in derived {
			if !body.computes_from(local, root) {
				continue;
			}
			if body
				.iterations
				.iter()
				.any(|iteration| iteration.root == local)
			{
				self.error(
					codes::ITERATION_WRITE,
					"Cannot change what a `derived` value reads while iterating over it. Iterate over a copy",
					span,
				);
				return None;
			}
			self.forget(body, local, span)?;
			if let Some(writes) = &mut body.selections {
				writes.push((local, Vec::new(), Change::Replace));
			}
		}
		Some(())
	}
}

impl Body<'_> {
	/// The value of the modules that this local names.
	pub(crate) fn module(&self, local: LocalId) -> Option<ModuleId> {
		let mut modules = self.modules.iter();
		modules
			.find(|(slot, _)| *slot == local)
			.map(|&(_, module)| module)
	}

	/// Whether this local is a derived value that reads the other one.
	pub(crate) fn computes_from(&self, local: LocalId, read: LocalId) -> bool {
		self.derived.get(&local).is_some_and(|derived| {
			derived.places.contains(&read)
				|| (self.module(read)).is_some_and(|module| {
					derived.reads_modules || derived.modules.contains(&module)
				})
		})
	}
}

/// Whether the functions that this value holds are written in the code, or captured by it.
fn holds_known_code(value: &Expression, parameter_count: usize) -> bool {
	match value.kind {
		ExpressionKind::Local(local) => local.0 as usize >= parameter_count,
		ExpressionKind::Closure(..)
		| ExpressionKind::None
		| ExpressionKind::If { .. }
		| ExpressionKind::Do(_)
		| ExpressionKind::Sequence(_)
		| ExpressionKind::Loop { .. }
		| ExpressionKind::Catch { .. }
		| ExpressionKind::Fallback { .. } => true,
		_ => false,
	}
}
