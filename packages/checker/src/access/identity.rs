//! The identity of a contract: what a caller can observe of it, without its place in the source.

use super::returns::{Owner, Projection};
use super::{Access, Root};
use crate::check::Checker;
use crate::checked::{self, Selection};
use crate::contracts::{Clause, Contract};
use crate::identity::identity;

impl Checker<'_> {
	pub(crate) fn contract_identity(&self, contract: &Contract) -> u64 {
		let fields = contract.fields.iter().map(|field| {
			let ty = self.types.identity(field.ty);
			(field.exit, field.parameter, &field.path, ty)
		});
		let conditions = |clauses: &[Clause]| {
			identity(clauses.iter().map(Clause::condition).collect::<Vec<_>>())
		};
		identity((
			self.access_identity(&contract.access),
			fields.collect::<Vec<_>>(),
			conditions(&contract.preconditions),
			conditions(&contract.guarantees),
		))
	}

	fn access_identity(&self, access: &Access) -> u64 {
		let types = &self.types;
		let requirements = access.requirements.iter().map(|&ty| types.identity(ty));
		let result = access.result.as_ref().map(
			|Owner {
			     root,
			     steps,
			     selection,
			 }| {
				(
					self.root_identity(*root),
					steps,
					self.selection_identity(*selection),
				)
			},
		);
		let projections = access.projections.iter().flat_map(|path| {
			let steps = path.iter().map(|step| match step {
				Projection::Index(ty, term) => identity(("index", types.identity(*ty), term)),
				Projection::Added(ty) => identity(("added", types.identity(*ty))),
				Projection::View(ty) => identity(("view", types.identity(*ty))),
				Projection::Field(ty, index) => identity(("field", types.identity(*ty), index)),
				Projection::Within => 0,
			});
			[identity(path.len())].into_iter().chain(steps)
		});
		let dependencies = access.dependencies.iter().map(|(position, dependent)| {
			let owner = match dependent.owner {
				checked::Owner::Parameter(index) => identity(index),
				checked::Owner::Module(id) => self.name_identity(self.globals.name_of(id)),
			};
			let fields = dependent.fields.iter();
			let fields: Vec<_> = fields
				.map(|&(ty, index)| (types.identity(ty), index))
				.collect();
			(
				position,
				owner,
				fields,
				self.selection_identity(dependent.selection),
			)
		});
		let changes = access.changes.iter().map(|effect| {
			let declared = types.identity(effect.declared);
			(
				declared,
				self.root_identity(effect.root),
				&effect.path,
				effect.invalidates,
			)
		});
		let loans = access
			.loans
			.iter()
			.map(|&(position, name)| (position, self.name_identity(name)));
		identity((
			requirements.collect::<Vec<_>>(),
			result,
			projections.collect::<Vec<_>>(),
			dependencies.collect::<Vec<_>>(),
			changes.collect::<Vec<_>>(),
			loans.collect::<Vec<_>>(),
			&access.taken,
		))
	}

	fn root_identity(&self, root: Root) -> u64 {
		match root {
			Root::Requirement(ty) => identity(("requirement", self.types.identity(ty))),
			Root::Parameter(position) => identity(("parameter", position)),
			Root::Module(name) => identity(("module", self.name_identity(name))),
			Root::Events => identity("events"),
		}
	}

	fn selection_identity(&self, selection: Selection) -> u64 {
		let Selection {
			owner,
			item,
			optional,
		} = selection;
		identity((
			self.types.identity(owner),
			self.types.identity(item),
			optional,
		))
	}
}
