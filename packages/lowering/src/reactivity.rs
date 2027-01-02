//! Adds to a whole program the sources of the places that an observer can follow, what each
//! observer reads and what the program changes. `design/lowering.md` gives the rules.

mod code;
mod conflicts;
mod frame;
mod known;
mod parts;
mod signatures;
mod sources;
mod writer;

use std::sync::Arc;

use fa_checker::identity;
use fa_ir::{Function, FunctionId, ModuleId, Program, Type};
use fa_parallel::{BATCH, in_parallel};

pub(crate) use conflicts::check;
pub(crate) use parts::Reach;
use signatures::{Signatures, source_type};
use sources::Sources;
use writer::Writer;

/// The program for the engines, or none when nothing in it can observe a place. A function that
/// the pass does not change is the same in both.
pub fn observe(program: &Program) -> Option<Program> {
	if !has_observers(program) {
		return None;
	}
	let sources = Sources::new(program);
	let signatures = Signatures::new(&sources);
	let mut modules = program.modules.clone();
	let mut identities = program.identities.clone();
	let module_sources: Vec<_> = (0..program.modules.len() as u32)
		.map(|module| {
			sources.module_has_source(ModuleId(module)).then(|| {
				modules.push(source_type(&program.modules[module as usize]));
				if let Some(&followed) = program.identities.modules.get(module as usize) {
					identities.modules.push(identity(("source", followed)));
				}
				ModuleId(modules.len() as u32 - 1)
			})
		})
		.collect();
	let functions: Vec<_> = (0..).map(FunctionId).zip(&program.functions).collect();
	let changes_types = sources.changes_signatures();
	let write = |batch: &[(FunctionId, &Arc<Function>)]| {
		let functions = batch.iter().map(|&(id, function)| {
			if !changes_types && !sources.uses_source(id) {
				return function.clone();
			}
			let written = Writer::new(&sources, &signatures, &module_sources, id).function();
			match written == **function && signatures.layouts.is_none() {
				true => function.clone(),
				false => Arc::new(written),
			}
		});
		functions.collect::<Vec<_>>()
	};
	let written = in_parallel(functions.chunks(BATCH), write);
	Some(Program {
		layouts: signatures
			.layouts
			.clone()
			.unwrap_or_else(|| program.layouts.clone()),
		modules: modules
			.into_iter()
			.map(|ty| signatures.written(ty))
			.collect(),
		functions: written.into_iter().flatten().collect(),
		entry: program.entry,
		tests: program.tests.clone(),
		libraries: program.libraries.clone(),
		identities,
	})
}

fn has_observers(program: &Program) -> bool {
	let functions = program.functions.iter();
	let mut locals = functions.flat_map(|function| &function.locals);
	locals.any(|local| local.value_type == Type::Observer)
}
