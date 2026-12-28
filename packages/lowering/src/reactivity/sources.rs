//! Which places have a source, and which functions receive the source of a place of their caller.

use std::cmp::max;

use fa_ir::{
	Builtin, Callee, Function, FunctionId, FunctionType, Kind, LocalId, ModuleId, Ownership,
	Program, Reference, Statement, Type, Value,
};
use fa_parallel::{BATCH, in_parallel};
use rustc_hash::FxHashMap as HashMap;

use super::parts::{Access, Code, Part, Reach, Receiver};

/// Which parts of a place an observer can follow.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Level {
	#[default]
	None,
	/// What is in a `state` field or holds one: the place itself is not declared with `state`.
	Marked,
	Full,
}

impl Level {
	fn follows(self, reach: Reach) -> bool {
		match self {
			Self::None => false,
			Self::Marked => reach != Reach::Beside,
			Self::Full => true,
		}
	}
}

/// A place that a name of the program designates: a local, a module value, or a parameter of the
/// functions of one signature.
#[derive(Clone, Copy, Default)]
struct Node {
	level: Level,
	/// The part nearest to a `state` field that an observer reads.
	read: Option<Reach>,
	/// The same for what the program changes.
	change: Option<Reach>,
	/// Whether something follows a change of the place.
	is_live: bool,
	/// Whether the function makes the source of its parameter when its caller gives none.
	is_own: bool,
}

impl Node {
	/// Whether the program reads or changes a part that this level follows.
	fn uses(&self, level: Level) -> bool {
		max(self.read, self.change).is_some_and(|reach| level.follows(reach))
	}

	fn has_source(&self) -> bool {
		self.is_live && self.uses(self.level)
	}
}

/// A part of the first place is what the second one designates.
struct Edge {
	owner: usize,
	name: usize,
	reach: Reach,
}

impl Edge {
	/// The level of the name, from the one of the owner.
	fn lend(&self, owner: Level) -> Level {
		match self.reach {
			reach if !owner.follows(reach) => Level::None,
			Reach::Inside => Level::Full,
			_ => owner,
		}
	}

	/// The part of the owner that a use of this part of the name is.
	fn give_back(&self, used: Option<Reach>) -> Option<Reach> {
		match self.reach {
			Reach::Inside => used.and(Some(Reach::Inside)),
			_ => used,
		}
	}
}

/// In which direction something goes along the edges.
struct Way {
	from: fn(&Edge) -> usize,
	to: fn(&Edge) -> usize,
}

const DOWN: Way = Way {
	from: |edge| edge.owner,
	to: |edge| edge.name,
};
const UP: Way = Way {
	from: |edge| edge.name,
	to: |edge| edge.owner,
};

pub(super) struct Sources<'a> {
	pub program: &'a Program,
	pub codes: Vec<Code<'a>>,
	nodes: Vec<Node>,
	/// The first node of each function: one for each local. Then come those of the modules.
	functions: Vec<usize>,
	modules: usize,
	/// The first node of each signature: one for each parameter.
	signatures: HashMap<FunctionType, usize>,
}

impl<'a> Sources<'a> {
	pub fn new(program: &'a Program) -> Self {
		let codes = each_function(program, |function| Code::new(program, function));
		let mut nodes = 0;
		let mut functions = Vec::with_capacity(codes.len());
		for function in &program.functions {
			functions.push(nodes);
			nodes += function.locals.len();
		}
		let mut sources = Self {
			program,
			codes,
			modules: nodes,
			nodes: vec![Node::default(); nodes + program.modules.len()],
			functions,
			signatures: HashMap::default(),
		};
		let observed = sources.observed();
		for (code, is_observed) in sources.codes.iter_mut().zip(observed) {
			code.is_observed = is_observed;
		}
		sources.settle();
		sources
	}

	/// Whether the part of a local of the function has a source.
	pub fn follows(&self, function: FunctionId, part: &Part) -> bool {
		let node = self.nodes[self.local(function, part.root)];
		node.has_source() && node.level.follows(part.reach)
	}

	pub fn has_source(&self, function: FunctionId, local: LocalId) -> bool {
		self.nodes[self.local(function, local)].has_source()
	}

	/// Whether the function has a source, or gives one.
	pub fn uses_source(&self, id: FunctionId) -> bool {
		let has_source = |id: FunctionId, count: usize| {
			let first = self.functions[id.index()];
			self.nodes[first..first + count]
				.iter()
				.any(Node::has_source)
		};
		let function = self.program.function(id);
		let mut names = function.references();
		has_source(id, function.locals.len())
			|| names.any(|name| match name {
				Reference::Function(id) => {
					has_source(id, self.program.function(id).parameter_count)
				}
				Reference::Module(_) => false,
			})
	}

