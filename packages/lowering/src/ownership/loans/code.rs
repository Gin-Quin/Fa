//! What the loans of tasks and observers need to know about the code of a function: where each
//! name leads and how long it lasts.

use std::collections::{BTreeMap, BTreeSet};

use fa_ir::{
	Block, Callee, FunctionId, LocalId, ModuleId, Operand, Ownership, PathStep, Place, Program,
	Record, Statement, Type, Value,
};
use rustc_hash::FxHashMap as HashMap;

use super::super::flow::{Flow, Point};
use super::super::places::is_derived;
use super::super::value;
use super::conversions::Conversions;
use super::derived::operands;
use crate::reactivity::Reach;

/// The owner of a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Root {
	Local(LocalId),
	Module(ModuleId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Step {
	Field(usize),
	/// An item, or the value of an optional or of another union. A change above can take it away.
	Content,
	/// The items of a slice.
	Slice,
	/// A new item, which leaves the others in their place.
	Added,
	/// The item at the position of the counter of a parallel loop: each round has its own. A slice
	/// starts at another item, so the name of this one counts too.
	Round(LocalId, Option<LocalId>),
}

impl Step {
	fn is_content(self) -> bool {
		matches!(self, Self::Content | Self::Slice | Self::Round(..))
	}

	/// The same step for the callers, who don't have the counter.
	fn seen_outside(self) -> Self {
		match self {
			Self::Round(..) => Self::Content,
			_ => self,
		}
	}
}

/// An owner, or a part of it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Spot {
	pub root: Root,
	pub path: Vec<Step>,
	/// Whether it is the place where the path leads, and not some part of this place.
	is_exact: bool,
	/// Whether it always holds one number, one text or one Boolean.
	is_plain: bool,
	pub reach: Reach,
}

/// The longest path of a place. What is further down counts as some part of this one: functions that
/// go down a tree, each one through another, would otherwise name more places at each step.
const MAXIMUM_STEPS: usize = 8;

impl Spot {
	pub fn whole(root: Root) -> Self {
		Self {
			root,
			path: Vec::new(),
			is_exact: true,
			is_plain: false,
			reach: Reach::Beside,
		}
	}

	pub fn is_whole(&self) -> bool {
		self.is_exact && self.path.is_empty()
	}

	pub fn overlaps(&self, other: &Self) -> bool {
		self.root == other.root && self.shares(other)
	}

	/// Whether both paths can lead to a common part, each one from the same owner.
	fn shares(&self, other: &Self) -> bool {
		let mut steps = self.path.iter().zip(&other.path);
		steps.all(|steps| !matches!(steps, (Step::Field(one), Step::Field(other)) if one != other))
	}

	/// Whether a change of this part can take away another part of the same owner.
	pub fn removes(&self, part: &Self) -> bool {
		let below = part.path.get(self.path.len()..).unwrap_or_default();
		let holds_part = !part.is_exact || below.iter().any(|step| step.is_content());
		let takes = !self.is_plain && self.path.last() != Some(&Step::Added);
		self.shares(part) && holds_part && takes
	}

	/// Whether a change can take the place away while its owner stays.
	pub fn can_be_removed(&self) -> bool {
		!self.is_exact || self.path.iter().any(|step| step.is_content())
	}

	/// The path to the first item of this round. Those of two rounds are never the same place.
	pub fn round(&self, counter: LocalId) -> Option<Vec<Step>> {
		let mut steps = self.path.iter();
		let end = steps.position(|step| matches!(step, Step::Round(own, _) if *own == counter))?;
		let above = self.path[..end].iter().map(|step| step.seen_outside());
		Some(above.chain([self.path[end]]).collect())
	}

	/// The same place for the callers.
	pub fn seen_outside(mut self) -> Self {
		(self.path.iter_mut()).for_each(|step| *step = step.seen_outside());
		self
	}

	/// Whether the other place is inside this one.
	pub fn is_above(&self, other: &Self) -> bool {
		self.is_exact && self.shares(other) && self.path.len() < other.path.len()
	}

	/// What the place holds now: a change of the place takes it away.
	pub fn content(self) -> Self {
		self.part(Step::Content)
	}

	/// The item that a collection receives.
	pub fn added(self) -> Self {
		self.part(Step::Added)
	}

