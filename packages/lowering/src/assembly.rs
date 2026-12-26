//! Gives each function its place and its name in the program. The identities from the checker
//! find the functions of an earlier build again: one that nothing changed is shared with the
//! program of that build.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use fa_ir::{Function, FunctionId, Layouts, ModuleId, Program, Reference};

/// A program with what the next build needs to take functions from it.
#[derive(Clone, Debug)]
pub struct Lowered {
	pub program: Program,
	/// The identities of its functions and of its module values, in its order.
	functions: Vec<u64>,
	modules: Vec<u64>,
}

impl Lowered {
	/// The places of its functions.
	pub(super) fn places(&self) -> HashMap<u64, usize> {
		self.functions.iter().copied().zip(0..).collect()
	}
}

/// A program in the order of the checker, with functions that the final one does not need.
pub(super) struct Assembly<'a> {
	pub program: Program,
	pub functions: Vec<Piece>,
	pub modules: Vec<Module>,
	pub previous: Option<&'a Lowered>,
}

#[derive(Clone, Copy)]
pub(super) struct Piece {
	pub identity: u64,
	/// It comes from the earlier program, and still names what it named there.
	pub is_reused: bool,
}

pub(super) struct Module {
	pub identity: u64,
	/// Where the source declares it.
	pub start: usize,
}

/// Where each function and each module value of the earlier program is in this one.
struct Earlier {
	functions: Vec<Option<usize>>,
	modules: Vec<Option<usize>>,
}

impl Assembly<'_> {
	/// Keeps the functions that the files declare, then those that they, the tests and the
	/// entry need, in the order of their first use.
	pub(super) fn finish(mut self, declared: usize) -> Lowered {
		let mut earlier = self.earlier();
		let tests = self.program.tests.iter().map(|test| test.function);
		let roots: Vec<_> = tests.chain([self.program.entry]).collect();
		let mut order: Vec<_> = (0..declared).collect();
		order.extend(roots.iter().map(|root| root.index()));
		let mut reached: HashSet<_> = order.iter().copied().collect();
		let mut references = Vec::with_capacity(self.functions.len());
		while let Some(&position) = order.get(references.len()) {
			let function = self.program.functions[position].clone();
			let named: Vec<_> = if self.functions[position].is_reused {
				let named = function.references();
				named.map(|old| self.find(&mut earlier, old)).collect()
			} else {
				function.references().collect()
			};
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

	fn earlier(&self) -> Earlier {
		let Some(previous) = self.previous else {
			return Earlier {
				functions: Vec::new(),
				modules: Vec::new(),
			};
		};
		let find = |old: &[u64], new: &mut dyn Iterator<Item = u64>| {
			let new: HashMap<_, _> = new.zip(0..).collect();
			old.iter().map(|id| new.get(id).copied()).collect()
		};
		Earlier {
			functions: find(
				&previous.functions,
				&mut self.functions.iter().map(|f| f.identity),
			),
			modules: find(
				&previous.modules,
				&mut self.modules.iter().map(|m| m.identity),
			),
		}
	}

	/// What a name of the earlier program names in this one. The checker does not list the
	/// closures of a reused function, nor the functions that destroy a value: they follow the
	/// functions that need them. The last ones have the file of the entry.
	fn find(&mut self, earlier: &mut Earlier, reference: Reference) -> Reference {
		match reference {
			Reference::Module(module) => {
				let place = earlier.modules[module.index()].expect("a value that the file reads");
				Reference::Module(ModuleId(place as u32))
			}
			Reference::Function(function) => {
				let place = *earlier.functions[function.index()].get_or_insert_with(|| {
					let previous = self.previous.expect("the program of a reused function");
					let mut needed = previous.program.functions[function.index()].clone();
					let entry = |program: &Program| program.function(program.entry).file.clone();
					let file = entry(&self.program);
					if needed.file != file && needed.file == entry(&previous.program) {
						Arc::make_mut(&mut needed).file = file;
					}
					self.program.functions.push(needed);
					self.functions.push(Piece {
						identity: previous.functions[function.index()],
						is_reused: true,
					});
					self.functions.len() - 1
				});
				Reference::Function(FunctionId(place as u32))
			}
		}
	}

	/// Moves the functions to this order, with what each one names.
	fn place(self, order: &[usize], references: Vec<Vec<Reference>>) -> Lowered {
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

		let mut names = HashMap::new();
		let place = |(&position, mut named): (&usize, Vec<Reference>)| {
			let mut function = self.program.functions[position].clone();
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
		tables.extend(self.previous.map(|previous| &previous.program.layouts));
		let layouts = Layouts::needed(&tables, placed.iter().map(Arc::as_ref), &types);
		let mut tests = self.program.tests;
		for test in &mut tests {
			test.function = functions[test.function.index()];
		}
		Lowered {
			functions: order.iter().map(|&i| self.functions[i].identity).collect(),
			modules: kept.iter().map(|&i| self.modules[i].identity).collect(),
			program: Program {
				layouts,
				modules: types,
				functions: placed,
				entry: functions[self.program.entry.index()],
				tests,
			},
		}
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
