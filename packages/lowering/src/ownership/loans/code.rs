//! What the loans of tasks and observers need to know about the code of a function: where each name leads and
//! how long it lasts.

use fa_ir::{
	Block, FunctionId, LocalId, ModuleId, Operand, Ownership, PathStep, Place, Program, Statement,
	Type, Value,
};
use rustc_hash::FxHashMap as HashMap;

use super::super::flow::{Flow, Point};

/// The owner of a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Root {
	Local(LocalId),
	Module(ModuleId),
}

/// An owner, or the fields that lead to a part of it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Spot {
	pub root: Root,
	pub path: Vec<usize>,
	/// Whether nothing else than fields separates it from its owner.
	is_exact: bool,
}

impl Spot {
	pub fn whole(root: Root) -> Self {
		Self {
			root,
			path: Vec::new(),
			is_exact: true,
		}
	}

	pub fn is_whole(&self) -> bool {
		self.is_exact && self.path.is_empty()
	}

	pub fn overlaps(&self, other: &Self) -> bool {
		let shared = self.path.len().min(other.path.len());
		self.root == other.root && self.path[..shared] == other.path[..shared]
	}

	/// The same path below it. A value of another type numbers its fields differently.
	pub fn join(mut self, path: &[usize], same_type: bool) -> Self {
		self.is_exact &= same_type || path.is_empty();
		if self.is_exact {
			self.path.extend(path);
		}
		self
	}

	fn enter(mut self, steps: &[PathStep]) -> Self {
		for step in steps {
			match step {
				PathStep::Position(position) if self.is_exact => self.path.push(*position),
				_ => self.is_exact = false,
			}
		}
		self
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
	pub flow: Flow<'ir>,
	/// The place that each local names.
	spots: Vec<Spot>,
	/// The local of the entry or of a test that holds each value of the modules.
	exposed: HashMap<ModuleId, LocalId>,
	closures: Vec<Option<Closure<'ir>>>,
	scopes: Vec<Scope>,
}

impl<'ir> Code<'ir> {
	pub fn new(program: &'ir Program, function: &'ir fa_ir::Function) -> Self {
		let count = function.locals.len();
		let own = |local| Spot::whole(Root::Local(LocalId(local as u32)));
		let mut code = Self {
			program,
			function,
			flow: Flow::new(program, function),
			spots: (0..count).map(own).collect(),
			exposed: HashMap::default(),
			closures: vec![None; count],
			scopes: vec![Scope::default(); count],
		};
		code.follow_names();
		let end = code.scopes(&function.body, &mut 0);
		code.scopes[..function.parameter_count].fill(Scope {
			block: (0, end),
			declared: 0,
			end,
		});
		code.end_transfers();
		code
	}

	fn follow_names(&mut self) {
		for step in 0..self.flow.steps.len() {
			match self.flow.steps[step] {
				Statement::Expose { local, module } => {
					self.exposed.insert(*module, *local);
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
				Statement::Borrow { local, place, .. }
				| Statement::Resolve {
					local,
					owner: place,
					..
				} => self.alias(*local, place),
				Statement::Assign { place, .. } if place.path.is_empty() => {
					self.closures[place.local.index()] = None;
				}
				_ => {}
			}
		}
	}

	fn alias(&mut self, local: LocalId, place: &Place) {
		let mut spot = self.spot(place);
		let source = place.value_type(self.function);
		spot.is_exact &= source == Some(&self.function.local(local).value_type);
		self.spots[local.index()] = spot;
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
				Statement::Declare { local, .. } => {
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
					&& handles(&self.function.local(place.local).value_type) > 0
				{
					self.scopes[place.local.index()].end = point;
				}
			}
		}
	}

	pub fn spot(&self, place: &Place) -> Spot {
		self.spots[place.local.index()].clone().enter(&place.path)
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
			Root::Local(local) => (self.exposed.iter())
				.find_map(|(&module, &exposed)| (exposed == local).then_some(module)),
		}
	}

	pub fn exposes_modules(&self) -> bool {
		!self.exposed.is_empty()
	}

	/// The local that names the value of a module.
	pub fn name_of(&self, module: ModuleId) -> Option<LocalId> {
		let imported = |spot: &Spot| spot.root == Root::Module(module);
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
				Ownership::Borrowed => !is_scalar(&parameter.value_type),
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
		if let Some(start) = statement.start() {
			return self.program.function(start.function).locals[input].ownership;
		}
		let Some(call) = statement.call() else {
			return Ownership::Owned;
		};
		match call.callee {
			fa_ir::Callee::Function(id) => self.program.function(id).locals[input].ownership,
			fa_ir::Callee::Indirect(local) => {
				self.function.signature(local).parameters[input].ownership
			}
			fa_ir::Callee::Builtin(_) if input == 0 && call.array_change().is_some() => {
				Ownership::Mutable
			}
			fa_ir::Callee::Builtin(_) => Ownership::Borrowed,
		}
	}

	pub fn has_handles(&self) -> bool {
		let mut locals = self.function.locals.iter();
		locals.any(|local| handles(&local.value_type) > 0) || self.function.detaches()
	}
}

/// A task has its own copy of such a value when it only reads it.
pub(in crate::ownership) fn is_scalar(ty: &Type) -> bool {
	ty.alternatives().iter().all(|ty| {
		matches!(
			ty,
			Type::Integer(_)
				| Type::BigInt
				| Type::Enumeration(_)
				| Type::Fields(_)
				| Type::Float32
				| Type::Float64
				| Type::Percentage
				| Type::Boolean
				| Type::String
				| Type::None
		)
	})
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