	fn part(mut self, step: Step) -> Self {
		self.path.extend(self.is_exact.then_some(step));
		self
	}

	/// The part of this place that has the other path from a place of the same type.
	pub fn join(mut self, part: &Self) -> Self {
		self.reach = match self.reach {
			Reach::Around if !part.path.is_empty() => part.reach,
			reach => reach.max(part.reach),
		};
		if self.is_exact {
			let below = part.path.iter().map(|step| step.seen_outside());
			self.path.extend(below);
			self.is_exact = part.is_exact && self.path.len() <= MAXIMUM_STEPS;
			self.path.truncate(MAXIMUM_STEPS);
		}
		self.is_plain = part.is_plain;
		self
	}

	/// The same for a function that calls itself. It can go down a value without end, so nothing says
	/// which part of the place it is.
	pub fn join_any(mut self, part: &Self) -> Self {
		if self.path.is_empty() || part.path.is_empty() {
			return self.join(part);
		}
		self.is_exact = false;
		self.is_plain = part.is_plain;
		self.reach = self.reach.max(part.reach);
		self
	}

	/// This place as the value of another type: a member of the union that it holds, or else a
	/// value that numbers its fields differently.
	fn narrow(mut self, from: Option<&Type>, to: &Type) -> Self {
		// The other type can hide which fields are `state` fields, so all of them count.
		if self.reach == Reach::Around && from.is_none_or(|from| !to.has_states_of(from)) {
			self.reach = Reach::Inside;
		}
		if self.is_exact && from != Some(to) {
			self.is_exact = from.is_some_and(|from| from.alternatives().contains(to));
			return self.content();
		}
		self
	}

	/// The part of the place at the end of these steps. `slice` is the place when it is a slice.
	fn enter(
		mut self,
		ty: &Type,
		steps: &[PathStep],
		mut slice: Option<LocalId>,
		counters: &BTreeMap<LocalId, LocalId>,
	) -> Self {
		let mut ty = ty.unfold();
		let mut is_viewed = false;
		for step in steps {
			let is_union = matches!(ty, Type::Union(_));
			if enters_state(step, ty) {
				self.reach = Reach::Inside;
			}
			let selected = step.resolve(ty).filter(|_| self.is_exact);
			let part = match step {
				PathStep::Position(position) => Some(Step::Field(*position)),
				PathStep::Index(Operand::Place(Place { local, path }))
				| PathStep::Byte(Operand::Place(Place { local, path }))
					if path.is_empty() && !is_viewed && counters.contains_key(local) =>
				{
					Some(Step::Round(counters[local], slice))
				}
				PathStep::Index(_) | PathStep::Byte(_) | PathStep::Contents => Some(Step::Content),
				PathStep::View(_) => Some(Step::Slice),
				PathStep::AsArray | PathStep::AsSet | PathStep::AsMap => None,
				PathStep::Shared { .. } => {
					self.is_exact = false;
					break;
				}
			};
			let Some((_, next)) = selected else {
				self.is_exact = false;
				break;
			};
			// The bounds of a slice without a name can depend on the round.
			is_viewed = matches!(step, PathStep::View(_));
			slice = slice.filter(|_| part.is_none());
			self.path.extend(is_union.then_some(Step::Content));
			self.path.extend(part);
			ty = next.unfold();
		}
		self
	}
}

/// Whether the step leads into a `state` field.
fn enters_state(step: &PathStep, ty: &Type) -> bool {
	let is_state = |field: Option<(Record, usize)>| {
		field.is_some_and(|(record, index)| record.fields[index].is_state)
	};
	match step {
		PathStep::Position(position) => is_state(ty.field_step(*position)),
		PathStep::Shared { tags, name } => {
			(tags.iter()).any(|tag| is_state(ty.tagged_field(tag, name)))
		}
		_ => false,
	}
}

/// The statements during which a local exists.
#[derive(Clone, Copy, Default)]
struct Scope {
	block: (Point, Point),
	declared: Point,
	end: Point,
}

/// A closure with the places or the values that it captured.
pub(super) type Closure<'ir> = (FunctionId, &'ir [Operand]);

