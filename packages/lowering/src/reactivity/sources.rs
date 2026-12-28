//! Which places have a source, and which functions receive the source of a place of their caller.

mod levels;

use fa_ir::{
	Callee, Function, FunctionId, FunctionType, Kind, LocalId, ModuleId, Observation, Ownership,
	Program, Reference, Statement, Type, Value,
};
use fa_parallel::{BATCH, in_parallel};
use rustc_hash::FxHashMap as HashMap;

use super::code::{Access, Code, Receiver, is_name, selections};
use super::parts::{Part, Reach};
use levels::{DOWN, Edge, Level, Node, UP, raise, until_settled};

pub(super) struct Sources<'a> {
	pub program: &'a Program,
	pub codes: Vec<Code<'a>>,
	nodes: Vec<Node>,
	/// The first node of each function: one for each local. Then come those of the modules.
	functions: Vec<usize>,
	modules: usize,
	/// The last local that gives its place to each module value.
	owners: Vec<Option<usize>>,
	/// The first node of each signature: one for each parameter.
	signatures: HashMap<FunctionType, usize>,
}

impl<'a> Sources<'a> {
	pub fn new(program: &'a Program) -> Self {
		let selections = selections(program);
		let codes = each_function(program, |function| {
			Code::new(program, function, &selections)
		});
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
			owners: vec![None; program.modules.len()],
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

	/// Whether the function has a source, gives one, or follows a parameter.
	pub fn uses_source(&self, id: FunctionId) -> bool {
		let has_source = |id: FunctionId, count: usize| {
			let first = self.functions[id.index()];
			self.nodes[first..first + count]
				.iter()
				.any(|node| node.has_source() || node.is_followed)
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

	/// Whether an observer that the call leaves can look at the place of the parameter.
	pub fn is_followed(&self, function: FunctionId, parameter: LocalId) -> bool {
		self.nodes[self.local(function, parameter)].is_followed
	}

	pub fn module_has_source(&self, module: ModuleId) -> bool {
		self.nodes[self.modules + module.index()].has_source()
	}

	/// Whether the type of a function changes.
	pub fn changes_signatures(&self) -> bool {
		let first = self.modules + self.program.modules.len();
		let mut nodes = self.nodes[first..].iter();
		nodes.any(|node| node.has_source() || node.is_followed)
	}

	/// Whether the functions of this signature receive a source for the parameter, and whether an
	/// observer can look at its place after the call.
	pub fn of_signature(&self, signature: &FunctionType, parameter: usize) -> (bool, bool) {
		let Some(first) = self.signatures.get(&class(signature)) else {
			return (false, false);
		};
		let node = self.nodes[first + parameter];
		(node.has_source(), node.is_followed)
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
				} else if let Some(Observation { code, .. }) = statement.observation() {
					match self.codes[index].closure(code) {
						Some(function) => pending.push(function),
						None => unknown.push(self.signature(function.signature(code))),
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
		self.follow_parameters();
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
		let observes = reaching(program, |statement| statement.observation().is_some());
		let functions = program.functions.iter().zip(&self.functions);
		for ((function, first), _) in functions.zip(observes).filter(|(_, observes)| *observes) {
			for (parameter, node) in function.parameters().iter().zip(&mut self.nodes[*first..]) {
				if parameter.ownership == Ownership::Mutable
					&& !node.is_derived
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

	/// The parameters that an observer reads, when the function can leave this observer to its
	/// caller: in its result or in what it changes.
	fn follow_parameters(&mut self) {
		let mut closures = Vec::new();
		for (function, &first) in self.program.functions.iter().zip(&self.functions) {
			let parameters = function.parameters();
			let mut nodes = parameters.iter().zip(&self.nodes[first..]);
			if function.result.holds_observer()
				|| nodes.any(|(parameter, node)| {
					let is_changed = node.change.is_some() && !node.is_derived;
					is_changed && parameter.value_type.holds_observer()
				}) {
				for (parameter, node) in parameters.iter().zip(&mut self.nodes[first..]) {
					let is_followed = match parameter.ownership {
						Ownership::Mutable => true,
						Ownership::Borrowed => !parameter.value_type.is_scalar(),
						_ => false,
					};
					node.is_followed = is_followed && node.read.is_some();
				}
			}
			for statement in function.body.all_statements() {
				if let Some((target, captured, signature)) = closure(function, statement) {
					let ty = self.signatures[&class(signature)];
					let own = self.functions[target.index()] + captured;
					closures.extend((0..signature.parameters.len()).map(|i| (ty + i, own + i)));
				}
			}
		}
		// All the functions of one type receive the same thing.
		let mut is_settled = false;
		while !is_settled {
			is_settled = true;
			for &(ty, own) in &closures {
				let is_followed = self.nodes[ty].is_followed || self.nodes[own].is_followed;
				for node in [ty, own] {
					is_settled &= !raise(&mut self.nodes[node].is_followed, is_followed);
				}
			}
		}
	}

	/// The locals that are places of their own.
	fn own(&mut self, id: FunctionId) {
		let function = self.program.function(id);
		for (index, local) in (0..).zip(&function.locals) {
			if !is_name(local.ownership, &local.value_type) {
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

	/// The names that a function shares with the others: those of the modules, of its `derived`
	/// values, and the parameters of its closures.
	fn name(&mut self, id: FunctionId, edges: &mut Vec<Edge>) {
		let function = self.program.function(id);
		let mut same = |owner, name| {
			// The whole place, under another name.
			let reach = Reach::Around;
			edges.push(Edge { owner, name, reach });
		};
		for statement in function.body.all_statements() {
			if let Statement::Expose { local, module } = statement {
				let owner = self.local(id, *local);
				same(owner, self.modules + module.index());
				// The functions that read the value are the same for each test.
				if let Some(other) = self.owners[module.index()].replace(owner) {
					same(other, owner);
					same(owner, other);
				}
			} else if let Some((local, module)) = import(statement) {
				let node = self.local(id, local);
				self.nodes[node] = Node::default();
				same(self.modules + module.index(), node);
			} else if let Some(Observation {
				observer,
				code,
				is_derived: true,
			}) = statement.observation()
			{
				let node = self.local(id, observer.local);
				self.nodes[node] = Node::default();
				// The computation stores the value in its last capture.
				if let Some(compute) = self.codes[id.index()].closure(code) {
					let parameters = self.program.function(compute).parameter_count;
					self.nodes[self.functions[compute.index()] + parameters - 1].is_derived = true;
				}
			} else if let Some((target, captured, signature)) = closure(function, statement) {
				let first = self.signature(signature);
				let remaining = self.functions[target.index()] + captured;
				for (position, parameter) in signature.parameters.iter().enumerate() {
					// The function that owns a value makes its source itself.
					if is_name(parameter.ownership, &parameter.value_type) {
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
			Access::Read(part) | Access::ReadFromEnd(part, _) => self.read(id, &part),
			Access::Store(part) => self.change(id, &part),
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
