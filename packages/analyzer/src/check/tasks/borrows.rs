//! The borrows of kept tasks (A2): what a task uses until it ends, what
//! holds it, and where it may leave the scopes of what it uses.

use super::{GIVE_OWNED_VALUES, Target};
use crate::analysis::{Argument, AwaitKind, CallInfo, Callee, RequirementArg};
use crate::check::conditional::{Condition, CycleParameter};
use crate::check::reactivity::FLUSHED;
use crate::check::{FnCx, Walker};
use crate::diagnostics::codes::advanced::{CONC017, CONC018, CONC019, REF013};
use crate::ids::{NodeId, PlaceId, ScopeId, SymbolId, TypeId};
use crate::modules::ResultBorrow;
use crate::symbols::{Resolution, ScopeKind, SymbolKind};
use crate::syntax::View;
use crate::types::{CollKind, SyncKind, TypeFlags, TypeKind};

/// A parameter of a call: its cycle, what the task does with it, its type.
type Used = (Option<CycleParameter>, ResultBorrow, TypeId);

impl Walker<'_> {
	// ── tasks and references (A2) ─────────────────────────────────────────

	/// A started call: a kept task borrows the places of the arguments its
	/// callee doesn't own (read), those its effects change (written), what
	/// the temporary tasks it owns borrow, its requirements and a worker's
	/// handle; a detached one copies its arguments (moved at their last use,
	/// A12) and can't use requirements nor own a task that borrows (`CONC017`).
	pub(super) fn start_task_borrows(
		&mut self,
		n: NodeId,
		call: NodeId,
		detached: bool,
		writes: Vec<PlaceId>,
	) {
		// the local functions it runs: the task runs them as a `start do`
		// runs its block
		let closures = match (self.view(call), self.a.calls.get(&call)) {
			(View::Call { callee, .. }, Some(info)) => self.called_closures(callee, info),
			_ => Vec::new(),
		};
		let captures: Vec<SymbolId> = closures
			.iter()
			.filter_map(|closure| self.a.functions.get(closure))
			.flat_map(|info| info.captures.iter().copied())
			.collect();
		// the tasks its callee owns move into it with what they borrow: those
		// started in its arguments, a named one too into a detached task (a
		// kept one reads a named one through its name)
		let owned = self.owned_arguments(call);
		let mut borrow = Borrow::default();
		if let Some(arguments) = self.a.requirement_args.get(&call) {
			borrow.requirements.extend(arguments);
		}
		let tasks = self.tasks_from(owned.clone(), Vec::new());
		for &start in &tasks {
			let Some(inner) = self.tasks.borrows.get(&start) else {
				continue;
			};
			for &argument in &inner.requirements {
				if !borrow.requirements.contains(&argument) {
					borrow.requirements.push(argument);
				}
			}
			borrow.provided |= inner.provided;
			if !detached && !owned.iter().any(|&value| self.within(start, value)) {
				continue;
			}
			borrow.reads.extend(&inner.reads);
			borrow.writes.extend(&inner.writes);
			borrow.copied.extend(&inner.copied);
			borrow.cycle.extend(&inner.cycle);
		}
		if detached {
			// a task parameter it owns outlives its function's call (`keeping_arguments`)
			let parameters = self
				.task_parameters()
				.filter(|(node, _)| tasks.contains(node));
			let parameters: Vec<SymbolId> = parameters.map(|(_, symbol)| symbol).collect();
			self.task_keeping_parameters.extend(parameters);
			// it can't carry them (a copied number is its own, a module-level
			// value outlives it), nor a requirement provided here
			let borrowed = (borrow.reads.iter())
				.filter(|place| !borrow.copied.contains(place))
				.chain(&borrow.writes)
				.chain(borrow.cycle.iter().map(|argument| &argument.place))
				.find(|&&place| {
					self.place_symbol(place)
						.is_none_or(|root| !self.is_module_level(root))
				});
			if let Some(&place) = borrowed {
				let what = format!("a task that borrows `{}`", self.place_text(place));
				self.report_detached_use(n, what, GIVE_OWNED_VALUES);
			}
			// they outlive the statement: they copy what they capture (A12),
			// which must be copyable (`CONC017`, not the `MEM004` of a stored closure)
			for &closure in &closures {
				let lambda = self.a.functions.get(&closure).map(|info| info.lambda);
				self.snapshot_closure(lambda.unwrap_or(closure), n);
			}
			self.check_detached_captures(n, &captures, &|_| true);
			if borrow.provided || !borrow.requirements.is_empty() {
				self.report_detached_use(n, "a requirement".to_string(), GIVE_OWNED_VALUES);
			}
			// it owns values, never the starter's places (decisions.md)
			if let Some(reference) = self.reference_argument(call) {
				let what = format!("`{}` as a reference", self.tree.text(reference.index()));
				let fix = "keep the task and await it, or declare the parameter without `in`";
				self.report_detached_use(n, what, fix);
			}
			let mut values: Vec<NodeId> = (self.call_arguments(call).into_iter())
				.map(|value| self.strip_groups(value))
				.collect();
			values.sort_by_key(|value| self.tree.spans[value.index()].start);
			for &value in &values {
				// the functions given outlive the statement: they escape, and
				// keep the callbacks of the function they come from (callbacks.rs)
				self.escape(value, n);
			}
			// copied, or moved by the store's rule (moves.rs, foreign.rs)
			let rule = "the arguments of a detached `start` are taken";
			self.note_ordered_stores(&values, ("argument", rule));
			if let Some(info) = self.a.starts.get_mut(&n) {
				info.copies = values.into_iter().map(|value| (value, false)).collect();
			}
			return;
		}
		// a worker's call copies its arguments to the worker's thread, not
		// its handle (the receiver)
		let worker = match self.view(call) {
			View::Call { callee, .. } => Some(callee).filter(|&callee| {
				let receiver = self.callee_receiver_type(callee);
				receiver.is_some_and(|ty| {
					matches!(self.s.types.kind(ty), TypeKind::Sync(SyncKind::Worker, _))
				})
			}),
			_ => None,
		};
		// (an `await` whose value may be a task leaves it running: no excuse)
		let awaited = (self.tasks.awaited_start == Some(n)
			&& !self.s.types.may_carry_task(self.type_of(call)))
			|| worker.is_some();
		// what they capture is read until the task ends
		self.borrow_captures(&captures, &mut borrow);
		borrow.writes.extend(writes);
		self.check_handed_back_temporaries(n, call);
		let lent = self.tasks.lent.len();
		let arguments = self.borrowed_arguments(call);
		self.borrow_arguments(n, &arguments, (awaited, false, None), &mut borrow);
		if let Some(callee) = worker {
			self.tasks.lent.truncate(lent);
			let handle = self.callee_receiver_places(callee);
			let sent = (borrow.reads.iter())
				.filter(|&&place| !handle.iter().any(|&used| self.may_overlap(used, place)));
			borrow.copied = sent.copied().collect();
		}
		self.read_later(borrow.reads.iter().copied());
		self.add_task(n, borrow);
	}

	/// The first argument of `call` given to a reference parameter (`in owner`).
	pub(crate) fn reference_argument(&self, call: NodeId) -> Option<NodeId> {
		let View::Call { callee, .. } = self.view(call) else {
			return None;
		};
		let TypeKind::Function(sig) = self.s.types.kind(self.type_of(callee)) else {
			return None;
		};
		let params = self.s.types.params(self.s.types.sig(sig).params);
		let arguments = &self.a.calls.get(&call)?.arguments;
		let skip = arguments.len().saturating_sub(params.len());
		(params.iter().zip(&arguments[skip..]))
			.filter(|(param, _)| param.reference.is_some())
			.find_map(|(_, argument)| self.argument_values(argument).first().copied())
	}

	/// The values the arguments of `call` give.
	pub(super) fn call_arguments(&self, call: NodeId) -> Vec<NodeId> {
		let arguments = self.a.calls.get(&call).map(|info| info.arguments.iter());
		(arguments.into_iter().flatten())
			.flat_map(|argument| self.argument_values(argument))
			.collect()
	}

	/// The values the arguments of `call` give but those its callee owns,
	/// moved into it (`owned_arguments`).
	fn borrowed_arguments(&self, call: NodeId) -> Vec<NodeId> {
		let owned = self.owned_arguments(call);
		let arguments = self.call_arguments(call).into_iter();
		arguments.filter(|value| !owned.contains(value)).collect()
	}

	/// The lender rule: code that may wait keeps its facts about its
	/// parameters, so a `watch` block must not change a place lent to it
	/// (`REF013`, once the blocks' effects are known), nor another task: a
	/// module-level value that can change, unless the top level lends its own.
	fn lend(&mut self, n: NodeId, place: PlaceId) {
		let always = self.other_tasks_change(place);
		if self.quiet == 0 && (always || self.place_kinds(place) & FLUSHED != 0) {
			self.tasks.lent.push((n, place, always));
		}
	}

	/// The values an argument gives (a receiver: its target).
	fn argument_values(&self, argument: &Argument) -> Vec<NodeId> {
		match argument {
			Argument::Given(value) => vec![*value],
			Argument::Variadic(values) => values.clone(),
			Argument::Receiver(callee) => match self.view(self.strip_groups(*callee)) {
				View::Access { target, .. } => vec![target],
				_ => Vec::new(),
			},
			_ => Vec::new(),
		}
	}

	/// What a kept task (`task`: its `start`, or a call whose result is
	/// one) uses through the arguments given to it: the places of those
	/// that are places (`copied` when loaded: bound by value), `modifies`
	/// them too; through a call into a cycle, those it may use (`condition`).
	/// A temporary given dies at the end of the statement (`CONC018`),
	/// unless the task is `awaited` there. A spread counts as its source.
	pub(super) fn borrow_arguments(
		&mut self,
		task: NodeId,
		values: &[NodeId],
		(awaited, modifies, condition): (bool, bool, Option<CycleParameter>),
		borrow: &mut Borrow,
	) {
		for &value in values {
			// a spread is judged by what it spreads (`...values` borrows `values`)
			let value = match self.view(self.strip_groups(value)) {
				View::Spread(source) => self.strip_groups(source),
				_ => self.strip_groups(value),
			};
			if !awaited {
				self.check_temporary_argument(task, value, condition, false);
			}
			if !matches!(
				self.view(value),
				View::Name(_)
					| View::Access { .. }
					| View::OptionalAccess { .. }
					| View::Index { .. }
			) {
				continue;
			}
			let places = self.places_of(value);
			let loaded = self.is_loaded(self.type_of(value));
			// a shared handle is a copy of the same object
			let handle = matches!(self.s.types.kind(self.type_of(value)),
				TypeKind::Sync(kind, _) if kind.is_handle());
			for &place in places.iter().filter(|_| !loaded && !handle) {
				self.lend(task, place);
				if let Some(root) = self.place_symbol(place) {
					self.borrow_requirement(root, borrow);
				}
			}
			if let Some(parameter) = condition {
				let arguments = places
					.iter()
					.map(|&place| CycleArgument { place, parameter });
				borrow.cycle.extend(arguments.filter(|_| !loaded));
				continue;
			}
			if loaded {
				borrow.copied.extend(places.iter().copied());
			}
			if modifies {
				borrow.writes.extend(places.iter().copied());
			}
			borrow.reads.extend(places);
		}
	}

	/// Publish the positions of the borrowed requirements in signature order.
	pub(crate) fn finish_result_requirements(
		&mut self,
		lambda: NodeId,
		requires: &[crate::types::Requirement],
	) {
		if let Some(keys) = self.tasks.result_requirements.remove(&lambda)
			&& let Some(function) = self.tasks.walked.get_mut(&lambda)
		{
			function.acc.own.result_requirements = requires
				.iter()
				.enumerate()
				.filter_map(|(index, requirement)| keys.contains(&requirement.ty).then_some(index))
				.collect();
		}
	}

	/// A call whose result is a task that borrows some of its arguments
	/// (decision E3l): the result holds them as a `start` of the call would,
	/// until it ends (`REF013`), and can't leave their scope (`CONC018`).
	/// The parameters borrowed are a fact of the callee (`result_borrows`,
	/// `Parameter::borrowed`). The arguments of a callee whose fact may still
	/// grow (a cycle, settled by `finish_result_borrows`) are kept with
	/// their parameter: what they make wrong holds if it turns out used.
	/// An omitted default is a temporary of the call.
	pub(super) fn borrow_call_result(&mut self, n: NodeId, target: &Target, awaited: bool) {
		let result = self.type_of(n);
		if !self.s.types.may_carry_task(result) {
			return;
		}
		// awaiting the call gives its task (`async`) or the task's value: one
		// that may be a task leaves it running, excusing no temporary
		let called = match self.view(n) {
			View::Call { callee, .. } => Some(self.strip_groups(callee)),
			_ => None,
		};
		let signature =
			called.and_then(|callee| self.signature_of(self.optional_callable_type(callee)));
		let is_async = signature
			.as_ref()
			.is_some_and(|signature| signature.is_async);
		// (a value that isn't a task can't be awaited: it keeps its tasks)
		let task = self.strip_none(result).0;
		let awaited = awaited
			&& !is_async
			&& matches!(self.s.types.kind(task),
				TypeKind::Task(value, _) if !self.s.types.may_carry_task(value));
		let Some(CallInfo {
			callee,
			mut arguments,
			..
		}) = self.a.calls.get(&n).cloned()
		else {
			return;
		};
		let mut borrow = Borrow::default();
		if let Some(arguments) = self.a.requirement_args.get(&n) {
			// A recursive call still being walked or an indirect call has
			// no summary. Its result may borrow any of the requirements.
			let summary = match target {
				Target::Local(lambda, _) => self
					.tasks
					.walked
					.get(lambda)
					.map(|function| &function.acc.own),
				Target::External(summary, ..) => summary.as_ref(),
				_ => None,
			};
			for (index, &argument) in arguments.iter().enumerate() {
				if summary.is_none_or(|summary| summary.result_requirements.contains(&index)) {
					borrow.requirements.push(argument);
				}
			}
		}
		let parameters: Vec<Used> = match self.parameter_facts(callee, target) {
			// a call into a cycle: the caller's fact grows with the cycle's
			Some(parameters) => {
				let low = parameters.first().and_then(|parameter| parameter.0);
				if let (Some((_, low)), Some(&caller)) = (low, self.walking_functions.last()) {
					let known = self.tasks.cycle_low.entry(caller).or_insert(low);
					*known = (*known).min(low);
				}
				parameters
			}
			None if matches!(callee, Callee::Function(_)) => Vec::new(),
			// no fact: a function value, whose tasks may use every argument
			// but a function (its tasks use its own parameters only) and a
			// value moved in; a generic one returning its own type
			// parameter returns what it is given
			None if callee == Callee::Value => {
				if signature.is_some_and(|signature| {
					(self.s.types.list_items(signature.generics)).contains(&signature.ret)
				}) {
					return;
				}
				// Without a callee summary, the task can make any of the
				// changes declared by the function type. Argument evaluation
				// has its own nodes and does not count as a task effect.
				borrow.writes.extend(
					self.tasks
						.written
						.iter()
						.filter_map(|&(node, place)| (node == n).then_some(place)),
				);
				arguments = (self.borrowed_arguments(n).into_iter())
					.filter(|&value| {
						!matches!(
							self.s.types.kind(self.type_of(value)),
							TypeKind::Function(_)
						)
					})
					.map(Argument::Given)
					.collect();
				vec![(None, ResultBorrow::Reads, TypeId::NEVER); arguments.len()]
			}
			// a built-in given a function making tasks (`rows.map((row) =>
			// start upload(row))`): they may use the receiver's items,
			// unless the callbacks get copies (the other arguments, an
			// accumulator, are moved in)
			None if self.gives_task_function(&arguments) => {
				arguments = match called.map(|callee| self.view(callee)) {
					Some(View::Access { target, .. } | View::OptionalAccess { target, .. })
						if self.lends_items(self.type_of(target)) =>
					{
						vec![Argument::Given(target)]
					}
					_ => Vec::new(),
				};
				vec![(None, ResultBorrow::Reads, TypeId::NEVER)]
			}
			None => return,
		};
		// its task changes the module values the effects of the call and its
		// arguments change (over-approximated: the callee's own writes count)
		borrow
			.writes
			.extend(self.module_writes(n, &self.tasks.written));
		for ((condition, used, ty), argument) in parameters.into_iter().zip(&arguments) {
			if used == ResultBorrow::None {
				continue;
			}
			// the callee owns an omitted default: destroyed when it returns,
			// even when its task is awaited in the statement
			if matches!(argument, Argument::Default)
				&& !self
					.s
					.types
					.flags(ty)
					.contains(TypeFlags::TRIVIALLY_COPYABLE)
			{
				let message = "this task uses the default value of a parameter, which the function destroys when it returns, while the task still runs: declare the value first (`let value = …`) and give it to the call";
				self.refuse_escape(n, n, message.to_string(), condition);
			}
			let values = self.argument_values(argument);
			let modifies = used == ResultBorrow::Modifies;
			self.borrow_arguments(n, &values, (awaited, modifies, condition), &mut borrow);
		}
		if borrow.reads.is_empty()
			&& borrow.writes.is_empty()
			&& borrow.cycle.is_empty()
			&& borrow.requirements.is_empty()
		{
			return;
		}
		self.label_task(n);
		let cycle = borrow.cycle.iter().map(|argument| argument.place);
		self.read_later(borrow.reads.iter().copied().chain(cycle));
		self.tasks.groups.insert(n, vec![n]);
		self.add_task(n, borrow);
	}

	/// What a task the callee's result holds does with each parameter
	/// (`result_borrows`, an interface's `Parameter::borrowed`), with its
	/// cycle and its type; `None` without a fact (a function value).
	fn parameter_facts(&self, callee: Callee, target: &Target) -> Option<Vec<Used>> {
		let Callee::Function(declaration) = callee else {
			let parameters = self.interface_parameters(target)?.iter();
			return Some(
				parameters
					.map(|param| (None, param.borrowed, param.ty))
					.collect(),
			);
		};
		// a function being walked, or one that called one: a cycle
		let reached = (self.walking_functions.iter())
			.position(|&function| function == declaration)
			.or_else(|| self.tasks.cycle_low.get(&declaration).copied());
		let info = self.a.functions.get(&declaration)?;
		let parameters = (info.params.iter()).map(|param| {
			let ty = self.a.symbols.symbol(param.symbol).ty;
			match reached {
				Some(low) => (Some((param.symbol, low)), ResultBorrow::Modifies, ty),
				None => {
					let fact = self.result_borrows.get(&param.symbol).copied();
					(None, fact.unwrap_or_default(), ty)
				}
			}
		});
		Some(parameters.collect())
	}

	/// The temporaries a kept started call gives to parameters a task it
	/// hands back may use: the started task's copy ends before that task.
	fn check_handed_back_temporaries(&mut self, start: NodeId, call: NodeId) {
		let (View::Call { callee, .. }, Some(info)) = (self.view(call), self.a.calls.get(&call))
		else {
			return;
		};
		let (called, arguments) = (info.callee, info.arguments.clone());
		let target = self.call_target(call, callee);
		let parameters = self.parameter_facts(called, &target).unwrap_or_default();
		for ((condition, used, _), argument) in parameters.into_iter().zip(&arguments) {
			for value in self.argument_values(argument) {
				let value = self.strip_groups(value);
				if used != ResultBorrow::None && !matches!(self.view(value), View::Spread(_)) {
					self.check_temporary_argument(start, value, condition, true);
				}
			}
		}
	}

	/// The module values the effects of call `n` and of its arguments change.
	fn module_writes(&self, n: NodeId, written: &[(NodeId, PlaceId)]) -> Vec<PlaceId> {
		(written.iter())
			.filter(|&&(node, place)| {
				self.within(node, n)
					&& (self.place_symbol(place)).is_some_and(|root| self.is_module_level(root))
			})
			.map(|&(_, place)| place)
			.collect()
	}

	/// Whether `node` is in the source of `outer`.
	pub(super) fn within(&self, node: NodeId, outer: NodeId) -> bool {
		let span = |node: NodeId| &self.tree.spans[node.index()];
		span(outer).start <= span(node).start && span(node).end <= span(outer).end
	}

	/// Whether a value of type `ty` gives its callbacks items they may
	/// borrow: not copies (`is_loaded`).
	fn lends_items(&self, ty: TypeId) -> bool {
		match self.s.types.kind(ty) {
			TypeKind::Collection(kind, item, key) => {
				!self.is_loaded(item) || (kind == CollKind::Map && !self.is_loaded(key))
			}
			TypeKind::Iterator(item, _) => !self.is_loaded(item),
			TypeKind::Union(list) => (self.s.types.list_items(list).iter())
				.any(|&member| member != TypeId::NONE && self.lends_items(member)),
			_ => !self.is_loaded(ty),
		}
	}

	/// Whether a call is given a function whose result may carry a task.
	fn gives_task_function(&self, arguments: &[Argument]) -> bool {
		(arguments.iter())
			.flat_map(|argument| self.argument_values(argument))
			.any(|value| {
				(self.signature_of(self.type_of(value)))
					.is_some_and(|signature| self.s.types.may_carry_task(signature.ret))
			})
	}

	/// The parameters of another file's function, as its interface publishes them.
	pub(super) fn interface_parameters(
		&self,
		target: &Target,
	) -> Option<&[crate::modules::Parameter]> {
		let Target::External(_, _, _, Some((module, declaration))) = target else {
			return None;
		};
		let interface = self.s.interface(*module)?;
		interface.parameters.get(declaration).map(Vec::as_slice)
	}

	/// The values a call gives to the parameters whose task ends in it
	/// (`finish_ending_parameters`, `Parameter::ends_in_call`).
	pub(super) fn ending_arguments(&self, n: NodeId, target: &Target) -> Vec<NodeId> {
		let ending = |w: &Self, _, symbol| w.ending_parameters.contains(&symbol);
		self.parameter_arguments(n, target, ending, |param| param.ends_in_call, false)
	}

	/// The values a call gives to the parameters whose tasks may leave where
	/// it can't see (`Parameter::keeps_task`; every parameter of a function
	/// value without an interface, or of a function still being walked: a
	/// cycle, whose other functions' facts then assume it keeps them).
	fn keeping_arguments(&self, n: NodeId, target: &Target) -> Vec<NodeId> {
		let keeps = |w: &Self, declaration, symbol| {
			w.task_keeping_parameters.contains(&symbol)
				|| w.walking_functions.contains(&declaration)
		};
		self.parameter_arguments(n, target, keeps, |param| param.keeps_task, true)
	}

	/// The values a call gives to the parameters with a fact: of a function
	/// of the file (`own`, by declaration and symbol), of another file's
	/// (`published`); `unknown`: of a function value without an interface.
	fn parameter_arguments(
		&self,
		n: NodeId,
		target: &Target,
		own: impl Fn(&Self, NodeId, SymbolId) -> bool,
		published: impl Fn(&crate::modules::Parameter) -> bool,
		unknown: bool,
	) -> Vec<NodeId> {
		let Some(CallInfo {
			callee, arguments, ..
		}) = self.a.calls.get(&n)
		else {
			return Vec::new();
		};
		let facts: Vec<bool> = match callee {
			Callee::Function(declaration) => match self.a.functions.get(declaration) {
				Some(info) => (info.params.iter())
					.map(|param| own(self, *declaration, param.symbol))
					.collect(),
				None => return Vec::new(),
			},
			_ => match self.interface_parameters(target) {
				Some(parameters) => parameters.iter().map(published).collect(),
				None if unknown && *callee == Callee::Value => vec![true; arguments.len()],
				None => return Vec::new(),
			},
		};
		(facts.into_iter().zip(arguments))
			.filter(|(fact, _)| *fact)
			.flat_map(|(_, argument)| self.argument_values(argument))
			.collect()
	}

	/// The tasks `value` certainly gives (decision "Task certain ends"): a
	/// `start`; a call whose result borrows its arguments; a combinator
	/// over an array literal, the certain tasks of its items, or over a
	/// certain collection; a `let` local, or a `Task` local never assigned
	/// again, those of its declaration's value; a
	/// `do` block's value; an `await` whose value may be a task, those of
	/// its operand. Anything else (an `if` giving either of two tasks)
	/// gives none for certain.
	pub(super) fn certain_tasks(&self, value: NodeId) -> Vec<NodeId> {
		let value = self.strip_groups(value);
		match self.view(value) {
			View::Start(_) => vec![value],
			View::Call { .. } => {
				let group = self.tasks.groups.get(&value);
				let arguments = self
					.a
					.calls
					.get(&value)
					.map(|call| call.arguments.as_slice());
				match (group, arguments) {
					(Some(group), _) if group == &[value] => vec![value],
					// a combinator: the certain tasks of an array literal's items,
					// or of a collection given whole (`Task.all(spawn(values))`)
					(Some(_), Some([Argument::Given(items)])) => {
						match self.view(self.strip_groups(*items)) {
							View::Array { items } => items
								.iter()
								.flat_map(|item| self.certain_tasks(item))
								.collect(),
							_ => self.certain_tasks(*items),
						}
					}
					_ => Vec::new(),
				}
			}
			View::Name(_) => {
				let Resolution::Local(symbol) = self.a.resolution(value) else {
					return Vec::new();
				};
				let data = self.a.symbols.symbol(symbol);
				match self.view(data.decl_node) {
					View::Declaration {
						value: Some(declared),
						..
					} if !self.tasks.assigned.contains_key(&symbol)
						&& match data.kind {
							// nothing leaves a `let` collection: given whole
							SymbolKind::Let => self.s.types.may_carry_task(data.ty),
							SymbolKind::Mutable => {
								matches!(self.s.types.kind(data.ty), TypeKind::Task(..))
							}
							_ => false,
						} =>
					{
						self.certain_tasks(declared)
					}
					_ => Vec::new(),
				}
			}
			View::Do(body) => match self.view(body) {
				View::Block { statements } => statements
					.last()
					.map_or_else(Vec::new, |last| self.certain_tasks(last)),
				_ => Vec::new(),
			},
			View::Await(operand) if self.s.types.may_carry_task(self.type_of(value)) => {
				self.certain_tasks(operand)
			}
			_ => Vec::new(),
		}
	}

	/// The `Task` parameters of a declared function that its body and its
	/// defaults only cancel or await (`task.cancel()`, `await task` when the
	/// task's value can't hold a task), outside the functions and `start`s it
	/// creates: the task given to one ends in the call (a task left in its
	/// scope is cancelled when the scope ends), so the call's result doesn't
	/// hold it (`ending_arguments`).
	pub(crate) fn finish_ending_parameters(&mut self, declaration: Option<NodeId>) {
		let Some(info) = declaration.and_then(|declaration| self.a.functions.get(&declaration))
		else {
			return;
		};
		let mut ending: Vec<SymbolId> = (info.params.iter())
			.map(|param| param.symbol)
			.filter(|&symbol| {
				let ty = self.a.symbols.symbol(symbol).ty;
				matches!(self.s.types.kind(ty), TypeKind::Task(..))
			})
			.collect();
		// each node, and whether a function or a `start` it is in runs later
		let defaults = info.params.iter().filter_map(|param| param.default);
		let mut stack: Vec<(NodeId, bool)> = (defaults.chain([info.body]))
			.map(|node| (node, false))
			.collect();
		let named =
			|w: &Self, value: NodeId| matches!(w.view(w.strip_groups(value)), View::Name(_));
		// what awaiting it gives may be (or hold) a task, which can be kept
		let gives_task = |w: &Self, value: NodeId| match w.s.types.kind(w.type_of(value)) {
			TypeKind::Task(result, _) => {
				w.s.types.is_move_only(result)
					|| w.s.types.flags(result).contains(TypeFlags::HAS_PARAM)
			}
			_ => true,
		};
		while let Some((node, later)) = stack.pop() {
			if ending.is_empty() {
				return;
			}
			match self.view(node) {
				View::Await(operand)
					if !later && named(self, operand) && !gives_task(self, operand) =>
				{
					continue;
				}
				View::Call { callee, .. }
					if !later && self.builtin_path(node, callee) == Some("Task#cancel") =>
				{
					if let View::Access { target, .. } = self.view(self.strip_groups(callee))
						&& named(self, target)
					{
						continue;
					}
				}
				View::Name(_) => {
					if let Resolution::Local(symbol) = self.a.resolution(node) {
						ending.retain(|&parameter| parameter != symbol);
					}
				}
				_ => {}
			}
			let later = later || matches!(self.view(node), View::Lambda { .. } | View::Start(_));
			let children = crate::syntax::children(&self.tree, node);
			stack.extend(children.map(|child| (child, later)));
		}
		self.ending_parameters.extend(ending);
	}

	/// The places a task reads when it runs: they are never moved (moves.rs).
	fn read_later(&mut self, reads: impl IntoIterator<Item = PlaceId>) {
		let roots: Vec<SymbolId> = (reads.into_iter())
			.filter_map(|place| self.place_symbol(place))
			.collect();
		self.note_read_later(&roots, None);
	}

	/// The name a task is declared with (`let task = start …`), for messages.
	pub(super) fn label_task(&mut self, n: NodeId) {
		if let Some(statement) = self.statement
			&& let View::Declaration {
				name,
				value: Some(declared),
				..
			} = self.view(statement)
			&& self.strip_groups(declared) == n
		{
			self.tasks.labels.insert(n, name);
		}
	}

	/// An argument of a kept task that is a temporary owning memory
	/// (`start f(Channel(String) { capacity = 1 })`): it is destroyed at the
	/// end of the statement, while the task borrows it (`CONC018`; when the
	/// task borrows it only if a parameter of a cycle turns out borrowed,
	/// once the cycle is settled).
	fn check_temporary_argument(
		&mut self,
		start: NodeId,
		value: NodeId,
		condition: Option<CycleParameter>,
		handed_back: bool,
	) {
		// a field or an item is a temporary when what it is read from is one,
		// unless that is a call's reference result (`pick(holders).values`)
		let mut root = value;
		while let View::Access { target, .. }
		| View::OptionalAccess { target, .. }
		| View::Index { target, .. }
		| View::Try(target) = self.view(root)
		{
			root = self.strip_groups(target);
		}
		let refers =
			(self.reference_results.get(&root)).is_some_and(|result| !result.places.is_empty());
		if (refers && root != value)
			|| matches!(
				self.view(root),
				View::Name(_)
					| View::String(_)
					| View::Integer(_)
					| View::Float(_)
					| View::Boolean(_)
					| View::None
			) {
			return;
		}
		// a copy is the started task's, unless a task it hands back uses it
		// (`handed_back`): a literal lives in the program, a loaded value is
		// that task's
		let ty = self.type_of(value);
		let copied = (self.s.types.flags(ty)).contains(TypeFlags::TRIVIALLY_COPYABLE);
		if self.s.types.is_recovering(ty)
			|| (copied
				&& (!handed_back || self.is_loaded(ty) || self.is_constant_expression(value, 0)))
		{
			return;
		}
		let message = format!(
			"this task borrows `{}`, a temporary value destroyed at the end of the statement while the task still runs: declare it first (`let value = …`) and give the task its name",
			self.tree.text(value.index())
		);
		self.refuse_escape(start, value, message, condition);
	}

	/// `CONC018` at `at` for the task of `start`, once per task; with a
	/// `condition`, only if that parameter of a cycle turns out used.
	fn refuse_escape(
		&mut self,
		start: NodeId,
		at: NodeId,
		message: String,
		condition: Option<CycleParameter>,
	) {
		let diagnostic = self.diagnostic(&CONC018, at, message);
		let condition = condition.map(|parameter| Condition::Cycle(parameter, ResultBorrow::Reads));
		self.report_when(Some((start, CONC018.id)), diagnostic, condition);
	}

	/// The end of the walk of a declared function. In a cycle that closes
	/// lower (`cycle_low`), what waits on it waits for that function. A
	/// cycle that closes here is settled: the parameters its returned tasks
	/// use grow along the calls of the cycle until nothing changes (the
	/// least answer), then the diagnostics that depended on them are
	/// reported. A lambda belongs to its function's walk.
	pub(crate) fn finish_result_borrows(&mut self, declaration: Option<NodeId>) {
		let walking = self.walking_functions.iter();
		let Some(index) =
			declaration.and_then(|declaration| walking.clone().position(|&f| f == declaration))
		else {
			return;
		};
		let declaration = self.walking_functions[index];
		let low = self
			.tasks
			.cycle_low
			.get(&declaration)
			.copied()
			.unwrap_or(index);
		if low < index {
			let lower = |position: &mut usize| *position = (*position).min(low);
			self.tasks
				.cycle_edges
				.iter_mut()
				.for_each(|edge| lower(&mut edge.2));
			for waiting in &mut self.tasks.conditional {
				if let Condition::Cycle(parameter, _) = &mut waiting.condition {
					lower(&mut parameter.1);
				}
			}
			self.tasks.cycle_low.values_mut().for_each(lower);
			return;
		}
		let (edges, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.tasks.cycle_edges)
			.into_iter()
			.partition(|edge| edge.2 >= index);
		self.tasks.cycle_edges = waiting;
		let mut changed = true;
		while changed {
			changed = false;
			for &(callee, caller, _) in &edges {
				let Some(&used) = self.result_borrows.get(&callee) else {
					continue;
				};
				if self
					.result_borrows
					.get(&caller)
					.is_none_or(|&known| known < used)
				{
					self.result_borrows.insert(caller, used);
					changed = true;
				}
			}
		}
		// in place: the flushed reads waiting for the end of the walk stay
		let ready: Vec<_> = (self.tasks.conditional)
			.extract_if(.., |conditional| {
				matches!(conditional.condition, Condition::Cycle((_, position), _) if position >= index)
			})
			.collect();
		for conditional in ready {
			let Condition::Cycle((parameter, _), needed) = conditional.condition else {
				continue;
			};
			let used = self.result_borrows.get(&parameter).copied();
			if used.unwrap_or_default() >= needed {
				self.report_when(conditional.key, conditional.diagnostic, None);
			}
		}
		self.tasks.cycle_low.retain(|_, position| *position < index);
	}

	/// A `start do`: a kept task borrows the locals it uses and the places
	/// its effects change; a detached one copies the locals it uses
	/// (`CONC017` for a reference or a move-only value, which can't be
	/// copied, and for a requirement).
	///
	/// `provided`: a call of its body gets a requirement from a `provide`
	/// (counted while the body was walked, not by scanning it again).
	pub(super) fn start_do_borrows(
		&mut self,
		n: NodeId,
		cx: &FnCx,
		writes: Vec<PlaceId>,
		detached: bool,
		provided: bool,
	) {
		if self.a.starts.get(&n).and_then(|info| info.block).is_none() {
			return;
		}
		if detached {
			let through = |symbol| {
				cx.called_captures
					.iter()
					.any(|&(captured, _)| captured == symbol)
			};
			self.check_detached_captures(n, &cx.captures, &through);
			if provided {
				self.report_detached_use(n, "a requirement".to_string(), GIVE_OWNED_VALUES);
			}
			// the module-level values (the top level's included) are read,
			// not copied: they are not captured (`concurrency.md`, tasks)
			let copies = cx
				.captures
				.iter()
				.filter(|&&symbol| {
					let scope = self.a.symbols.symbol(symbol).scope;
					!matches!(self.a.symbols.scope(scope).kind, ScopeKind::Module)
				})
				.map(|&symbol| (self.a.symbols.symbol(symbol).decl_node, false))
				.collect();
			if let Some(info) = self.a.starts.get_mut(&n) {
				info.copies = copies;
			}
			return;
		}
		let mut borrow = Borrow {
			writes,
			provided,
			..Borrow::default()
		};
		self.borrow_captures(&cx.captures, &mut borrow);
		self.add_task(n, borrow);
	}

	/// A kept task reads the locals its block or its local functions capture.
	fn borrow_captures(&mut self, captures: &[SymbolId], borrow: &mut Borrow) {
		for &symbol in captures {
			self.borrow_requirement(symbol, borrow);
			borrow.reads.extend(self.symbol_places(symbol));
		}
	}

	/// A requirement borrowed explicitly by name, as a capture or argument.
	fn borrow_requirement(&self, symbol: SymbolId, borrow: &mut Borrow) {
		let data = self.a.symbols.symbol(symbol);
		if matches!(data.kind, SymbolKind::Requirement { .. }) {
			borrow.requirements.push(RequirementArg::Own(data.ty));
		}
	}

	/// `CONC017` for what a detached task captures and can't copy: a
	/// reference, a requirement, a value that can only be moved. A `start do`
	/// block copies a loaded reference at the `start`, except one it reaches
	/// through a local function declared outside it (`through_functions`),
	/// which reads it where it is; a started local function copies its
	/// captures where it is declared on JavaScript, so all of its captures
	/// are reached that way (`todo.md`).
	fn check_detached_captures(
		&mut self,
		n: NodeId,
		captures: &[SymbolId],
		through_functions: &dyn Fn(SymbolId) -> bool,
	) {
		// the callbacks it uses outlive the call of the function (callbacks.rs)
		self.keep_captured_parameters(captures);
		for &symbol in captures {
			let data = self.a.symbols.symbol(symbol);
			let name = self.s.types.syms.resolve(data.name).to_string();
			let (what, fix) = match data.kind {
				_ if self.captures_reference(symbol) => (
					format!("`{name}`, a reference to a value it doesn't copy"),
					format!(
						"keep the task and await it, or copy what it needs from `{name}` with `let` before the `start`"
					),
				),
				_ if through_functions(symbol) && self.is_reference_symbol(symbol) => (
					format!(
						"`{name}`, a reference, through a function that doesn't copy it when it starts"
					),
					format!(
						"keep the task and await it, or copy what it needs from `{name}` with `let` before the `start`"
					),
				),
				SymbolKind::Requirement { .. } => (
					format!("the requirement `{name}`"),
					GIVE_OWNED_VALUES.to_string(),
				),
				_ if self.s.types.flags(data.ty).contains(TypeFlags::MOVE_ONLY) => (
					format!("`{name}`, which can't be copied (it can only be moved)"),
					GIVE_OWNED_VALUES.to_string(),
				),
				_ => continue,
			};
			self.report_detached_use(n, what, &fix);
		}
	}

	/// `CONC017`: a detached task uses what it can't copy.
	fn report_detached_use(&mut self, n: NodeId, what: String, fix: &str) {
		if !self.reported_once.insert((n, CONC017.id)) {
			return;
		}
		let message =
			format!("this task is detached, so it copies what it uses, and it uses {what}: {fix}");
		let diagnostic = self.diagnostic(&CONC017, n, message);
		self.report(diagnostic);
	}

	/// The task `symbol` may be cancelled from here on (A11). A task the
	/// function doesn't own (of the code around a closure, or module-level):
	/// it is cancelled wherever the function may run (`apply_closure_cancels`).
	pub(crate) fn note_cancelled(&mut self, symbol: SymbolId) {
		if self.body.unevaluated {
			return;
		}
		if !self.body.flow.cancelled.contains(&symbol) {
			self.body.flow.cancelled.push(symbol);
		}
		if self.is_outer_value(symbol)
			&& let Some(cx) = self.body.functions.last_mut()
			&& !cx.cancels.contains(&symbol)
		{
			cx.cancels.push(symbol);
		}
	}

	/// The closure `closure` (by lambda or declaration node) may run here:
	/// the tasks it may cancel may be cancelled from here on.
	pub(crate) fn apply_closure_cancels(&mut self, closure: NodeId) {
		if let Some(cancels) = self.closure_cancels.get(&closure).cloned() {
			for symbol in cancels {
				self.note_cancelled(symbol);
			}
		}
	}

	/// A kept task starts: it is pending until awaited, cancelled or dropped.
	/// Walked again (a loop's round), it keeps its holder.
	fn add_task(&mut self, n: NodeId, mut borrow: Borrow) {
		if let Some(walked) = self.tasks.borrows.get(&n) {
			borrow.holder = walked.holder;
		}
		self.tasks.borrows.insert(n, borrow);
		if self.body.flow.reachable && !self.body.flow.tasks.contains(&n) {
			self.body.flow.tasks.push(n);
		}
	}

	/// The `start` nodes of the tasks an expression designates: `start`s in
	/// it, the tasks of the locals it names whose type may carry one (their
	/// value and what was stored into them), of the combinators it calls,
	/// a block's value, a loop's `break` values. One walk: a local is
	/// followed once.
	pub(super) fn task_starts(&self, n: NodeId) -> Vec<NodeId> {
		self.tasks_from(vec![n], Vec::new())
	}

	fn tasks_from(&self, mut stack: Vec<NodeId>, mut symbols: Vec<SymbolId>) -> Vec<NodeId> {
		let mut found = Vec::new();
		let mut seen = rustc_hash::FxHashSet::default();
		loop {
			while let Some(symbol) = symbols.pop() {
				let data = self.a.symbols.symbol(symbol);
				if !seen.insert(symbol) || !self.s.types.may_carry_task(data.ty) {
					continue;
				}
				found.extend(self.tasks.assigned.get(&symbol).into_iter().flatten());
				match self.view(data.decl_node) {
					View::Declaration {
						value: Some(value), ..
					} => stack.push(value),
					// bound by a pattern (`while let task = inner.pop()`)
					_ => found.extend(self.placed_pending_tasks()),
				}
			}
			let Some(node) = stack.pop() else {
				break;
			};
			match self.view(node) {
				View::Start(_) => {
					found.push(node);
					continue;
				}
				// a `let` or `mutable` local (of the file) is followed, a `for`
				// variable designates its iterable's tasks; a pattern, `catch` or
				// `use` binding that may carry a task, every placed pending task
				View::Name(_) => {
					if let Resolution::Local(symbol) = self.a.resolution(node) {
						let data = self.a.symbols.symbol(symbol);
						let carries = self.s.types.may_carry_task(self.type_of(node));
						match data.kind {
							SymbolKind::Let | SymbolKind::Mutable => symbols.push(symbol),
							SymbolKind::LoopVariable { .. }
								if carries
									&& let Some(iterable) = self.loop_iterable(data.decl_node) =>
							{
								stack.push(iterable);
							}
							// a parameter of the function: its caller's tasks
							SymbolKind::Parameter { .. }
								if carries
									&& Some(data.scope)
										== self.body.functions.last().map(|cx| cx.scope) =>
							{
								found.push(data.decl_node);
							}
							SymbolKind::LoopVariable { .. }
							| SymbolKind::PatternBinding
							| SymbolKind::CatchBinding
							| SymbolKind::Use
							| SymbolKind::MutableUse
								if carries =>
							{
								found.extend(self.placed_pending_tasks());
							}
							_ => {}
						}
					}
					continue;
				}
				// a block designates its value
				View::Block { statements } => {
					stack.extend(statements.last());
					continue;
				}
				_ => {}
			}
			if let Some(group) = self.tasks.groups.get(&node) {
				found.extend(group.iter().copied());
			}
			// a loop designates its `break` values
			if let Some(breaks) = self.a.loop_results.get(&node) {
				stack.extend(breaks.iter().copied());
				continue;
			}
			// a call's arguments whose task ends in it are not its result
			let children = crate::syntax::children(&self.tree, node);
			stack.extend(children.filter(|child| !self.tasks.ending.contains(child)));
		}
		found.sort_unstable();
		found.dedup();
		found
	}

	/// The iterable of the `for` whose pattern declares `node`.
	fn loop_iterable(&self, mut node: NodeId) -> Option<NodeId> {
		while let Some(parent) = self.parent(node) {
			if let View::For {
				pattern, iterable, ..
			} = self.view(parent)
			{
				return (pattern == Some(node)).then_some(iterable);
			}
			node = parent;
		}
		None
	}

	/// The pending tasks a binding may hold: not an unplaced temporary, which
	/// a store into a local would place and end by scope; the function's
	/// parameters that may carry one.
	fn placed_pending_tasks(&self) -> impl Iterator<Item = NodeId> + '_ {
		(self.body.flow.tasks.iter().copied())
			.filter(|start| {
				self.tasks.borrows.get(start).map(|borrow| borrow.holder) != Some(Holder::Unplaced)
			})
			.chain(self.task_parameters().map(|(node, _)| node))
	}

	/// The parameters of the current function that may carry a task, by
	/// declaration node: the sources of its caller's tasks (no `Borrow`).
	fn task_parameters(&self) -> impl Iterator<Item = (NodeId, SymbolId)> + '_ {
		let info = (self.body.functions.last()).and_then(|cx| self.a.functions.get(&cx.node));
		(info.into_iter().flat_map(|info| &info.params)).filter_map(|param| {
			let data = self.a.symbols.symbol(param.symbol);
			(self.s.types.may_carry_task(data.ty)).then_some((data.decl_node, param.symbol))
		})
	}

	/// Tasks that end (awaited, cancelled): their borrows too.
	pub(super) fn end_tasks(&mut self, starts: &[NodeId]) {
		self.body.flow.tasks.retain(|task| !starts.contains(task));
	}

	/// The end of a block (decision of the second analyzer review): the
	/// tasks whose holder is in it are cancelled and waited for, so their
	/// borrows end (structured tasks). A task that is the block's value
	/// leaves it first.
	pub(crate) fn end_block_tasks(&mut self, scope: ScopeId, value: Option<NodeId>) {
		// what it borrows must outlive the block (E3l); a function's body is
		// left by its function's exit (`task_returned`)
		let body = self.body.functions.last().map(|cx| cx.scope);
		if let Some(value) = value.filter(|_| Some(scope) != body) {
			let around = self.a.symbols.scope(scope).parent;
			self.hold_tasks(value, self.arrival(value, around), false);
			self.task_leaves(self.strip_groups(value), Some(scope), Exit::Block);
		}
		let ended: Vec<NodeId> = (self.body.flow.tasks.iter().copied())
			.filter(
				|start| match self.tasks.borrows.get(start).map(|borrow| borrow.holder) {
					Some(Holder::Scope(holder)) => self.scope_chain(holder).any(|id| id == scope),
					_ => false,
				},
			)
			.collect();
		self.end_tasks(&ended);
	}

	/// A scope and the scopes around it, innermost first.
	fn scope_chain(&self, scope: ScopeId) -> impl Iterator<Item = ScopeId> + '_ {
		std::iter::successors(Some(scope), |&id| self.a.symbols.scope(id).parent)
	}

	/// The holder of the tasks `value` designates goes to the scope `holder`
	/// (`None`: outside the function) if it lives longer: the innermost scope
	/// holding both. Only a store into a local, whose tasks are followed
	/// wherever they go, places an unplaced task (a temporary given to a
	/// call never ends by scope).
	fn hold_tasks(&mut self, value: NodeId, holder: Option<ScopeId>, place: bool) {
		if !(self.s.types).may_carry_task(self.type_of(self.strip_groups(value))) {
			return;
		}
		self.hold_starts(&self.task_starts(value), holder, place);
	}

	fn hold_starts(&mut self, starts: &[NodeId], holder: Option<ScopeId>, place: bool) {
		for &start in starts {
			let Some(current) = self.tasks.borrows.get(&start).map(|borrow| borrow.holder) else {
				continue;
			};
			let raised = match (current, holder) {
				(Holder::Outside, _) | (_, None) => Holder::Outside,
				(Holder::Unplaced, Some(_)) if !place => continue,
				(Holder::Unplaced, Some(scope)) => Holder::Scope(scope),
				(Holder::Scope(current), Some(scope)) => {
					let around: Vec<ScopeId> = self.scope_chain(current).collect();
					Holder::Scope(
						self.scope_chain(scope)
							.find(|id| around.contains(id))
							.unwrap_or(current),
					)
				}
			};
			if let Some(borrow) = self.tasks.borrows.get_mut(&start) {
				borrow.holder = raised;
			}
		}
	}

	/// A call of a declared function or a function value may keep what it is
	/// given (`kept.push(tasks)` in its body): the tasks a local placed them
	/// in, given to it but not ending in it, are held outside the function,
	/// and stored into the places that may carry a task its effects write
	/// (`written`, by node: `keep(start upload(local))` into a module value).
	/// A parameter that keeps its tasks where the call can't see
	/// (`keeping_arguments`) may keep them anywhere.
	/// The result's tasks are followed by `borrow_call_result`.
	pub(super) fn hold_given_tasks(
		&mut self,
		n: NodeId,
		written: &[(NodeId, PlaceId)],
		target: &Target,
	) {
		let Some(CallInfo {
			callee: Callee::Function(_) | Callee::Value,
			arguments,
			..
		}) = self.a.calls.get(&n)
		else {
			return;
		};
		let parameters = (self.body.functions.last()).is_some_and(|cx| cx.task_parameters);
		if self.body.flow.tasks.is_empty() && !parameters {
			return;
		}
		let values: Vec<NodeId> = (arguments.iter())
			.flat_map(|argument| self.argument_values(argument))
			.filter(|value| !self.tasks.ending.contains(value))
			.filter(|&value| self.s.types.may_carry_task(self.type_of(value)))
			.collect();
		let places: Vec<PlaceId> = (written.iter())
			.filter(|&&(node, place)| {
				node == n
					&& (self.place_type(place)).is_none_or(|ty| self.s.types.may_carry_task(ty))
			})
			.map(|&(_, place)| place)
			.collect();
		let kept = self.keeping_arguments(n, target);
		for &value in &values {
			if !places.is_empty() {
				self.task_stored(value, &places);
			}
			if kept.contains(&value)
				&& let Some(outside) = self.outside_scope()
			{
				self.task_leaves(value, Some(outside), Exit::Kept);
			}
		}
		self.hold_outside(self.tasks_from(values, Vec::new()));
	}

	/// A call that can store tasks in a module value or a caller's place
	/// can leave its module writes pending. Follow the destination as for a
	/// direct store, separately from any task the call returns.
	pub(super) fn keep_module_task(
		&mut self,
		n: NodeId,
		callee: NodeId,
		written: &[(NodeId, PlaceId)],
	) {
		let Some(CallInfo {
			callee: Callee::Function(_) | Callee::Value,
			..
		}) = self.a.calls.get(&n)
		else {
			return;
		};
		let writes = self.module_writes(n, written);
		if writes.is_empty() {
			return;
		}
		let start = self.strip_groups(callee);
		let mut pending = Some(writes);
		for &(node, place) in written {
			let Some(root) = self.place_symbol(place) else {
				continue;
			};
			let module = self.is_module_level(root);
			if node != n && !(module && self.within(node, n)) {
				continue;
			}
			// A place's type isn't always known: `pair[1]` of an optional tuple.
			let ty = self
				.place_type(place)
				.unwrap_or_else(|| self.a.symbols.symbol(root).ty);
			if !self.s.types.may_carry_task(ty) {
				continue;
			}
			if let Some(writes) = pending.take() {
				self.add_task(
					start,
					Borrow {
						writes,
						..Borrow::default()
					},
				);
			}
			if module {
				self.hold_starts(&[start], None, true);
				return;
			}
			self.tasks.assigned.entry(root).or_default().push(start);
			self.hold_starts(&[start], self.stored_scope(root), true);
		}
	}

	/// A function created over locals may move their tasks out when it is
	/// called: the placed tasks of the captured locals are held outside (a
	/// store into one made later is too: `hold_stored`).
	pub(crate) fn hold_captured_tasks(&mut self, closure: NodeId) {
		let Some(info) = self.a.functions.get(&closure) else {
			return;
		};
		if !self.body.flow.tasks.is_empty() {
			self.hold_outside(self.tasks_from(Vec::new(), info.captures.clone()));
		}
	}

	/// The placed tasks among `starts` are held outside the function.
	fn hold_outside(&mut self, starts: Vec<NodeId>) {
		for start in starts {
			if let Some(borrow) = self.tasks.borrows.get_mut(&start)
				&& matches!(borrow.holder, Holder::Scope(_))
			{
				borrow.holder = Holder::Outside;
			}
		}
	}

	/// Where the value of `node` (a block's last statement, a loop) goes:
	/// held by `scope`, the scope around, when the code there stores it (a
	/// declaration, an assignment), maybe through a group, a `do`, a branch
	/// or a block's value; outside otherwise (a call's argument, an operand:
	/// not followed).
	fn arrival(&self, mut node: NodeId, scope: Option<ScopeId>) -> Option<ScopeId> {
		while let Some(parent) = self.parent(node) {
			match self.view(parent) {
				View::Declaration { .. } => return scope,
				View::Assignment { value, .. } if value == Some(node) => return scope,
				View::Group(_) | View::Do(_) | View::Loop(_) => {}
				View::If { condition, .. } if condition != node => {}
				View::When { subject, .. } if subject != node => {}
				View::Block { statements } if statements.last() == Some(node) => {}
				_ => return None,
			}
			node = parent;
		}
		None
	}

	/// A local declared with a value: a store into its root.
	pub(crate) fn task_declared(&mut self, symbol: SymbolId, value: NodeId) {
		self.hold_stored(value, symbol);
	}

	/// The tasks of `value` stored into a place of `root`: held by its scope
	/// if it is a `let` or `mutable` local that may carry a task (whose
	/// tasks `tasks_from` follows) and owns what it holds, outside the
	/// function otherwise (a parameter, a capture, a module value, a value
	/// holding a reference or a synchronization handle: a guard stores into
	/// its mutex, a channel's copies share it).
	fn hold_stored(&mut self, value: NodeId, root: SymbolId) {
		self.hold_tasks(value, self.stored_scope(root), true);
	}

	fn stored_scope(&self, root: SymbolId) -> Option<ScopeId> {
		let declared = self.a.symbols.symbol(root);
		let followed = matches!(declared.kind, SymbolKind::Let | SymbolKind::Mutable)
			&& self.s.types.may_carry_task(declared.ty)
			&& !self.s.types.may_share_storage(declared.ty)
			&& self.is_function_local(root)
			// a function capturing it may move its tasks out when called
			&& !(self.a.functions.values()).any(|info| info.captures.contains(&root));
		followed.then_some(declared.scope)
	}

	/// The name of the task started at `start`, for messages.
	fn task_label(&self, start: NodeId) -> String {
		match self.tasks.labels.get(&start) {
			Some(&name) => format!("`{}`", self.tree.name(name)),
			None => format!("the task started on line {}", self.line_of(start)),
		}
	}

	/// A write of `place` (an assignment, a call's effect): the started
	/// call being checked collects it; a pending task that uses the place
	/// forbids it (`REF013`).
	pub(crate) fn task_write(&mut self, place: PlaceId, n: NodeId) {
		if let Some(collected) = &mut self.tasks.collected {
			collected.push(place);
		}
		self.tasks.written.push((n, place));
		if self.body.flow.tasks.is_empty() {
			return;
		}
		let pending = self.body.flow.tasks.clone();
		for start in pending {
			let Some(borrow) = self.tasks.borrows.get(&start) else {
				continue;
			};
			let overlaps = |used: &PlaceId| self.may_overlap(*used, place);
			let read = borrow.reads.iter().chain(&borrow.writes).any(overlaps);
			let modified = borrow.writes.iter().any(overlaps);
			let cycle: Vec<CycleParameter> = (borrow.cycle.iter())
				.filter(|argument| overlaps(&argument.place))
				.map(|argument| argument.parameter)
				.collect();
			if !read && cycle.is_empty() {
				continue;
			}
			// A direct assignment also checks the target as a read.
			// Report both conflicts at that name so the flow emits one error.
			let n = match self.view(n) {
				View::Assignment { target, .. } | View::CompoundAssignment { target, .. } => target,
				_ => n,
			};
			let text = self.place_text(place);
			let task = self.task_label(start);
			// a call into a cycle reads it if its parameter turns out used
			for parameter in cycle {
				let message = format!(
					"`{text}` is read by {task}, which may still run: await it (or cancel it) first"
				);
				let diagnostic = self.diagnostic(&REF013, n, message);
				let condition = Some(Condition::Cycle(parameter, ResultBorrow::Reads));
				self.report_when(None, diagnostic, condition);
			}
			if !read {
				continue;
			}
			let verb = if modified { "modified" } else { "read" };
			let message = format!(
				"`{text}` is {verb} by {task}, which may still run: await it (or cancel it) first"
			);
			let diagnostic = self.diagnostic(&REF013, n, message);
			self.report_flow(diagnostic);
			return;
		}
	}

	/// The read of a local: a pending task that modifies it forbids it
	/// (`REF013`; through a call into a cycle, if its parameter turns out
	/// modified).
	pub(crate) fn task_read(&mut self, n: NodeId, symbol: SymbolId) {
		if self.body.flow.tasks.is_empty() {
			return;
		}
		let pending = self.body.flow.tasks.clone();
		for start in pending {
			let Some(borrow) = self.tasks.borrows.get(&start) else {
				continue;
			};
			let designates = |place: &PlaceId| self.place_symbol(*place) == Some(symbol);
			let modified = borrow.writes.iter().any(designates);
			let cycle: Vec<CycleParameter> = (borrow.cycle.iter())
				.filter(|argument| designates(&argument.place))
				.map(|argument| argument.parameter)
				.collect();
			if !modified && cycle.is_empty() {
				continue;
			}
			let name = self.tree.text(n.index()).to_string();
			let task = self.task_label(start);
			let message = format!(
				"`{name}` is modified by {task}, which may still run: await it (or cancel it) first"
			);
			for parameter in cycle {
				let diagnostic = self.diagnostic(&REF013, n, message.clone());
				let condition = Some(Condition::Cycle(parameter, ResultBorrow::Modifies));
				self.report_when(None, diagnostic, condition);
			}
			if modified {
				let diagnostic = self.diagnostic(&REF013, n, message);
				self.report_flow(diagnostic);
				return;
			}
		}
	}

	/// A local array stays fresh if its only uses before the join
	/// push fresh tasks. Passing it on could have cancelled an element.
	fn fresh_pushes(&mut self, symbol: SymbolId, here: NodeId) -> bool {
		let Some(uses) = self.tasks.array_uses.get(&symbol).cloned() else {
			return false;
		};
		uses.into_iter().filter(|&node| node != here).all(|node| {
			if let Some(callee) = self.parent(node)
				&& matches!(self.view(callee), View::Access { target, .. } if target == node)
				&& let Some(call) = self.parent(callee)
				&& self.builtin_path(call, callee) == Some("Array#push")
				&& let [item] = self.call_arguments(call).as_slice()
				&& matches!(self.s.types.kind(self.type_of(*item)), TypeKind::Task(..))
			{
				return self.fresh_task(*item);
			}
			false
		})
	}

	/// Whether the task `n` gives is fresh (A11): made in the function's own
	/// flow (`start`, a `let` of one, a block, `if` or loop value, a direct
	/// call of a function whose result is fresh) and reached by no `cancel()`
	/// of the flow. Every other task is received: it may have been cancelled.
	pub(super) fn fresh_task(&mut self, n: NodeId) -> bool {
		let n = self.strip_groups(n);
		let tree = std::sync::Arc::clone(&self.tree);
		match crate::syntax::view(&tree, n) {
			View::Start(_) => true,
			View::Array { items } => items.iter().all(|item| self.fresh_task(item)),
			View::Name(_) => match self.a.resolution(n) {
				// a local of the code around: its flow's cancels are not this one's
				Resolution::Local(symbol)
					if !self.body.flow.cancelled.contains(&symbol)
						&& !self.is_outer_value(symbol) =>
				{
					let data = self.a.symbols.symbol(symbol);
					let collection = matches!(self.s.types.kind(data.ty), TypeKind::Collection(..));
					match (data.kind, self.view(data.decl_node)) {
						(
							kind @ (SymbolKind::Let | SymbolKind::Mutable),
							View::Declaration {
								value: Some(value), ..
							},
						) => {
							(if collection {
								self.fresh_pushes(symbol, n)
							} else {
								kind == SymbolKind::Let
							}) && self.fresh_task(value)
						}
						_ => false,
					}
				}
				_ => false,
			},
			View::Do(body) => self.fresh_task(body),
			View::Block { statements } => {
				statements.last().is_some_and(|last| self.fresh_task(last))
			}
			View::If {
				then_body,
				else_body: Some(else_body),
				..
			} => self.fresh_task(then_body) && self.fresh_task(else_body),
			// the value of an awaited call; that of a task's task is received
			View::Await(operand) => {
				(self.a.awaits.get(&n)).is_some_and(|info| info.kind != AwaitKind::Task)
					&& matches!(self.view(self.strip_groups(operand)), View::Call { .. })
					&& self.fresh_task(operand)
			}
			View::Call { callee, .. } => match self.builtin_path(n, callee) {
				// the task and pool built-ins make a task; a collection's hand one back
				Some(path) => path.starts_with("Task") || path.starts_with("WorkerPool"),
				None => {
					let ty = self.optional_callable_type(callee);
					self.signature_of(ty).is_some_and(|sig| {
						sig.fresh && matches!(self.s.types.kind(sig.ret), TypeKind::Task(..))
					}) && self.direct_reference_callee(callee)
				}
			},
			_ => self.a.loop_results.get(&n).cloned().is_some_and(|breaks| {
				!breaks.is_empty() && breaks.into_iter().all(|value| self.fresh_task(value))
			}),
		}
	}

	/// The value of a function: a task it returns can't use the function's
	/// locals, which are destroyed when it returns (`CONC018`); the
	/// parameters it borrows are the function's fact (`result_borrows`).
	pub(crate) fn task_returned(&mut self, value: NodeId) {
		if matches!(self.s.types.kind(self.type_of(value)), TypeKind::Task(..)) {
			let fresh = self.fresh_task(value);
			if let Some(cx) = self.body.functions.last_mut() {
				cx.ref_fresh &= fresh;
			}
		}
		if let Some(scope) = self.body.functions.last().map(|cx| cx.scope) {
			self.hold_tasks(value, None, false);
			self.task_leaves(value, Some(scope), Exit::Function);
		}
	}

	/// A task stored into `places` (an assignment, a built-in that keeps its
	/// argument): what it borrows must outlive the destination. A value
	/// in the same scope must be declared first (reverse destruction order).
	/// A destination outside the function outlives its locals and parameters.
	pub(crate) fn task_stored(&mut self, value: NodeId, places: &[PlaceId]) {
		if !self.s.types.may_carry_task(self.type_of(value)) {
			return;
		}
		let roots: Vec<SymbolId> = (places.iter())
			.filter_map(|&place| self.place_symbol(place))
			.collect();
		// without a root (a temporary guard, a channel a call returns), kept anywhere
		if roots.is_empty()
			&& let Some(outside) = self.outside_scope()
		{
			self.hold_tasks(value, None, false);
			self.task_leaves(value, Some(outside), Exit::Kept);
		}
		for root in roots {
			self.hold_stored(value, root);
			let declared = self.a.symbols.symbol(root);
			if self.s.types.may_carry_task(declared.ty) {
				let starts = self.task_starts(value);
				self.tasks.assigned.entry(root).or_default().extend(starts);
			}
			let inside = match self.stores_outside(root) {
				false => self.scope_inside(declared.scope),
				true => self.outside_scope(),
			};
			self.task_leaves(value, inside, Exit::Store(root));
		}
	}

	/// The scope a task stored outside the function leaves: the function's;
	/// at the top level, the one inside the module's.
	fn outside_scope(&self) -> Option<ScopeId> {
		let module = |id: &ScopeId| self.a.symbols.scope(*id).kind == ScopeKind::Module;
		(self.body.functions.last().map(|cx| cx.scope))
			.or_else(|| self.scope_inside(self.scope_chain(self.body.scope).find(module)?))
	}

	/// Whether a store into `root` reaches a value outside the function: not a local's, or through a
	/// reference or a shared handle (a guard, a channel's copy), whose copies aren't followed.
	fn stores_outside(&self, root: SymbolId) -> bool {
		!self.is_function_local(root)
			|| (self.s.types).may_share_storage(self.a.symbols.symbol(root).ty)
	}

	/// A value that may carry a task leaves `scope` (decision E3l): a value
	/// its tasks borrow that is declared in `scope` is destroyed while they
	/// may still run (`CONC018`). At a function's exit, a parameter of the
	/// function it borrows is recorded (`result_borrows`; through a call of a cycle, an
	/// edge from the callee's parameter); stored outside the function, it may
	/// be destroyed before the destination. A store in the same scope
	/// leaves no scope, but still has to respect destruction order.
	fn task_leaves(&mut self, value: NodeId, scope: Option<ScopeId>, exit: Exit) {
		if !self.s.types.may_carry_task(self.type_of(value)) {
			return;
		}
		let function = self.body.functions.last().map(|cx| cx.scope);
		for start in self.task_starts(value) {
			let Some(borrow) = self.tasks.borrows.get(&start) else {
				// a parameter's tasks leaving where its caller can't see: kept
				let unseen = match exit {
					Exit::Store(root) => {
						(self.s.types).may_share_storage(self.a.symbols.symbol(root).ty)
					}
					exit => exit == Exit::Kept,
				};
				let parameter = self.task_parameters().find(|&(node, _)| node == start);
				if let (true, Some((_, symbol))) = (unseen, parameter) {
					self.task_keeping_parameters.insert(symbol);
				}
				continue;
			};
			// what it uses: through a call into a cycle, with the callee's parameter
			let reads = (borrow.reads.iter()).filter(|place| !borrow.copied.contains(place));
			let used: Vec<(PlaceId, ResultBorrow, Option<CycleParameter>)> = (reads)
				.map(|&place| (place, ResultBorrow::Reads, None))
				.chain(
					borrow
						.writes
						.iter()
						.map(|&place| (place, ResultBorrow::Modifies, None)),
				)
				.chain(borrow.cycle.iter().map(|argument| {
					(
						argument.place,
						ResultBorrow::Modifies,
						Some(argument.parameter),
					)
				}))
				.collect();
			// A forwarded requirement is a fact of the function. A provided
			// one must stay inside the block that provides it.
			let outside = exit == Exit::Kept
				|| matches!(exit, Exit::Store(root) if self.stores_outside(root));
			let kept = outside && (borrow.provided || !borrow.requirements.is_empty());
			let mut required = kept || (borrow.provided && exit == Exit::Function);
			for &argument in &borrow.requirements {
				match argument {
					RequirementArg::Own(key) if exit == Exit::Function => {
						if let Some(cx) = self.body.functions.last() {
							self.tasks
								.result_requirements
								.entry(cx.node)
								.or_default()
								.push(key);
						}
					}
					RequirementArg::Provided(node) => {
						required |= exit == Exit::Function
							|| self.body.provides.iter().any(|provider| {
								provider.node == node
									&& self.scope_chain(provider.scope).any(|id| Some(id) == scope)
							});
					}
					_ => {}
				}
			}
			let mut dying: Vec<(SymbolId, Option<CycleParameter>)> = Vec::new();
			for (place, used, condition) in used {
				let Some(symbol) = self.place_symbol(place) else {
					continue;
				};
				let data = self.a.symbols.symbol(symbol);
				// Changing module storage by name is an effect, not a loan.
				// An argument that borrows it also appears among the reads.
				if used == ResultBorrow::Modifies
					&& condition.is_none()
					&& self.a.symbols.scope(data.scope).kind == ScopeKind::Module
				{
					continue;
				}
				let parameter = Some(data.scope) == function
					&& matches!(
						data.kind,
						SymbolKind::Parameter { .. } | SymbolKind::SelfParameter
					);
				if parameter && exit == Exit::Function {
					match condition {
						Some((callee, low)) => self.tasks.cycle_edges.push((callee, symbol, low)),
						None => {
							let recorded = self.result_borrows.entry(symbol).or_insert(used);
							*recorded = (*recorded).max(used);
						}
					}
				} else if scope.is_some_and(|id| self.is_local_of(symbol, id))
					|| matches!(exit, Exit::Store(root) if {
						let holder = self.a.symbols.symbol(root);
						data.scope == holder.scope
							&& data.name_span.start > holder.name_span.start
							&& self.body.flow.tasks.contains(&start)
					})
					|| (parameter
						&& match exit {
							Exit::Store(root) => self.stores_outside(root),
							exit => exit == Exit::Kept,
						})
					// out of the function, over a capture: the facts speak of
					// parameters only
					|| (scope == function && self.is_capture(symbol))
				{
					dying.push((symbol, condition));
				}
			}
			if dying.is_empty() && required {
				let (what, destroyed) = match kept {
					true => ("a", "while what the task is given to may keep it anywhere"),
					false => ("a provided", "when its block ends"),
				};
				let message = format!(
					"this task outlives a value it uses: {what} requirement, destroyed {destroyed}; {OWNED_TASK_VALUES}"
				);
				self.refuse_escape(start, start, message, None);
			}
			// every value it may use: one condition doesn't stand for another
			for (symbol, condition) in dying {
				let (destroyed, fix) = match exit {
					_ if self.is_capture(symbol) => (
						"with the code around this function (a capture)".into(),
						"give it to the function as a parameter, or start the task where it is declared",
					),
					Exit::Function => ("when the function returns".into(), OWNED_TASK_VALUES),
					Exit::Kept => (
						"while what the task is given to may keep it anywhere".into(),
						OWNED_TASK_VALUES,
					),
					Exit::Block => ("at the end of its block".into(), AWAIT_IN_BLOCK),
					Exit::Store(root) => (
						format!(
							"before the task stored through `{}`",
							self.symbol_name(root)
						),
						AWAIT_BEFORE_STORE,
					),
				};
				let name = self.symbol_name(symbol);
				let message = format!(
					"this task outlives a value it uses: `{name}`, destroyed {destroyed}; {fix}"
				);
				self.refuse_escape(start, start, message, condition);
			}
		}
	}

	/// `break value` of a task: it leaves the scopes inside the loop's.
	pub(crate) fn task_breaks(&mut self, value: NodeId) {
		let Some((outer, node)) = self.body.loops.last().map(|cx| (cx.scope, cx.node)) else {
			return;
		};
		self.hold_tasks(value, self.arrival(node, Some(outer)), false);
		if let Some(inside) = self.scope_inside(outer) {
			self.task_leaves(self.strip_groups(value), Some(inside), Exit::Block);
		}
	}

	/// The scope inside `outer` that holds the current one (`None`: the
	/// current one is `outer`, or not inside it).
	fn scope_inside(&self, outer: ScopeId) -> Option<ScopeId> {
		let mut current = self.body.scope;
		loop {
			let parent = self.a.symbols.scope(current).parent?;
			if parent == outer {
				return Some(current);
			}
			current = parent;
		}
	}

	/// Whether a symbol is a local of the function being walked (everything
	/// is, at the top level).
	pub(crate) fn is_function_local(&self, symbol: SymbolId) -> bool {
		match self.body.functions.last() {
			Some(cx) => self.is_local_of(symbol, cx.scope),
			None => true,
		}
	}

	/// Whether a symbol is a value of a scope around the function being
	/// walked (a local or a parameter it captures, a local of a block of the
	/// top level): not a module value.
	fn is_capture(&self, symbol: SymbolId) -> bool {
		let scope = self.a.symbols.symbol(symbol).scope;
		matches!(
			self.a.symbols.scope(scope).kind,
			ScopeKind::Block | ScopeKind::Function
		) && (self.body.functions.last())
			.is_some_and(|cx| self.scope_chain(cx.scope).skip(1).any(|id| id == scope))
	}

	/// Whether a symbol is a local of the function whose scope is `scope`
	/// (not a parameter, nor a module-level value).
	fn is_local_of(&self, symbol: SymbolId, scope: crate::ids::ScopeId) -> bool {
		let data = self.a.symbols.symbol(symbol);
		if matches!(
			data.kind,
			SymbolKind::Parameter { .. }
				| SymbolKind::SelfParameter
				| SymbolKind::Requirement { .. }
				| SymbolKind::Function
				| SymbolKind::Type
				| SymbolKind::Namespace
		) {
			return false;
		}
		let mut current = Some(data.scope);
		while let Some(id) = current {
			if id == scope {
				return true;
			}
			let scope_data = self.a.symbols.scope(id);
			if matches!(scope_data.kind, ScopeKind::Module | ScopeKind::Namespace) {
				return false;
			}
			current = scope_data.parent;
		}
		false
	}

	/// `CONC019`: a worker's handle stopped while a started call is pending.
	pub(super) fn check_worker_stop(&mut self, n: NodeId, callee: NodeId) {
		let View::Access { target, .. } = self.view(self.strip_groups(callee)) else {
			return;
		};
		let Some(handle) = self.read_local(target) else {
			return;
		};
		let pending = self.body.flow.tasks.clone();
		for start in pending {
			let uses = self.tasks.borrows.get(&start).is_some_and(|borrow| {
				borrow
					.reads
					.iter()
					.any(|&place| self.place_symbol(place) == Some(handle))
			});
			if uses && self.reported_once.insert((n, CONC019.id)) {
				let task = self.task_label(start);
				let message = format!(
					"the worker is used by {task}, a call that may still be pending: await it (or cancel it) before stopping the worker"
				);
				let diagnostic = self.diagnostic(&CONC019, n, message);
				self.report_flow(diagnostic);
				return;
			}
		}
	}

	/// `CONC019`: `start worker.method()` of a method that `mutates self` on
	/// a handle that isn't `mutable`.
	pub(super) fn check_worker_start(&mut self, n: NodeId, call: NodeId) {
		let View::Call { callee, .. } = self.view(call) else {
			return;
		};
		let callee = self.strip_groups(callee);
		let View::Access { target, .. } = self.view(callee) else {
			return;
		};
		if !matches!(
			self.s.types.kind(self.type_of(self.strip_groups(target))),
			TypeKind::Sync(SyncKind::Worker, _)
		) {
			return;
		}
		let Some(handle) = self.read_local(target) else {
			return;
		};
		if self.a.symbols.symbol(handle).kind.is_assignable() {
			return;
		}
		let mutates = self
			.signature_of(self.type_of(callee))
			.is_some_and(|sig| sig.effects != crate::ids::EffectSetId::EMPTY);
		if mutates && self.reported_once.insert((n, CONC019.id)) {
			let diagnostic = self.diagnostic(
				&CONC019,
				n,
				"this worker method `mutates self`, so the worker's handle must be `mutable`: declare it with `mutable`",
			);
			self.report(diagnostic);
		}
	}
}