pub(super) struct Code<'ir> {
	pub program: &'ir Program,
	pub function: &'ir fa_ir::Function,
	/// Whether the program has a parallel loop.
	pub has_rounds: bool,
	/// Whether the program uses the function as a value.
	pub is_value: bool,
	pub flow: Flow<'ir>,
	/// The functions that call each other with this one, when it can call itself.
	pub cycle: Option<usize>,
	/// The place that each local names.
	spots: Vec<Spot>,
	/// The type of this place. The name can have the optional of this type: no value is there then.
	stored: Vec<&'ir Type>,
	/// Whether each local names or selects a slice. The bounds of one that has a name are its own.
	slices: Vec<bool>,
	/// The other parameters that the derived value of a parameter reads.
	pub sources: BTreeMap<LocalId, BTreeSet<LocalId>>,
	/// The local of the entry or of a test that holds each value of the modules.
	exposed: HashMap<ModuleId, LocalId>,
	modules: HashMap<LocalId, ModuleId>,
	conversions: Conversions<'ir>,
	closures: Vec<Option<Closure<'ir>>>,
	scopes: Vec<Scope>,
	/// Those of the parallel loops, each one under its own name and under those of its copies.
	counters: BTreeMap<LocalId, LocalId>,
	/// The owners of the functions that another one can replace.
	pub replaced: BTreeSet<LocalId>,
	/// The names that `reuse` gives to another item.
	renamed: BTreeSet<LocalId>,
	/// The parameters that a closure captures as places, and not as values.
	pub borrows: BTreeSet<LocalId>,
	/// Whether the type of each local has a `state` field.
	holds_state: Vec<bool>,
	/// What [`handles`] gives for the type of each local.
	handles: Vec<usize>,
}

impl<'ir> Code<'ir> {
	pub fn new(
		program: &'ir Program,
		function: &'ir fa_ir::Function,
		cycle: Option<usize>,
		contents: &mut Contents,
	) -> Self {
		let count = function.locals.len();
		let held = function.locals.iter();
		let (handles, holds_state) = held.map(|local| contents.of(&local.value_type)).unzip();
		let own = |local| Spot::whole(Root::Local(LocalId(local as u32)));
		let flow = Flow::new(program, function);
		let renamed = flow.steps.iter().filter_map(|step| match step {
			Statement::Reborrow { local, .. } => Some(*local),
			_ => None,
		});
		let mut code = Self {
			program,
			function,
			has_rounds: false,
			is_value: false,
			counters: BTreeMap::new(),
			replaced: BTreeSet::new(),
			renamed: renamed.collect(),
			borrows: BTreeSet::new(),
			holds_state,
			handles,
			conversions: Conversions::new(function, &flow),
			flow,
			cycle,
			spots: (0..count).map(own).collect(),
			stored: (function.locals.iter())
				.map(|local| &local.value_type)
				.collect(),
			slices: (function.locals.iter().enumerate())
				.map(|(local, declared)| {
					local < function.parameter_count && selects_items(declared)
				})
				.collect(),
			sources: BTreeMap::new(),
			exposed: HashMap::default(),
			modules: HashMap::default(),
			closures: vec![None; count],
			scopes: vec![Scope::default(); count],
		};
		let end = code.scopes(&function.body, &mut 0);
		code.scopes[..function.parameter_count].fill(Scope {
			block: (0, end),
			declared: 0,
			end,
		});
		code.end_transfers();
		code.counters = code.counters();
		code
	}

