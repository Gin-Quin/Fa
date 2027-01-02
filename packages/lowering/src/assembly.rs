//! Gives each function its place and its name in the program. The identities from the checker
//! find the functions of an earlier build again: one that nothing changed is shared with the
//! program of that build.

use std::sync::Arc;

use fa_ir::{Function, FunctionId, Identities, Layouts, ModuleId, Program, Reference, Statement};
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

use super::ownership::Site;
use super::reactivity;

/// A program with what another build needs to take functions from it.
#[derive(Clone, Debug)]
pub struct Lowered {
	/// What the engines read.
	pub program: Program,
	/// The program before the reactivity pass, when the pass changed it. The other functions decide
	/// what the pass writes in each one, so the next build takes the functions of this program.
	unobserved: Option<Program>,
	/// The places of the functions whose code it holds.
	places: HashMap<u64, usize>,
	pub(super) limited: Vec<LimitedCalls>,
}

/// The calls of a function through a value whose type says that they only change their arguments,
/// as places among its statements. The IR keeps no trace of it.
pub(super) type LimitedCalls = Arc<[usize]>;

impl Lowered {
	/// Puts back the program before the reactivity pass. Gives the functions that the pass wrote.
	pub(super) fn restore(&mut self) -> HashMap<u64, Arc<Function>> {
		let Some(unobserved) = self.unobserved.take() else {
			return HashMap::default();
		};
		let observed = std::mem::replace(&mut self.program, unobserved);
		if observed.layouts != self.program.layouts {
			return HashMap::default();
		}
		let identities = observed.identities.functions.into_iter();
		let functions = identities.zip(observed.functions);
		let unobserved = self.program.functions.iter();
		(functions.zip(unobserved))
			.filter(|((_, written), function)| !Arc::ptr_eq(written, function))
			.map(|(written, _)| written)
			.collect()
	}

	/// Runs the reactivity pass. A function that it writes as in the earlier build is that one.
	pub(super) fn observe(&mut self, written: &HashMap<u64, Arc<Function>>) {
		let Some(mut observed) = reactivity::observe(&self.program) else {
			return;
		};
		if observed.layouts == self.program.layouts {
			let identities = &self.program.identities.functions;
			for (function, identity) in observed.functions.iter_mut().zip(identities) {
				if let Some(earlier) = written.get(identity).filter(|earlier| *earlier == function)
				{
					*function = earlier.clone();
				}
			}
		}
		self.unobserved = Some(std::mem::replace(&mut self.program, observed));
	}
}

/// The code of a function, with what tells where it comes from.
pub(super) fn find(programs: &[Lowered], identity: u64) -> Option<(Piece, Arc<Function>)> {
	programs.iter().enumerate().find_map(|(source, lowered)| {
		let place = *lowered.places.get(&identity)?;
		let piece = Piece {
			source: Some(source),
			limited: lowered.limited[place].clone(),
			..Piece::new(identity)
		};
		Some((piece, lowered.program.functions[place].clone()))
	})
}

/// A program in the order of the checker, with functions that the final one does not need.
pub(super) struct Assembly {
	pub program: Program,
	pub functions: Vec<Piece>,
	pub modules: Vec<Module>,
	/// The programs that hold the reused functions.
	pub previous: Vec<Lowered>,
}

pub(super) struct Piece {
	pub identity: u64,
	/// The earlier program that it comes from: it still names what it named there.
	pub source: Option<usize>,
	/// Where the source writes its statements, when this build lowered it.
	pub sites: Option<Vec<Site>>,
	pub limited: LimitedCalls,
}

impl Piece {
	/// A function that this build lowers.
	pub fn new(identity: u64) -> Self {
		Self {
			identity,
			source: None,
			sites: None,
			limited: LimitedCalls::default(),
		}
	}
}

pub(super) struct Module {
	pub identity: u64,
	/// Where the source declares it.
	pub start: usize,
}

/// The program with the source of each function that this build lowered.
pub(super) struct Placed {
	pub lowered: Lowered,
	pub sites: Vec<Option<Vec<Site>>>,
}