	/// Whether the function follows its parameter whatever the caller gives.
	pub fn owns_source(&self, function: FunctionId, parameter: LocalId) -> bool {
		self.nodes[self.local(function, parameter)].is_own
	}

	pub fn module_has_source(&self, module: ModuleId) -> bool {
		self.nodes[self.modules + module.index()].has_source()
	}

	/// Whether a function receives a source through its type.
	pub fn changes_signatures(&self) -> bool {
		let first = self.modules + self.program.modules.len();
		self.nodes[first..].iter().any(Node::has_source)
	}

	/// Whether the functions of this signature receive a source for the parameter.
	pub fn signature_has_source(&self, signature: &FunctionType, parameter: usize) -> bool {
		let first = self.signatures.get(&class(signature));
		first.is_some_and(|first| self.nodes[first + parameter].has_source())
	}

	fn local(&self, function: FunctionId, local: LocalId) -> usize {
		self.functions[function.index()] + local.index()
	}

	/// The first node of the functions that a value of this type can call. Each type has one, even
	/// without parameters.
	fn signature(&mut self, signature: &FunctionType) -> usize {
		let next = self.nodes.len();
		let first = *self.signatures.entry(class(signature)).or_insert(next);
		if first == next {
			let count = signature.parameters.len().max(1);
			self.nodes.resize(next + count, Node::default());
		}
		first
	}

	/// The functions that the code of an observer runs, at any depth. A task that it starts reads
	/// for nobody, as the cleanup function that it returns.
	fn observed(&mut self) -> Vec<bool> {
		let program = self.program;
		let mut members = HashMap::<usize, Vec<FunctionId>>::default();
		// What each function calls through a value, and gives to an observer.
		let mut indirect = vec![Vec::new(); program.functions.len()];
		let mut pending = Vec::new();
		let mut unknown = Vec::new();
		for (index, function) in program.functions.iter().enumerate() {
			for statement in function.body.all_statements() {
				if let Some((member, _, signature)) = closure(function, statement) {
					let signature = self.signature(signature);
					members.entry(signature).or_default().push(member);
				} else if let Some(local) = observer_code(statement) {
					match self.codes[index].closure(local) {
						Some(function) => pending.push(function),
						None => unknown.push(self.signature(function.signature(local))),
					}
				} else if let Some(Callee::Indirect(local)) = statement.call().map(|c| c.callee) {
					indirect[index].push(self.signature(function.signature(local)));
				}
			}
		}
		let of_signature = |signature| members.get(signature).into_iter().flatten().copied();
		pending.extend(unknown.iter().flat_map(of_signature));
		let mut observed = vec![false; program.functions.len()];
		while let Some(id) = pending.pop() {
			if std::mem::replace(&mut observed[id.index()], true) {
				continue;
			}
			pending.extend(indirect[id.index()].iter().flat_map(of_signature));
			let function = program.function(id);
			for statement in function.body.all_statements() {
				if statement.start().is_none() && closure(function, statement).is_none() {
					pending.extend(statement.references().filter_map(|name| match name {
						Reference::Function(function) => Some(function),
						Reference::Module(_) => None,
					}));
				}
			}
		}
		observed
	}

	fn settle(&mut self) {
		let indices = (0..self.codes.len()).collect::<Vec<_>>();
		let accesses = |&index: &usize| {
			let code: &Code = &self.codes[index];
			let statements = code.function.body.all_statements();
			statements
				.flat_map(|statement| code.accesses(statement))
				.collect::<Vec<_>>()
		};
		let accesses: Vec<_> = in_parallel(indices.chunks(BATCH), |batch: &[usize]| {
			batch.iter().map(accesses).collect::<Vec<_>>()
		});
		let mut edges = Vec::new();
		for (id, accesses) in (0..).map(FunctionId).zip(accesses.into_iter().flatten()) {
			self.own(id);
			self.name(id, &mut edges);
			accesses
				.into_iter()
				.for_each(|access| self.access(id, access, &mut edges));
		}
		until_settled(&mut edges, UP, |edge| {
			let name = self.nodes[edge.name];
			let owner = &mut self.nodes[edge.owner];
			raise(&mut owner.read, edge.give_back(name.read))
				| raise(&mut owner.change, edge.give_back(name.change))
		});
		self.own_parameters();
		until_settled(&mut edges, DOWN, |edge| {
			let level = edge.lend(self.nodes[edge.owner].level);
			raise(&mut self.nodes[edge.name].level, level)
		});
		for node in &mut self.nodes {
			let follows =
				|reach: Option<Reach>| reach.is_some_and(|reach| node.level.follows(reach));
			node.is_live &= follows(node.read) && follows(node.change);
		}
		until_settled(&mut edges, DOWN, |edge| {
			let owner = self.nodes[edge.owner];
			let is_live = owner.is_live && edge.lend(owner.level) != Level::None;
			raise(&mut self.nodes[edge.name].is_live, is_live)
		});
	}