	/// Finds what each local names, when these functions return a slice.
	pub fn follow_names(&mut self, slicing: &BTreeSet<usize>) {
		for step in 0..self.flow.steps.len() {
			let statement = self.flow.steps[step];
			if let Statement::Declare {
				local,
				value: Some(value),
			}
			| Statement::Assign {
				place: Place { local, .. },
				value,
			} = statement
				&& let Type::Selection(_) = self.function.local(*local).value_type
			{
				self.slices[local.index()] |= self.selects_slice(value, slicing);
			}
			match statement {
				Statement::Expose { local, module } => {
					self.exposed.insert(*module, *local);
					self.modules.insert(*local, *module);
				}
				Statement::Declare {
					local,
					value: Some(Value::Module(module)),
				} => self.spots[local.index()] = Spot::whole(Root::Module(*module)),
				Statement::Declare {
					local,
					value: Some(Value::Closure(function, captures)),
				} => self.closures[local.index()] = Some((*function, captures)),
				// Another name of a function shares what it captured.
				Statement::Declare {
					local,
					value: Some(Value::Use(Operand::Place(place))),
				} if self.function.local(*local).ownership == Ownership::View
					|| matches!(self.function.local(*local).value_type, Type::Function(_)) =>
				{
					self.alias(*local, place);
				}
				Statement::Borrow { local, place, .. } => {
					self.alias(*local, place);
					self.slices[local.index()] = self.is_slice(place);
				}
				Statement::Resolve {
					local,
					owner,
					selection,
					..
				} => {
					let owner_type = owner.value_type(self.function);
					let selected = selection.place().and_then(|p| p.value_type(self.function));
					if let Some(Type::Selection(selection)) = selected {
						self.stored[local.index()] = &selection.item;
					}
					let ty = self.stored[local.index()];
					let mut paths = Vec::new();
					if let Some(owner_type) = owner_type {
						paths_to(ty, owner_type, &mut Vec::new(), &mut paths);
					}
					let mut part = Spot {
						root: Root::Local(*local),
						is_exact: paths.len() == 1,
						is_plain: false,
						reach: Reach::Beside,
						path: paths.pop().filter(|_| paths.is_empty()).unwrap_or_default(),
					};
					if selection.place().is_some_and(|place| self.is_slice(place)) {
						part.path.push(Step::Slice);
						self.slices[local.index()] = true;
					}
					self.spots[local.index()] = self.spot(owner).join(&part);
				}
				Statement::Assign { place, .. } => self.replace_function(place),
				_ => {}
			}
			(self.lent_to_change(statement).into_iter())
				.for_each(|place| self.replace_function(place));
		}
	}