/// The program runs its pending `watch` blocks and waits for the tasks without a handle before it
/// destroys any value of the modules.
pub(super) fn drain(program: &mut Program) {
	let functions = &program.functions;
	let detaches = functions.iter().any(|function| function.detaches());
	if !detaches && !functions.iter().any(|function| watches(function)) {
		return;
	}
	let tests = program.tests.iter().map(|test| test.function);
	for root in tests.chain([program.entry]).collect::<Vec<_>>() {
		let root = program.function_mut(root);
		root.is_async |= detaches;
		drain_root(root);
	}
}

fn watches(function: &Function) -> bool {
	let statements = function.body.all_statements();
	let mut observations = statements.filter_map(Statement::observation);
	observations.any(|observation| !observation.is_derived)
}

/// The values of a scope inside the outer one end before the pending blocks run.
fn drain_root(root: &mut Function) {
	let statements = std::mem::take(&mut root.body.statements);
	let ended = statements.iter().filter_map(|statement| match statement {
		Statement::Drop { local, .. } => Some(*local),
		_ => None,
	});
	let ended: HashSet<_> = ended.collect();
	root.body.statements.push(Statement::DeferDrain);
	for statement in statements {
		let is_outer =
			matches!(&statement, Statement::Defer { local, .. } if !ended.contains(local));
		root.body.statements.push(statement);
		if is_outer {
			root.body.statements.push(Statement::DeferDrain);
		}
	}
}

/// Where each function and each module value is in the new program, by identity.
struct Places {
	functions: HashMap<u64, usize>,
	modules: HashMap<u64, usize>,
}

impl Assembly {
	/// Keeps all that this part of a program holds, for the assembly of the whole one.
	pub(super) fn part(self, is_held: impl Fn(usize) -> bool) -> Lowered {
		let identities = Identities {
			functions: self.functions.iter().map(|piece| piece.identity).collect(),
			modules: self.modules.iter().map(|module| module.identity).collect(),
		};
		let places = identities.functions.iter().copied().zip(0..);
		let limited = self.functions.into_iter().map(|piece| piece.limited);
		Lowered {
			limited: limited.collect(),
			places: places.filter(|&(_, place)| is_held(place)).collect(),
			program: Program {
				identities,
				..self.program
			},
			unobserved: None,
		}
	}

	/// Keeps the functions that the files declare, then those that they, the tests and the
	/// entry need, in the order of their first use.
	pub(super) fn finish(mut self, declared: usize) -> Placed {
		let functions = self.functions.iter().map(|piece| piece.identity);
		let modules = self.modules.iter().map(|module| module.identity);
		let mut places = Places {
			functions: functions.zip(0..).collect(),
			modules: modules.zip(0..).collect(),
		};
		let tests = self.program.tests.iter().map(|test| test.function);
		let roots: Vec<_> = tests.chain([self.program.entry]).collect();
		let mut order: Vec<_> = (0..declared).collect();
		order.extend(roots.iter().map(|root| root.index()));
		let mut reached: HashSet<_> = order.iter().copied().collect();
		let mut references = Vec::with_capacity(self.functions.len());
		while let Some(&position) = order.get(references.len()) {
			let function = self.program.functions[position].clone();
			let mut named: Vec<_> = function.references().collect();
			if let Some(source) = self.functions[position].source {
				for reference in &mut named {
					*reference = self.find(&mut places, source, *reference);
				}
			}
			for reference in &named {
				if let Reference::Function(needed) = reference
					&& reached.insert(needed.index())
				{
					order.push(needed.index());
				}
			}
			references.push(named);
		}
		order[declared..].rotate_left(roots.len());
		references[declared..].rotate_left(roots.len());
		self.place(&order, references)
	}

