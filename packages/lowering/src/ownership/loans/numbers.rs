//! Sets of values of the modules, one bit for each: the pass adds a whole set to another at each
//! call.

use fa_ir::ModuleId;

/// The last word is never empty, so two equal sets have the same words.
#[derive(Clone, Default, PartialEq)]
pub(super) struct Modules(Vec<u64>);

impl Modules {
	pub fn insert(&mut self, module: ModuleId) {
		let (word, bit) = (module.index() / 64, module.index() % 64);
		if self.0.len() <= word {
			self.0.resize(word + 1, 0);
		}
		self.0[word] |= 1 << bit;
	}

	pub fn extend(&mut self, other: &Self) {
		if self.0.len() < other.0.len() {
			self.0.resize(other.0.len(), 0);
		}
		for (word, added) in self.0.iter_mut().zip(&other.0) {
			*word |= added;
		}
	}

	pub fn iter(&self) -> impl Iterator<Item = ModuleId> {
		(0..).zip(&self.0).flat_map(|(position, &word)| {
			let bits = (0..64).filter(move |bit| word >> bit & 1 == 1);
			bits.map(move |bit| ModuleId(64 * position + bit))
		})
	}
}