	/// The places that a closure or a call can change.
	fn lent_to_change(&self, statement: &'ir Statement) -> Vec<&'ir Place> {
		let captured = match value(statement) {
			Some(Value::Closure(id, _)) => Some(self.program.function(*id).parameters()),
			_ => None,
		};
		let inputs = statement.inputs().iter().enumerate();
		let lent = inputs.filter(|&(input, _)| {
			let mode = captured.map(|captured| captured[input].ownership);
			mode.unwrap_or_else(|| self.mode(statement, input)) == Ownership::Mutable
		});
		lent.flat_map(|(_, operand)| self.lent(operand)).collect()
	}

	/// The counters of the parallel loops, and the locals that only hold a copy of one: a test of
	/// an index makes some.
	fn counters(&self) -> BTreeMap<LocalId, LocalId> {
		let counters = self.flow.steps.iter().filter_map(|step| match step {
			Statement::Loop { parallel, .. } => Some(parallel.as_ref()?.counter),
			_ => None,
		});
		let mut counters: BTreeMap<_, _> = counters.map(|counter| (counter, counter)).collect();
		if counters.is_empty() {
			return counters;
		}
		// What each local receives, or `None` for any other value.
		let mut sources: BTreeMap<_, Vec<_>> = BTreeMap::new();
		for step in &self.flow.steps {
			let renamed = match step {
				Statement::Borrow { place, .. } => Some(place),
				_ => None,
			};
			for place in self.lent_to_change(step).into_iter().chain(renamed) {
				sources.entry(place.local).or_default().push(None);
			}
			let (local, value) = match step {
				Statement::Declare {
					local,
					value: Some(value),
				} => (*local, value),
				Statement::Assign { place, value } if place.path.is_empty() => (place.local, value),
				_ => continue,
			};
			let copied = match value {
				Value::Use(operand) => operand.place().filter(|place| place.path.is_empty()),
				_ => None,
			};
			let copied = copied.map(|place| place.local);
			sources.entry(local).or_default().push(copied);
		}
		loop {
			let known = counters.len();
			for (local, sources) in &sources {
				let mut copied = sources.iter().map(|source| counters.get(source.as_ref()?));
				if let Some(Some(&counter)) = copied.next()
					&& copied.all(|other| other == Some(&counter))
				{
					counters.entry(*local).or_insert(counter);
				}
			}
			if counters.len() == known {
				return counters;
			}
		}
	}

	/// Whether the value of a selection can be a slice.
	fn selects_slice(&self, value: &Value, slicing: &BTreeSet<usize>) -> bool {
		match value {
			Value::Select(Some(selected)) => self.is_slice(&selected.place),
			Value::Use(Operand::Place(place)) => self.is_slice(place),
			Value::Call(call) => match call.callee {
				Callee::Function(id) => slicing.contains(&id.index()),
				Callee::Indirect(local) => match self.closure(&local.into()) {
					Some((_, (id, _))) => slicing.contains(&id.index()),
					None => true,
				},
				Callee::Builtin(_) => false,
			},
			_ => false,
		}
	}

	pub fn returns_slice(&self) -> bool {
		let mut returned = self.flow.steps.iter().filter_map(|step| match step {
			Statement::Return(Some(operand)) => operand.place(),
			_ => None,
		});
		matches!(self.function.result, Type::Selection(_))
			&& returned.any(|place| self.is_slice(place))
	}

	/// The places of the shared parameters of each function that this one creates or calls, from the
	/// parameters of that function.
	pub fn shared_places(&self) -> Vec<(FunctionId, LocalId, Spot)> {
		let mut found = Vec::new();
		for (callee, operands) in self.flow.steps.iter().filter_map(|step| operands(step)) {
			let parameters = self.program.function(callee).parameters();
			let given = operands.iter().zip(parameters).map(|(operand, parameter)| {
				let place = operand.place()?;
				Some(self.given(place, &parameter.value_type))
			});
			let given: Vec<_> = given.collect();
			for (position, (spot, parameter)) in (0..).zip(given.iter().zip(parameters)) {
				let Some(spot) = spot.clone().filter(|_| parameter.is_shared) else {
					continue;
				};
				let is_owner = |given: &Spot| given.is_whole() && given.root == spot.root;
				let mut owners = (0..).map(LocalId).zip(&given);
				let owner = owners.find(|(_, given)| given.as_ref().is_some_and(is_owner));
				let root = match spot.root {
					Root::Module(_) => Some(spot.root),
					Root::Local(_) => owner.map(|(owner, _)| Root::Local(owner)),
				};
				found.extend(root.map(|root| (callee, LocalId(position), Spot { root, ..spot })));
			}
		}
		found
	}

	/// The parameter names this place, whose owner has another name in the function.
	pub fn name(&mut self, parameter: LocalId, spot: Spot) {
		self.spots[parameter.index()] = spot;
	}

	fn alias(&mut self, local: LocalId, place: &Place) {
		let mut ty = &self.function.local(local).value_type;
		if let Some(stored) = self
			.stored(place)
			.filter(|stored| ty.is_optional_of(stored))
		{
			ty = stored;
		}
		self.stored[local.index()] = ty;
		let mut spot = self.given(place, ty);
		if self.renamed.contains(&local) {
			spot = spot.seen_outside();
		}
		self.spots[local.index()] = spot;
	}

	/// Nothing shows any more which function the place holds.
	fn replace_function(&mut self, place: &Place) {
		if let Root::Local(local) = self.spot(place).root {
			self.closures[local.index()] = None;
			self.replaced.insert(local);
		}
	}

	/// The type of the place itself, whatever the name that leads to it.
	fn stored(&self, place: &Place) -> Option<&'ir Type> {
		match place.path.is_empty() {
			true => Some(self.stored[place.local.index()]),
			false => place.value_type(self.function),
		}
	}

	/// The place under a name or a parameter of this type.
	pub fn given(&self, place: &Place, ty: &Type) -> Spot {
		self.spot(place).narrow(self.stored(place), ty)
	}

	/// Whether the place is a slice, whose bounds are those of a local.
	pub fn is_slice(&self, place: &Place) -> bool {
		let is_narrowed = |step: &&PathStep| {
			matches!(step, PathStep::AsArray | PathStep::AsSet | PathStep::AsMap)
		};
		match place.path.iter().rev().find(|step| !is_narrowed(step)) {
			Some(step) => matches!(step, PathStep::View(_)),
			None => self.slices[place.local.index()],
		}
	}