/// What a kept task uses until it ends.
#[derive(Clone, Debug, Default)]
pub(crate) struct Borrow {
	/// The places it reads (its arguments, the locals a `start do` uses).
	reads: Vec<PlaceId>,
	/// The places its effects change.
	writes: Vec<PlaceId>,
	/// A `start do` in this task uses a provided requirement.
	provided: bool,
	/// The requirements this task or a task it owns still uses.
	requirements: Vec<RequirementArg>,
	/// The places of its loaded arguments (numbers…), copied when it
	/// starts: read until it ends, but they can't die before it.
	copied: Vec<PlaceId>,
	/// A call into a cycle not yet settled: the arguments it may use.
	cycle: Vec<CycleArgument>,
	/// The longest-lived value that may hold it: its borrows end with it.
	holder: Holder,
}

/// What holds a kept task (`Walker::hold_tasks`); it only rises.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Holder {
	/// Nothing yet (a temporary given to a call): it never ends by scope.
	#[default]
	Unplaced,
	/// A value declared in this scope: it ends with the scope.
	Scope(ScopeId),
	/// A value outside the function (a parameter, a module value, the
	/// function's result).
	Outside,
}

/// The fixes of `CONC018` at each exit (`Walker::task_leaves`).
const OWNED_TASK_VALUES: &str =
	"give the task values it owns (`start do { … }` declaring them), or copies";
const AWAIT_IN_BLOCK: &str =
	"await the task inside the block, or declare what it uses outside the block";
const AWAIT_BEFORE_STORE: &str =
	"declare what the task uses before its holder, or await it instead of storing it";

/// An argument of a call into a cycle of functions not yet settled (E3l):
/// the call's task uses it if the callee's parameter turns out used.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CycleArgument {
	place: PlaceId,
	/// The callee's parameter, and where its cycle settles.
	parameter: CycleParameter,
}

/// Where a task value leaves a scope (`Walker::task_leaves`).
#[derive(Copy, Clone, PartialEq, Eq)]
enum Exit {
	/// A function's value or `return`.
	Function,
	/// A block's value.
	Block,
	/// A store into a place of this root.
	Store(SymbolId),
	/// Given to what may keep it anywhere: an argument of a function value,
	/// a store into a destination without a root.
	Kept,
}