	/// A parameter that an observer of the call reads and that the call changes is a place of its
	/// own when the place of the caller has no source.
	fn own_parameters(&mut self) {
		let program = self.program;
		let observes = reaching(program, |statement| observer_code(statement).is_some());
		let functions = program.functions.iter().zip(&self.functions);
		for ((function, first), _) in functions.zip(observes).filter(|(_, observes)| *observes) {
			for (parameter, node) in function.parameters().iter().zip(&mut self.nodes[*first..]) {
				if parameter.ownership == Ownership::Mutable
					&& !is_derived(&parameter.value_type)
					&& node.read.is_some()
					&& node.change.is_some()
				{
					node.level = Level::Full;
					node.is_live = true;
					node.is_own = true;
				}
			}
		}
	}

	/// The locals that are places of their own.
	fn own(&mut self, id: FunctionId) {
		let function = self.program.function(id);
		for (index, local) in (0..).zip(&function.locals) {
			if local.ownership == Ownership::Owned && !is_derived(&local.value_type) {
				self.root(id, LocalId(index));
			}
		}
	}

	fn root(&mut self, function: FunctionId, local: LocalId) {
		let is_state = self.program.function(function).local(local).is_state;
		let holds_state = self.codes[function.index()].part(&local.into()).reach == Reach::Around;
		let node = self.local(function, local);
		self.nodes[node].level = match (is_state, holds_state) {
			(true, _) => Level::Full,
			(false, true) => Level::Marked,
			(false, false) => Level::None,
		};
		self.nodes[node].is_live = true;
	}

	/// The names that a function shares with the others: those of the modules, and the parameters
	/// of its closures.
	fn name(&mut self, id: FunctionId, edges: &mut Vec<Edge>) {
		let function = self.program.function(id);
		let mut same = |owner, name| {
			// The whole place, under another name.
			let reach = Reach::Around;
			edges.push(Edge { owner, name, reach });
		};
		for statement in function.body.all_statements() {
			if let Statement::Expose { local, module } = statement {
				same(self.local(id, *local), self.modules + module.index());
			} else if let Some((local, module)) = import(statement) {
				let node = self.local(id, local);
				self.nodes[node] = Node::default();
				same(self.modules + module.index(), node);
			} else if let Some((target, captured, signature)) = closure(function, statement) {
				let first = self.signature(signature);
				let remaining = self.functions[target.index()] + captured;
				for (position, parameter) in signature.parameters.iter().enumerate() {
					// The function that owns a value makes its source itself.
					if parameter.ownership != Ownership::Owned {
						same(first + position, remaining + position);
						same(remaining + position, first + position);
					}
				}
			}
		}
	}

	fn read(&mut self, id: FunctionId, part: &Part) {
		let node = self.local(id, part.root);
		raise(&mut self.nodes[node].read, Some(part.reach));
	}

	fn change(&mut self, id: FunctionId, part: &Part) {
		let node = self.local(id, part.root);
		raise(&mut self.nodes[node].change, Some(part.reach));
	}

	fn access(&mut self, id: FunctionId, access: Access, edges: &mut Vec<Edge>) {
		match access {
			Access::Read(part) => self.read(id, &part),
			Access::Store(part) => self.change(id, &part),
			Access::Give(part, receiver) => {
				let code = &self.codes[id.index()];
				let (is_observed, can_change) = (code.is_observed, code.can_change(receiver));
				if is_observed {
					self.read(id, &part);
				}
				if can_change {
					self.change(id, &part);
				}
			}
			Access::Lend(part, receiver) => {
				let name = match receiver {
					Receiver::Alias(local) => self.local(id, local),
					Receiver::Parameter(Callee::Function(function), position) => {
						self.functions[function.index()] + position
					}
					Receiver::Parameter(Callee::Indirect(local), position) => {
						self.signature(self.program.function(id).signature(local)) + position
					}
					Receiver::Parameter(Callee::Builtin(_), _) => unreachable!("no source"),
				};
				edges.push(Edge {
					owner: self.local(id, part.root),
					name,
					reach: part.reach,
				});
			}
		}
	}
}