	/// The end of the block, whose statements have the numbers of the flow.
	fn scopes(&mut self, block: &Block, next: &mut Point) -> Point {
		let start = *next;
		let mut declared = Vec::new();
		for statement in &block.statements {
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
					self.scopes(first, next);
					self.scopes(second, next);
				}
				Statement::Loop { body, .. } => {
					self.scopes(body, next);
				}
				Statement::Declare { local, .. } | Statement::Borrow { local, .. } => {
					self.scopes[local.index()].declared = *next;
					declared.push(*local);
				}
				Statement::Drop { local, .. } if declared.contains(local) => {
					self.scopes[local.index()].end = *next;
				}
				_ => {}
			}
			*next += 1;
		}
		for local in declared {
			let scope = &mut self.scopes[local.index()];
			scope.block = (start, *next);
			if scope.end == 0 {
				scope.end = *next;
			}
		}
		*next
	}

	/// A local that always gives its handles away has nothing to drop: it ends there.
	fn end_transfers(&mut self) {
		let mut is_dropped = vec![false; self.scopes.len()];
		for step in &self.flow.steps {
			if let Statement::Defer { local, .. } | Statement::Drop { local, .. } = step {
				is_dropped[local.index()] = true;
			}
		}
		for (point, step) in self.flow.steps.iter().enumerate() {
			for input in step.inputs() {
				if let Operand::Move(place) = input
					&& place.path.is_empty()
					&& !is_dropped[place.local.index()]
					&& self.handles[place.local.index()] > 0
				{
					self.scopes[place.local.index()].end = point;
				}
			}
		}
	}

	pub fn spot(&self, place: &Place) -> Spot {
		let spot = self.spots[place.local.index()].clone();
		let stored = self.stored[place.local.index()];
		let slice = self.slices[place.local.index()].then_some(place.local);
		let mut spot = spot.enter(stored, &place.path, slice, &self.counters);
		let holds = self.stored(place);
		spot.is_plain = holds.is_some_and(|ty| ty.is_scalar() && ty.alternatives().len() == 1);
		if spot.reach != Reach::Inside {
			let holds_state =
				self.holds_state[place.local.index()] && holds.is_none_or(Type::holds_state);
			spot.reach = if holds_state {
				Reach::Around
			} else {
				Reach::Beside
			};
		}
		spot
	}

	/// Whether the local is a place of its own, and not another name.
	pub fn is_owner(&self, local: LocalId) -> bool {
		self.spots[local.index()].root == Root::Local(local)
	}

	/// The entry and the tests have the values of the modules in their own locals.
	pub fn root(&self, root: Root) -> Root {
		match root {
			Root::Module(module) => self
				.exposed
				.get(&module)
				.map_or(root, |&local| Root::Local(local)),
			Root::Local(_) => root,
		}
	}

	/// The value of a module that this root names, if it does.
	pub fn module(&self, root: Root) -> Option<ModuleId> {
		match root {
			Root::Module(module) => Some(module),
			Root::Local(local) => self.modules.get(&local).copied(),
		}
	}

	/// Whether an observer can follow what happens to this part of a value.
	pub fn is_followed(&self, spot: &Spot, codes: &[Self]) -> bool {
		let is_state = |code: &Self, local: LocalId| code.function.local(local).is_state;
		let mut owners = codes.iter();
		spot.reach != Reach::Beside
			|| match self.root(spot.root) {
				Root::Local(local) => is_state(self, local),
				Root::Module(module) => owners.any(|code| {
					let exposed = code.exposed.get(&module);
					exposed.is_some_and(|&local| is_state(code, local))
				}),
			}
	}

	/// The parameter that the place is a part of.
	pub fn parameter_of(&self, place: &Place) -> Option<LocalId> {
		match self.spot(place).root {
			Root::Local(local) if local.index() < self.function.parameter_count => Some(local),
			_ => None,
		}
	}

	/// The parameters that give this function, or those that it captured.
	pub fn parameter_functions(&self, function: &Operand) -> Vec<LocalId> {
		let Some(place) = function.place() else {
			return Vec::new();
		};
		if let Some((_, (_, captures))) = self.closure(place) {
			let captured = captures.iter();
			return captured
				.flat_map(|capture| self.parameter_functions(capture))
				.collect();
		}
		let parameter = self.parameter_of(place).filter(|&parameter| {
			matches!(self.function.local(parameter).value_type, Type::Function(_))
		});
		parameter.into_iter().collect()
	}

	pub fn is_parallel(&self) -> bool {
		!self.counters.is_empty()
	}

	pub fn exposes_modules(&self) -> bool {
		!self.exposed.is_empty()
	}

	/// The local that names the value of a module.
	pub fn name_of(&self, module: ModuleId) -> Option<LocalId> {
		let imported = |spot: &Spot| spot.is_whole() && spot.root == Root::Module(module);
		let imported = self.spots.iter().position(imported);
		let imported = imported.map(|local| LocalId(local as u32));
		self.exposed.get(&module).copied().or(imported)
	}

	/// The closure that the operand names, with the local that holds it.
	pub fn closure(&self, place: &Place) -> Option<(LocalId, Closure<'ir>)> {
		let spot = self.spot(place);
		let Root::Local(local) = spot.root else {
			return None;
		};
		let closure = self.closures[local.index()]?;
		spot.is_whole().then_some((local, closure))
	}

	pub fn root_type(&self, root: Root) -> &'ir Type {
		match root {
			Root::Local(local) => &self.function.local(local).value_type,
			Root::Module(module) => &self.program.modules[module.index()],
		}
	}

	/// Whether the owner keeps a derived value beside the observer that computes it.
	pub fn is_derived(&self, root: Root) -> bool {
		is_derived(self.root_type(root))
	}

	/// Whether the place is in a derived value, and does not have the observer that computes it.
	pub fn is_computed(&self, spot: &Spot) -> bool {
		self.is_derived(spot.root) && spot.path.first() == Some(&Step::Field(0))
	}

	/// Whether a change of the place reaches the callers.
	pub fn is_changeable(&self, root: Root) -> bool {
		match root {
			Root::Local(local) => {
				local.index() < self.function.parameter_count
					&& self.function.local(local).ownership == Ownership::Mutable
			}
			Root::Module(_) => true,
		}
	}

	/// Whether the caller keeps the place of the parameter after the call.
	pub fn is_lent(&self, local: LocalId) -> bool {
		let parameter = self.function.local(local);
		local.index() < self.function.parameter_count
			&& match parameter.ownership {
				Ownership::Mutable => true,
				Ownership::Borrowed => !parameter.value_type.is_scalar() || parameter.is_followed,
				Ownership::Owned | Ownership::View => false,
			}
	}

	pub fn exists_at(&self, local: LocalId, point: Point) -> bool {
		let (start, end) = self.scopes[local.index()].block;
		(start..end).contains(&point)
	}

	/// The end of a block drops the last local first.
	pub fn outlives(&self, local: LocalId, holder: LocalId) -> bool {
		let (used, holding) = (self.scopes[local.index()], self.scopes[holder.index()]);
		let is_before =
			used.declared < holding.declared || local < holder && used.declared == holding.declared;
		self.is_lent(local) || is_before && holding.end <= used.end
	}

	/// The ownership of an argument for the code that receives it.
	pub fn mode(&self, statement: &Statement, input: usize) -> Ownership {
		if let Some((ownership, _)) = self.parameter(statement, input) {
			return ownership;
		}
		match statement.call() {
			None => Ownership::Owned,
			Some(call) if input == 0 && call.array_change().is_some() => Ownership::Mutable,
			Some(_) => Ownership::Borrowed,
		}
	}

	/// The parameter that receives the input. Those of a built-in are not in the program.
	fn parameter(&self, statement: &Statement, input: usize) -> Option<(Ownership, &Type)> {
		(statement.callee()?).parameter(self.program, self.function, input)
	}

	/// Whether the input lends a copy to its parameter, which gives back the changes when the call
	/// ends: the parameter has another type, or gathers its items.
	pub fn is_converted(&self, statement: &Statement, input: usize) -> bool {
		let argument = &statement.inputs()[input];
		(self.parameter(statement, input))
			.is_some_and(|(_, expected)| !self.is_lent_itself(argument, expected))
	}

	/// Whether a parameter of this type receives the place of the argument.
	pub fn is_lent_itself(&self, argument: &Operand, expected: &Type) -> bool {
		argument.place().is_some_and(|place| {
			let given = self.stored(place);
			let has_type =
				|given: &Type| given == expected || given.alternatives().contains(expected);
			given.is_some_and(has_type) && self.converted(argument).is_none()
		})
	}

	/// The places that a call converts to give this argument.
	pub fn converted(&self, argument: &Operand) -> Option<&[&'ir Place]> {
		self.conversions.of(argument.place()?)
	}

	/// The places that a call can lend through the operand, or that it converts.
	pub fn lent<'a>(&self, operand: &'a Operand) -> Vec<&'a Place>
	where
		'ir: 'a,
	{
		match operand {
			_ if let Some(places) = self.converted(operand) => places.to_vec(),
			Operand::Gather(parts) => parts.iter().map(|part| &part.place).collect(),
			Operand::Constant(_) | Operand::Copy(_) => Vec::new(),
			_ => operand.place().into_iter().collect(),
		}
	}

	pub fn has_handles(&self) -> bool {
		self.handles.iter().any(|&count| count > 0) || self.function.detaches()
	}

	/// The tasks and the observers that a place can hold, as [`handles`] counts them.
	pub fn handles(&self, place: &Place) -> usize {
		// Those of the contents of a handle belong to nobody.
		let is_shared = |step: &PathStep| matches!(step, PathStep::Contents);
		match self.handles[place.local.index()] {
			0 if !place.path.iter().any(is_shared) => 0,
			count if place.path.is_empty() => count,
			_ => place.value_type(self.function).map_or(0, handles),
		}
	}
}