	/// What a name of an earlier program names in this one. The checker does not list the
	/// closures of a reused function, nor the functions that destroy a value: they follow the
	/// functions that need them. The last ones have the file of the entry.
	fn find(&mut self, places: &mut Places, source: usize, reference: Reference) -> Reference {
		let previous = &self.previous[source].program.identities;
		match reference {
			Reference::Module(module) => {
				let place = places.modules[&previous.modules[module.index()]];
				Reference::Module(ModuleId(place as u32))
			}
			Reference::Function(function) => {
				let identity = previous.functions[function.index()];
				let place = *places.functions.entry(identity).or_insert_with(|| {
					let found = find(&self.previous, identity);
					let (piece, mut needed) = found.expect("the code of a function");
					let entry = |program: &Program| program.function(program.entry).file.clone();
					let file = entry(&self.program);
					let previous = &self.previous[piece.source.unwrap()].program;
					if needed.file != file && needed.file == entry(previous) {
						Arc::make_mut(&mut needed).file = file;
					}
					self.program.functions.push(needed);
					self.functions.push(piece);
					self.functions.len() - 1
				});
				Reference::Function(FunctionId(place as u32))
			}
		}
	}

	/// Moves the functions to this order, with what each one names.
	fn place(mut self, order: &[usize], references: Vec<Vec<Reference>>) -> Placed {
		// A function that nothing else holds can change in its place.
		let previous = std::mem::take(&mut self.previous).into_iter();
		let previous: Vec<_> = previous.map(|previous| previous.program.layouts).collect();
		let mut functions = vec![FunctionId(0); self.functions.len()];
		for (place, &position) in (0..).zip(order) {
			functions[position] = FunctionId(place);
		}
		let named = references.iter().flatten().filter_map(|name| match name {
			Reference::Module(module) => Some(module.index()),
			Reference::Function(_) => None,
		});
		let mut kept: Vec<_> = named.collect::<HashSet<_>>().into_iter().collect();
		kept.sort_by_key(|&position| (self.modules[position].start, position));
		let mut modules = vec![ModuleId(0); self.modules.len()];
		for (place, &position) in (0..).zip(&kept) {
			modules[position] = ModuleId(place);
		}

		let mut names = HashMap::default();
		let mut functions_left: Vec<_> = self.program.functions.into_iter().map(Some).collect();
		let place = |(&position, mut named): (&usize, Vec<Reference>)| {
			let mut function = functions_left[position]
				.take()
				.expect("one place for each function");
			let name = unique_name(&mut names, &function);
			if name != function.name {
				Arc::make_mut(&mut function).name = name;
			}
			for name in &mut named {
				*name = match *name {
					Reference::Function(old) => Reference::Function(functions[old.index()]),
					Reference::Module(old) => Reference::Module(modules[old.index()]),
				};
			}
			if !function.references().eq(named.iter().copied()) {
				Arc::make_mut(&mut function).relocate(&named);
			}
			function
		};
		let placed: Vec<_> = order.iter().zip(references).map(place).collect();
		let types: Vec<_> = kept
			.iter()
			.map(|&i| self.program.modules[i].clone())
			.collect();
		let mut tables = vec![&self.program.layouts];
		tables.extend(&previous);
		let layouts = Layouts::needed(&tables, placed.iter().map(Arc::as_ref), &types);
		let mut tests = self.program.tests;
		for test in &mut tests {
			test.function = functions[test.function.index()];
		}
		let identities = Identities {
			functions: order.iter().map(|&i| self.functions[i].identity).collect(),
			modules: kept.iter().map(|&i| self.modules[i].identity).collect(),
		};
		let sites = order.iter().map(|&i| self.functions[i].sites.take());
		let sites = sites.collect();
		let limited = order.iter().map(|&i| self.functions[i].limited.clone());
		let lowered = Lowered {
			limited: limited.collect(),
			places: identities.functions.iter().copied().zip(0..).collect(),
			program: Program {
				layouts,
				modules: types,
				functions: placed,
				entry: functions[self.program.entry.index()],
				tests,
				libraries: self.program.libraries,
				identities,
			},
			unobserved: None,
		};
		Placed { lowered, sites }
	}
}

/// The name of a function, with a number after the first one that has it.
fn unique_name(names: &mut HashMap<String, usize>, function: &Function) -> String {
	let name = function.name.split('.').next().unwrap_or_default();
	let count = names.entry(name.to_owned()).or_default();
	*count += 1;
	match *count {
		1 => name.to_owned(),
		count => format!("{name}.{}", count - 1),
	}
}