/// The compiler computes a derived value again: nothing else changes it.
fn is_derived(ty: &Type) -> bool {
	let mut fields = ty.fields().into_iter().flatten();
	fields.any(|field| field.value_type == Type::Observer)
}

/// Which functions have such a statement, themselves or through what they name.
pub(super) fn reaching(program: &Program, is_one: impl Fn(&Statement) -> bool) -> Vec<bool> {
	let mut callers = vec![Vec::new(); program.functions.len()];
	let mut pending = Vec::new();
	for (id, function) in (0..).map(FunctionId).zip(&program.functions) {
		for name in function.references() {
			if let Reference::Function(callee) = name {
				callers[callee.index()].push(id);
			}
		}
		if function.body.all_statements().any(&is_one) {
			pending.push(id);
		}
	}
	let mut reaching = vec![false; program.functions.len()];
	while let Some(id) = pending.pop() {
		if !std::mem::replace(&mut reaching[id.index()], true) {
			pending.extend(&callers[id.index()]);
		}
	}
	reaching
}

/// Raises the value when the other one is greater, and says whether it did.
fn raise<Value: Ord>(value: &mut Value, other: Value) -> bool {
	let is_raised = other > *value;
	if is_raised {
		*value = other;
	}
	is_raised
}

/// Follows each edge, then again those that leave a place which moved.
fn until_settled(edges: &mut [Edge], Way { from, to }: Way, mut follow: impl FnMut(&Edge) -> bool) {
	edges.sort_unstable_by_key(from);
	let mut pending: Vec<_> = (0..edges.len()).rev().collect();
	while let Some(index) = pending.pop() {
		if follow(&edges[index]) {
			let place = to(&edges[index]);
			let first = edges.partition_point(|edge| from(edge) < place);
			let leaving = edges[first..].iter().take_while(|edge| from(edge) == place);
			pending.extend((first..).zip(leaving).map(|(index, _)| index));
		}
	}
}

fn each_function<'a, Output: Send>(
	program: &'a Program,
	work: impl Fn(&'a Function) -> Output + Sync,
) -> Vec<Output> {
	let batches = in_parallel(program.functions.chunks(BATCH), |batch| {
		batch
			.iter()
			.map(|function| work(function))
			.collect::<Vec<_>>()
	});
	batches.into_iter().flatten().collect()
}

/// The local that a value of a module has in this function.
pub(super) fn import(statement: &Statement) -> Option<(LocalId, ModuleId)> {
	match statement {
		Statement::Declare {
			local,
			value: Some(Value::Module(module)),
		} => Some((*local, *module)),
		_ => None,
	}
}

/// The function of a closure, how many of its parameters the closure binds, and the type of the
/// closure.
fn closure<'a>(
	function: &'a Function,
	statement: &Statement,
) -> Option<(FunctionId, usize, &'a FunctionType)> {
	let (target, value) = match statement {
		Statement::Declare {
			local,
			value: Some(value),
		} => (&(*local).into(), value),
		Statement::Assign { place, value } => (place, value),
		_ => return None,
	};
	let Value::Closure(closure, captures) = value else {
		return None;
	};
	let ty = target.value_type(function)?.alternative(Kind::Function);
	let Some(Type::Function(signature)) = ty else {
		return None;
	};
	Some((*closure, captures.len(), signature))
}

/// The local that holds the code that the statement gives to an observer.
pub(super) fn observer_code(statement: &Statement) -> Option<LocalId> {
	let call = statement.call()?;
	let (Callee::Builtin(Builtin::ObserverWatch | Builtin::ObserverDerive), [_, code]) =
		(call.callee, call.arguments.as_slice())
	else {
		return None;
	};
	Some(code.place()?.local)
}

/// What the functions that one call can run have in common. A call can lend a function that fails
/// to a parameter that does not say so.
fn class(signature: &FunctionType) -> FunctionType {
	fn forget_errors(ty: &mut Type) {
		if let Type::Function(signature) = ty {
			signature.errors = None;
		}
		ty.each_part(&mut forget_errors);
	}
	let mut ty = Type::Function(Box::new(signature.clone()));
	forget_errors(&mut ty);
	match ty {
		Type::Function(signature) => *signature,
		_ => unreachable!("still a function"),
	}
}