/// Whether the local holds the selection of an array, which can be a slice of it.
fn selects_items(local: &fa_ir::Local) -> bool {
	matches!(&local.value_type, Type::Selection(selection)
		if matches!(selection.item.unfold(), Type::Array(..) | Type::Bytes))
}

/// Finds the paths from a value of a type to its parts of another type. A part inside a type that
/// contains itself, or inside a tagged value, counts as several.
fn paths_to(wanted: &Type, ty: &Type, path: &mut Vec<Step>, found: &mut Vec<Vec<Step>>) {
	if ty == wanted {
		found.push(path.clone());
	}
	let parts: Vec<_> = match ty {
		Type::Record(fields) => (fields.iter().enumerate())
			.map(|(position, field)| (Step::Field(position), &field.value_type))
			.collect(),
		Type::Union(types) => types.iter().map(|ty| (Step::Content, ty)).collect(),
		Type::Array(item, _) | Type::Set(item) | Type::Map(item) => {
			vec![(Step::Content, item.as_ref())]
		}
		Type::Tagged(member) => {
			let known = found.len();
			member
				.data()
				.inspect(|data| paths_to(wanted, data, path, found));
			found.extend_from_within(known..);
			return;
		}
		Type::Recursive(_) => {
			found.extend([path.clone(), path.clone()]);
			return;
		}
		_ => return,
	};
	for (step, ty) in parts {
		path.push(step);
		paths_to(wanted, ty, path, found);
		path.pop();
	}
}

