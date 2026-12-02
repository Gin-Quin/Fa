//! Evaluated provenance: one transfer per value, before its flow is lost.
use crate::analysis::{Argument, Callee, FieldValue};
use crate::check::Walker;
use crate::flow::values::{CallableOrigin, ClosureOrigin, OriginStore, ValueOrigins};
use crate::flow::{Identity, Step};
use crate::ids::{NodeId, PlaceId, SymbolId, TypeId};
use crate::symbols::{Resolution, SymbolKind};
use crate::syntax::View;

/// Captures as evaluated when a function value is created.
#[derive(Clone)]
pub(crate) struct CapturedOrigins {
	pub symbol: SymbolId,
	pub places: Vec<PlaceId>,
	pub closures: Vec<NodeId>,
	/// The function-typed parameters whose values it captures (callbacks.rs).
	pub parameters: Vec<SymbolId>,
}

impl Walker<'_> {
	pub(super) fn recorded_origin_id(&self, node: NodeId) -> Option<u32> {
		self.value_origins
			.get(node.index())
			.copied()
			.filter(|&id| id != OriginStore::ABSENT)
	}

	pub(super) fn evaluated_origin_id(&self, node: NodeId) -> u32 {
		self.recorded_origin_id(node).unwrap_or(OriginStore::EMPTY)
	}

	pub(super) fn evaluated_origins(&self, node: NodeId) -> &ValueOrigins {
		self.facts.origins.get(self.evaluated_origin_id(node))
	}

	pub(super) fn set_value_origins(&mut self, node: NodeId, id: u32) {
		debug_assert_ne!(id, OriginStore::ABSENT);
		self.value_origins[node.index()] = id;
	}

	pub(super) fn record_value_origins(&mut self, node: NodeId) {
		enum Computed {
			Id(u32),
			Owned(ValueOrigins),
		}

		let tree = std::sync::Arc::clone(&self.tree);
		let computed = match crate::syntax::view(&tree, node) {
			View::Group(inner)
			| View::Try(inner)
			| View::Do(inner)
			| View::Copy(inner)
			| View::Spread(inner) => Computed::Id(self.evaluated_origin_id(inner)),
			View::None => Computed::Id(OriginStore::EMPTY),
			View::Block { statements } => Computed::Id(
				statements
					.last()
					.map_or(OriginStore::EMPTY, |last| self.evaluated_origin_id(last)),
			),
			View::If {
				then_body,
				else_body,
				..
			} => {
				let taken = self.a.comptime_branches.get(&node).copied();
				let mut id = OriginStore::EMPTY;
				if taken != Some(false) {
					id = self
						.facts
						.origins
						.join(id, self.evaluated_origin_id(then_body));
				}
				if taken != Some(true)
					&& let Some(body) = else_body
				{
					id = self.facts.origins.join(id, self.evaluated_origin_id(body));
				}
				Computed::Id(id)
			}
			View::When { arms, .. } => {
				let mut id = OriginStore::EMPTY;
				let mut joined: Option<ValueOrigins> = None;
				for arm in arms.iter() {
					let arm_id = self.evaluated_origin_id(arm.value);
					if let Some(accumulated) = &mut joined {
						if arm_id != OriginStore::EMPTY {
							accumulated.join(self.facts.origins.get(arm_id));
						}
					} else if arm_id == OriginStore::EMPTY || arm_id == id {
						continue;
					} else if id == OriginStore::EMPTY {
						id = arm_id;
					} else {
						let mut value = self.facts.origins.get(id).clone();
						value.join(self.facts.origins.get(arm_id));
						joined = Some(value);
					}
				}
				match joined {
					Some(origins) => Computed::Owned(origins),
					None => Computed::Id(id),
				}
			}
			View::Catch {
				expression,
				handler,
				..
			} => {
				let left = self.evaluated_origin_id(expression);
				let right = self.evaluated_origin_id(handler);
				Computed::Id(self.facts.origins.join(left, right))
			}
			View::Loop { .. } => Computed::Id(self.evaluated_origin_id(node)),
			View::Lambda { .. } => {
				self.record_capture_origins(node);
				let mut origins = ValueOrigins::owned();
				origins.closures.push(ClosureOrigin {
					projection: Vec::new(),
					callable: CallableOrigin::Local(node),
				});
				Computed::Owned(origins)
			}
			View::Name(_) => {
				let mut origins = ValueOrigins {
					places: self.places_of(node),
					..ValueOrigins::default()
				};
				if let Resolution::Local(symbol) = self.a.resolution(node) {
					if let Some(state) = self.body.flow.ref_state(symbol) {
						let state = self.facts.refs.get(state);
						origins.opaque = state.opaque;
						origins.bounds = state.bounds.to_vec();
						origins.readonly = state.readonly;
					}
					// a reference bound from it may designate nothing as well,
					// unless a narrowing proves it here
					origins.absent = self.absent_designation(symbol);
					origins.readonly |= self.readonly_elements.contains(&symbol);
					if self.a.symbols.symbol(symbol).kind == SymbolKind::Function {
						if let Some(info) = self
							.a
							.functions
							.get(&self.a.symbols.symbol(symbol).decl_node)
						{
							origins.closures.push(ClosureOrigin {
								projection: Vec::new(),
								callable: CallableOrigin::Local(info.lambda),
							});
						}
					} else {
						for &place in &origins.places {
							origins.closures.extend(self.stored_origins(place).closures);
						}
						// the caller's closures, itself or an element of it (a loop
						// variable): callbacks.rs
						for index in 0..=origins.places.len() {
							let root = match index {
								0 => Some(symbol),
								_ => self.place_symbol(origins.places[index - 1]),
							};
							if let Some(root) = root
								&& self.is_closure_parameter(root)
							{
								origins.closures.push(ClosureOrigin {
									projection: Vec::new(),
									callable: CallableOrigin::Parameter(root),
								});
							}
						}
					}
				}
				origins.owned = origins.places.is_empty();
				Computed::Owned(origins)
			}
			View::Access { target, members } | View::OptionalAccess { target, members } => {
				Computed::Owned(self.projected_origins(node, target, |walker, mut origins| {
					for member in members.iter() {
						let View::Name(name) = walker.view(member) else {
							continue;
						};
						let step = Step::Field(walker.s.types.syms.intern(walker.tree.name(name)));
						origins = walker.project_origins(origins, step);
					}
					origins
				}))
			}
			View::Index { target, index } => {
				Computed::Owned(self.projected_origins(node, target, |walker, origins| {
					let step = Step::Index(
						walker.reference_index_identity(index, Some(walker.type_of(target))),
					);
					walker.project_origins(origins, step)
				}))
			}
			View::Object { .. } | View::TypedObject { .. } => {
				let mut origins = ValueOrigins::owned();
				let fields = self
					.a
					.objects
					.get(&node)
					.map(|info| info.fields.clone())
					.unwrap_or_default();
				for (name, field) in fields {
					match field {
						FieldValue::Given(value) | FieldValue::Default(value) => {
							for closure in &self.evaluated_origins(value).closures {
								let mut closure = closure.clone();
								closure.prefix(&[Step::Field(name)]);
								origins.closures.push(closure);
							}
						}
						FieldValue::Spread(value) => origins
							.closures
							.extend(self.evaluated_origins(value).closures.iter().cloned()),
						_ => {}
					}
				}
				Computed::Owned(origins)
			}
			View::Array { items } | View::Tuple { items } => {
				let mut origins = ValueOrigins::owned();
				let mut shifted = false;
				// a map literal's pairs are its entries, by key
				let map = self.map_key(self.type_of(node)).is_some();
				for (index, value) in items.iter().enumerate() {
					let spread = matches!(self.view(value), View::Spread(_));
					for closure in &self.evaluated_origins(value).closures {
						let mut closure = closure.clone();
						if map {
							closure = closure.anywhere();
						} else if spread {
							if matches!(closure.projection.first(), Some(Step::Index(_))) {
								closure.projection[0] = Step::Index(Identity::Unknown);
							} else {
								closure.prefix(&[Step::Index(Identity::Unknown)]);
							}
						} else {
							closure.prefix(&[Step::Index(if shifted {
								Identity::Unknown
							} else {
								Identity::Exact(index as i64)
							})]);
						}
						origins.closures.push(closure);
					}
					shifted |= spread;
				}
				Computed::Owned(origins)
			}
			View::Assignment {
				value: Some(value), ..
			} => Computed::Id(self.evaluated_origin_id(value)),
			_ => {
				self.ensure_builtin_reference(node);
				let mut origins = if let Some(result) = self.reference_results.get(&node) {
					let mut origins = result.clone();
					origins.owned = origins.places.is_empty();
					origins.opaque = !origins.bounds.is_empty();
					origins
				} else {
					let places = self.places_of(node);
					ValueOrigins {
						owned: places.is_empty(),
						places,
						..ValueOrigins::default()
					}
				};
				// silence inherits (decided by Fable, 2026-12-02): a value
				// that may carry a closure and has no transfer of its own
				// holds the closures of its operands
				if self.carries_closure(self.type_of(node)) {
					for operand in self.operands(node) {
						let closures = &self.evaluated_origins(operand).closures;
						origins
							.closures
							.extend(closures.iter().map(|closure| closure.clone().anywhere()));
					}
				}
				if origins == ValueOrigins::owned() {
					Computed::Id(OriginStore::OWNED)
				} else {
					Computed::Owned(origins)
				}
			}
		};
		let external = if let crate::types::TypeKind::Function(sig) =
			self.s.types.kind(self.type_of(node))
			&& let Resolution::External(key) = self.reference_callee_resolution(node)
		{
			Some(ClosureOrigin {
				projection: Vec::new(),
				callable: CallableOrigin::External {
					key,
					reference: self.s.types.sig(sig).reference,
				},
			})
		} else {
			None
		};
		if self.type_of(node) == TypeId::NEVER {
			self.set_value_origins(node, OriginStore::EMPTY);
			return;
		}
		let mut origins = match computed {
			Computed::Id(id) if external.is_none() => {
				let stored = self.facts.origins.get(id);
				if stored.readonly
					|| stored
						.places
						.iter()
						.all(|&place| !self.readonly_place(place))
				{
					self.set_value_origins(node, id);
					return;
				}
				stored.clone()
			}
			Computed::Id(id) => self.facts.origins.get(id).clone(),
			Computed::Owned(origins) => origins,
		};
		if let Some(closure) = external {
			origins.closures.push(closure);
		}
		origins.readonly |= origins
			.places
			.iter()
			.any(|&place| self.readonly_place(place));
		origins.places.sort_unstable();
		origins.places.dedup();
		origins.closures.sort_unstable();
		origins.closures.dedup();
		let id = self.facts.origins.intern(origins);
		self.set_value_origins(node, id);
	}

	fn projected_origins(
		&mut self,
		node: NodeId,
		target: NodeId,
		project: impl FnOnce(&mut Self, ValueOrigins) -> ValueOrigins,
	) -> ValueOrigins {
		let origins = self.evaluated_origins(target);
		let mut origins = ValueOrigins {
			bounds: origins.bounds.clone(),
			readonly: origins.readonly,
			absent: origins.absent,
			closures: origins.closures.clone(),
			..ValueOrigins::default()
		};
		if !origins.closures.is_empty() {
			origins = project(self, origins);
		}
		origins.places = self.places_of(node);
		for &place in &origins.places {
			origins.closures.extend(self.stored_origins(place).closures);
		}
		origins.owned = origins.places.is_empty();
		origins
	}

	/// The operands whose closures a value without a transfer of its own
	/// holds: the source of a built-in call (its receiver itself, or the
	/// argument of a static conversion like `Array.from`), the data of a
	/// union member, none of a call of a function (its arguments and its
	/// receiver are answered by its kept parameters, `keep_arguments`),
	/// every child of anything else.
	fn operands(&self, node: NodeId) -> Vec<NodeId> {
		match self.view(node) {
			View::Call { callee, .. } => {
				let receiver = match self.view(callee) {
					View::Access { target, .. } | View::OptionalAccess { target, .. } => {
						Some(target)
					}
					_ => None,
				};
				let static_call = match self.a.call(node).map(|call| call.callee) {
					Some(Callee::Builtin(id)) => !crate::builtins::get(id).path.contains('#'),
					// a member of a named union built with its data
					Some(Callee::Member(_)) => true,
					_ => return Vec::new(),
				};
				match receiver {
					Some(receiver) if !static_call => vec![receiver],
					_ => self
						.a
						.call(node)
						.into_iter()
						.flat_map(|call| &call.arguments)
						.filter_map(|argument| match argument {
							Argument::Given(value) => Some(*value),
							_ => None,
						})
						.collect(),
				}
			}
			_ => {
				let mut children = Vec::new();
				self.tree.nodes[node.index()]
					.for_each_child(|child| children.push(NodeId::new(child)));
				children
			}
		}
	}

	pub(super) fn project_origins(&self, mut origins: ValueOrigins, step: Step) -> ValueOrigins {
		// a union member's data is its value: its literal adds no step
		if let Step::Payload(_) = step {
			return origins;
		}
		origins.closures.retain_mut(|closure| {
			// the closures a parameter carries may be anywhere in its value,
			// unless it was placed at a known projection
			if closure.is_anywhere()
				|| matches!(closure.callable, CallableOrigin::Parameter(_))
					&& closure.projection.is_empty()
			{
				return true;
			}
			let Some(first) = closure.projection.first() else {
				return false;
			};
			let matches = !self.steps_distinct(*first, step);
			if matches {
				closure.projection.remove(0);
			}
			matches
		});
		origins
	}

	/// Read a projection and all contents stored below it.
	fn stored_origins(&self, place: PlaceId) -> ValueOrigins {
		let mut result = ValueOrigins::default();
		let steps = self.place_steps(place);
		for &(stored, id) in &self.body.flow.values {
			if self.places.get(stored).root != self.places.get(place).root {
				continue;
			}
			let stored_steps = self.place_steps(stored);
			let overlap = steps
				.iter()
				.zip(&stored_steps)
				.all(|(a, b)| !self.steps_distinct(*a, *b));
			if overlap && steps.len() >= stored_steps.len() {
				let mut value = self.facts.origins.get(id).clone();
				for &step in &steps[stored_steps.len()..] {
					value = self.project_origins(value, step);
				}
				result.join(&value);
			} else if overlap && stored_steps.len() > steps.len() {
				let mut value = self.facts.origins.get(id).clone();
				for closure in &mut value.closures {
					closure.prefix(&stored_steps[steps.len()..]);
				}
				result.join(&value);
			}
		}
		result
	}

	pub(super) fn store_value_origins(&mut self, places: Vec<PlaceId>, value: NodeId) {
		let origins = self.evaluated_origins(value).copied();
		self.store_origins(places, origins);
	}

	/// An item stored into the collections at `places` (`push`, `add`…):
	/// they hold its closures too, as items.
	pub(super) fn store_item_closures(&mut self, places: &[PlaceId], item: NodeId) {
		let mut closures = self.evaluated_origins(item).copied();
		if closures.closures.is_empty() {
			return;
		}
		for closure in &mut closures.closures {
			closure.prefix(&[Step::Index(Identity::Unknown)]);
		}
		for &place in places {
			let mut held = self.stored_origins(place);
			held.join(&closures);
			self.store_origins(vec![place], held);
		}
	}

	/// Store `origins` in `places` (`store_value_origins`), the closures
	/// what they hold.
	pub(super) fn store_origins(&mut self, places: Vec<PlaceId>, origins: ValueOrigins) {
		if !self.body.flow.reachable {
			return;
		}
		let strong = places.len() == 1
			&& self.place_steps(places[0]).iter().all(|step| {
				matches!(
					step,
					Step::Field(_) | Step::Index(Identity::Exact(_) | Identity::Key(_))
				)
			});
		for place in places {
			if strong {
				// Replace projected provenance as well as the complete local.
				let steps = self.place_steps(place);
				let root = self.places.get(place).root;
				let removed: Vec<_> = self
					.body
					.flow
					.values
					.iter()
					.filter_map(|&(stored, _)| {
						(self.places.get(stored).root == root
							&& self.place_steps(stored).starts_with(&steps))
						.then_some(stored)
					})
					.collect();
				self.body
					.flow
					.values
					.retain(|entry| !removed.contains(&entry.0));
				let ancestors: Vec<_> = self
					.body
					.flow
					.values
					.iter()
					.copied()
					.filter(|&(stored, _)| {
						self.places.get(stored).root == root
							&& steps.starts_with(&self.place_steps(stored))
					})
					.collect();
				for (stored, id) in ancestors {
					let suffix = &steps[self.place_steps(stored).len()..];
					let mut prior = self.facts.origins.get(id).clone();
					prior
						.closures
						.retain(|closure| !closure.projection.starts_with(suffix));
					let id = self.facts.origins.intern(prior);
					if let Ok(index) = self
						.body
						.flow
						.values
						.binary_search_by_key(&stored, |entry| entry.0)
					{
						self.body.flow.values[index].1 = id;
					}
				}
			}
			if origins.closures.is_empty() {
				continue;
			}
			let origins = if strong {
				origins.clone()
			} else {
				let mut old = self.stored_origins(place);
				old.join(&origins);
				old
			};
			let id = self.facts.origins.intern(origins);
			match self
				.body
				.flow
				.values
				.binary_search_by_key(&place, |entry| entry.0)
			{
				Ok(index) => self.body.flow.values[index].1 = id,
				Err(index) => self.body.flow.values.insert(index, (place, id)),
			}
		}
	}

	pub(super) fn record_capture_origins(&mut self, lambda: NodeId) {
		let captures = self
			.a
			.functions
			.get(&lambda)
			.map(|info| info.captures.clone())
			.unwrap_or_default();
		let mut origins = Vec::new();
		for symbol in captures {
			let places = self.symbol_places(symbol);
			let mut closures = Vec::new();
			let mut parameters = Vec::new();
			if self.is_closure_parameter(symbol) {
				parameters.push(symbol);
			}
			for &place in &places {
				for origin in self.stored_origins(place).closures {
					match origin.callable {
						CallableOrigin::Local(lambda) => closures.push(lambda),
						CallableOrigin::Parameter(parameter) => parameters.push(parameter),
						CallableOrigin::External { .. } => {}
					}
				}
			}
			let declaration = self.a.symbols.symbol(symbol).decl_node;
			if self.a.symbols.symbol(symbol).kind == SymbolKind::Function
				&& let Some(info) = self.a.functions.get(&declaration)
			{
				closures.push(info.lambda);
			}
			origins.push(CapturedOrigins {
				symbol,
				places,
				closures,
				parameters,
			});
		}
		self.capture_origins.insert(lambda, origins);
	}

	/// The parameters that `captures` carry (themselves, or through the
	/// closures stored in them) outlive the call: kept (callbacks.rs).
	pub(super) fn keep_captured_parameters(&mut self, captures: &[SymbolId]) {
		for &symbol in captures {
			if self.is_closure_parameter(symbol) {
				self.kept_parameters.insert(symbol);
			}
			for place in self.symbol_places(symbol) {
				let origins = self.stored_origins(place);
				Self::keep_parameters_of(&mut self.kept_parameters, &origins);
			}
		}
	}

	pub(super) fn bind_value_origins(&mut self, symbol: SymbolId, value: NodeId) {
		let place = self.places.symbol(symbol);
		self.store_value_origins(vec![place], value);
	}
}
