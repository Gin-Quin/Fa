//! The types of the functions that receive the source of a parameter.

use fa_ir::{Layouts, Ownership, Parameter, Type};

use super::code::is_selection;
use super::sources::Sources;

pub(super) struct Signatures<'a> {
	sources: &'a Sources<'a>,
	/// Whether a type of the program changes.
	is_needed: bool,
	/// Those of the output, when one of them changes.
	pub layouts: Option<Layouts>,
}

pub(super) fn optional_source() -> Type {
	Type::Union(vec![Type::Source, Type::None])
}

/// The type of the source of a module value of this type. What a reference leads to can have none.
pub(super) fn source_type(module: &Type) -> Type {
	match is_selection(module) {
		true => optional_source(),
		false => Type::Source,
	}
}

impl<'a> Signatures<'a> {
	pub fn new(sources: &'a Sources<'a>) -> Self {
		let mut signatures = Self {
			sources,
			is_needed: sources.changes_signatures(),
			layouts: None,
		};
		// Only an unfolded definition has the order of the types that the functions use.
		let references = sources.program.layouts.references();
		let definitions = references.map(|reference| match &reference {
			Type::Recursive(edge) => (edge.key(), reference.unfold().clone()),
			_ => unreachable!("a reference to a layout"),
		});
		let definitions: Vec<_> = definitions.collect();
		let written = definitions.iter();
		let written = written.map(|(key, ty)| (*key, signatures.written(ty.clone())));
		let written: Vec<_> = written.collect();
		if written != definitions {
			signatures.layouts = Some(Layouts::new(written));
		}
		signatures
	}

	pub fn written(&self, mut ty: Type) -> Type {
		if self.is_needed {
			self.write(&mut ty);
		}
		ty
	}

	fn write(&self, ty: &mut Type) {
		if let (Type::Recursive(edge), Some(layouts)) = (&*ty, &self.layouts) {
			*ty = layouts.reference(edge.key());
			return;
		}
		let given = match ty {
			Type::Function(signature) => {
				let parameters = 0..signature.parameters.len();
				Vec::from_iter(parameters.map(|i| self.sources.of_signature(signature, i)))
			}
			_ => Vec::new(),
		};
		ty.each_part(&mut |part| self.write(part));
		if let Type::Function(signature) = ty {
			let parameters = std::mem::take(&mut signature.parameters).into_iter();
			let source = || Parameter {
				ownership: Ownership::Borrowed,
				value_type: optional_source(),
				is_followed: false,
			};
			let parameters = parameters.zip(given);
			let parameters = parameters.flat_map(|(parameter, (has_source, is_followed))| {
				let parameter = Parameter {
					is_followed,
					..parameter
				};
				has_source.then(source).into_iter().chain([parameter])
			});
			signature.parameters = parameters.collect();
		}
	}
}