/// The handles of a value and whether it has a `state` field, for the types met so far: see
/// [`Type::address`].
#[derive(Default)]
pub(super) struct Contents(HashMap<usize, (usize, bool)>);

impl Contents {
	fn of(&mut self, ty: &Type) -> (usize, bool) {
		if let Type::Array(item, _) | Type::Set(item) | Type::Map(item) = ty {
			let (count, holds_state) = self.of(item);
			return (2 * count.min(1), holds_state);
		}
		let whole = ty.unfold();
		let read = || (handles(whole), whole.holds_state());
		let (count, holds_state) = match whole.address() {
			Some(address) => *self.0.entry(address).or_insert_with(read),
			None => read(),
		};
		match ty {
			Type::Recursive(_) => (2 * count.min(1), holds_state),
			_ => (count, holds_state),
		}
	}
}

/// The tasks and the observers that a value can hold at once: none, one, or 2 for any other number.
pub(super) fn handles(ty: &Type) -> usize {
	fn count(ty: &Type, open: &mut Vec<u64>) -> usize {
		match ty {
			Type::Task(_) | Type::Observer => 1,
			Type::Record(fields) => {
				let fields = fields.iter().map(|field| count(&field.value_type, open));
				fields.sum::<usize>().min(2)
			}
			Type::Tagged(member) => member.data().map_or(0, |data| count(data, open)),
			Type::Union(types) => types.iter().map(|ty| count(ty, open)).max().unwrap_or(0),
			Type::Array(item, _) | Type::Set(item) | Type::Map(item) => {
				2 * count(item, open).min(1)
			}
			Type::Recursive(edge) if !open.contains(&edge.key()) => {
				open.push(edge.key());
				2 * count(ty.unfold(), open).min(1)
			}
			_ => 0,
		}
	}
	count(ty, &mut Vec::new())
}
