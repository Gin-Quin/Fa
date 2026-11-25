//! Operation and occupancy counters for walker candidate maps (M2,
//! `design/analyzer-data-model.md` §6). Compiled only under the opt-in
//! `walker-counts` Cargo feature (and in unit tests).

use std::cell::Cell;
use std::collections::hash_map;

use rustc_hash::FxHashMap;

use crate::ids::NodeId;

/// Snapshot of one map's counters at the end of a file walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableSnapshot {
	pub name: &'static str,
	pub inserts: u64,
	pub lookups: u64,
	pub removes: u64,
	pub iterations: u64,
	pub iterated_entries: u64,
	pub entries_at_end: u64,
	pub capacity_at_end: u64,
	pub maximum_key: Option<u32>,
	pub row_bytes: usize,
}

/// Iterator wrapper that counts each entry yielded.
pub struct CountedIterator<'map, I> {
	inner: I,
	iterated_entries: &'map Cell<u64>,
}

impl<I: Iterator> Iterator for CountedIterator<'_, I> {
	type Item = I::Item;

	fn next(&mut self) -> Option<Self::Item> {
		let item = self.inner.next()?;
		self.iterated_entries
			.set(self.iterated_entries.get().saturating_add(1));
		Some(item)
	}
}

/// Thin counting wrapper around `FxHashMap<NodeId, V>`.
#[derive(Debug)]
pub struct CountedMap<V> {
	inner: FxHashMap<NodeId, V>,
	inserts: Cell<u64>,
	lookups: Cell<u64>,
	removes: Cell<u64>,
	iterations: Cell<u64>,
	iterated_entries: Cell<u64>,
	maximum_key: Cell<Option<u32>>,
}

impl<V> Default for CountedMap<V> {
	fn default() -> Self {
		Self {
			inner: FxHashMap::default(),
			inserts: Cell::new(0),
			lookups: Cell::new(0),
			removes: Cell::new(0),
			iterations: Cell::new(0),
			iterated_entries: Cell::new(0),
			maximum_key: Cell::new(None),
		}
	}
}

impl<V> CountedMap<V> {
	fn record_key(&self, key: NodeId) {
		let updated = match self.maximum_key.get() {
			Some(current) => current.max(key.0),
			None => key.0,
		};
		self.maximum_key.set(Some(updated));
	}

	pub fn insert(&mut self, key: NodeId, value: V) -> Option<V> {
		self.inserts.set(self.inserts.get().saturating_add(1));
		self.record_key(key);
		self.inner.insert(key, value)
	}

	pub fn get(&self, key: &NodeId) -> Option<&V> {
		self.lookups.set(self.lookups.get().saturating_add(1));
		self.record_key(*key);
		self.inner.get(key)
	}

	pub fn contains_key(&self, key: &NodeId) -> bool {
		self.lookups.set(self.lookups.get().saturating_add(1));
		self.record_key(*key);
		self.inner.contains_key(key)
	}

	pub fn remove(&mut self, key: &NodeId) -> Option<V> {
		self.removes.set(self.removes.get().saturating_add(1));
		self.record_key(*key);
		self.inner.remove(key)
	}

	pub fn iter(&self) -> CountedIterator<'_, hash_map::Iter<'_, NodeId, V>> {
		self.iterations.set(self.iterations.get().saturating_add(1));
		CountedIterator {
			inner: self.inner.iter(),
			iterated_entries: &self.iterated_entries,
		}
	}

	pub fn keys(&self) -> CountedIterator<'_, hash_map::Keys<'_, NodeId, V>> {
		self.iterations.set(self.iterations.get().saturating_add(1));
		CountedIterator {
			inner: self.inner.keys(),
			iterated_entries: &self.iterated_entries,
		}
	}

	pub fn values(&self) -> CountedIterator<'_, hash_map::Values<'_, NodeId, V>> {
		self.iterations.set(self.iterations.get().saturating_add(1));
		CountedIterator {
			inner: self.inner.values(),
			iterated_entries: &self.iterated_entries,
		}
	}

	pub fn snapshot(&self, name: &'static str) -> TableSnapshot {
		TableSnapshot {
			name,
			inserts: self.inserts.get(),
			lookups: self.lookups.get(),
			removes: self.removes.get(),
			iterations: self.iterations.get(),
			iterated_entries: self.iterated_entries.get(),
			entries_at_end: self.inner.len() as u64,
			capacity_at_end: self.inner.capacity() as u64,
			maximum_key: self.maximum_key.get(),
			row_bytes: std::mem::size_of::<(NodeId, V)>(),
		}
	}
}

#[cfg(feature = "walker-counts")]
mod collector {
	use std::sync::{Mutex, OnceLock};

	use super::TableSnapshot;

	struct FileRecord {
		module: String,
		node_count: usize,
		tables: [TableSnapshot; 4],
	}

	static RECORDS: OnceLock<Mutex<Vec<FileRecord>>> = OnceLock::new();

	fn records() -> &'static Mutex<Vec<FileRecord>> {
		RECORDS.get_or_init(|| Mutex::new(Vec::new()))
	}

	/// Records the four walker tables at the end of a file walk.
	pub fn record_file(module: &str, node_count: usize, tables: [TableSnapshot; 4]) {
		let mut guard = records()
			.lock()
			.unwrap_or_else(|poisoned| poisoned.into_inner());
		guard.push(FileRecord {
			module: module.to_string(),
			node_count,
			tables,
		});
	}

	/// Prints per-unit (when `FA_WALKER_COUNTS_PER_UNIT=1`) and summed counts to stderr.
	pub fn print_report() {
		let mut guard = records()
			.lock()
			.unwrap_or_else(|poisoned| poisoned.into_inner());
		if guard.is_empty() {
			return;
		}
		guard.sort_by(|left, right| left.module.cmp(&right.module));
		let per_unit = std::env::var_os("FA_WALKER_COUNTS_PER_UNIT").is_some();
		if per_unit {
			eprintln!(
				"walker-counts per-unit: module\tnodes\ttable\tinserts\tlookups\tremoves\titerations\twalked\tentries\tcapacity\tmax_key\tout_of_bounds\trow_bytes"
			);
			for record in guard.iter() {
				for table in &record.tables {
					let out_of_bounds = table
						.maximum_key
						.is_some_and(|key| key as usize >= record.node_count);
					eprintln!(
						"{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}\t{}",
						record.module,
						record.node_count,
						table.name,
						table.inserts,
						table.lookups,
						table.removes,
						table.iterations,
						table.iterated_entries,
						table.entries_at_end,
						table.capacity_at_end,
						table.maximum_key,
						out_of_bounds,
						table.row_bytes
					);
				}
			}
		}

		let walks = guard.len();
		let total_nodes: u64 = guard.iter().map(|record| record.node_count as u64).sum();
		let maximum_nodes: usize = guard
			.iter()
			.map(|record| record.node_count)
			.max()
			.unwrap_or(0);
		eprintln!(
			"walker-counts summary: walks={walks} total_nodes={total_nodes} max_nodes={maximum_nodes}"
		);
		eprintln!(
			"  {:<20} {:>10} {:>10} {:>9} {:>8} {:>6} {:>8} {:>9} {:>9} {:>10} {:>10} {:>10} {:>6} {:>9}",
			"table",
			"inserts",
			"lookups",
			"ops/node",
			"removes",
			"iters",
			"walked",
			"entries",
			"max_ent",
			"capacity",
			"max_cap",
			"max_key",
			"oob",
			"row_bytes"
		);
		for index in 0..4 {
			let name = guard[0].tables[index].name;
			let row_bytes = guard[0].tables[index].row_bytes;
			let mut inserts = 0u64;
			let mut lookups = 0u64;
			let mut removes = 0u64;
			let mut iterations = 0u64;
			let mut iterated_entries = 0u64;
			let mut entries_at_end = 0u64;
			let mut maximum_entries = 0u64;
			let mut capacity_at_end = 0u64;
			let mut maximum_capacity = 0u64;
			let mut maximum_key: Option<u32> = None;
			let mut out_of_bounds_walks = 0u64;
			for record in guard.iter() {
				let table = &record.tables[index];
				inserts += table.inserts;
				lookups += table.lookups;
				removes += table.removes;
				iterations += table.iterations;
				iterated_entries += table.iterated_entries;
				entries_at_end += table.entries_at_end;
				maximum_entries = maximum_entries.max(table.entries_at_end);
				capacity_at_end += table.capacity_at_end;
				maximum_capacity = maximum_capacity.max(table.capacity_at_end);
				if let Some(key) = table.maximum_key {
					maximum_key = Some(maximum_key.map_or(key, |current| current.max(key)));
					if key as usize >= record.node_count {
						out_of_bounds_walks += 1;
					}
				}
			}
			let ops_per_node = if total_nodes > 0 {
				(inserts + lookups) as f64 / total_nodes as f64
			} else {
				0.0
			};
			let max_key_text = maximum_key.map_or_else(|| "-".to_string(), |key| key.to_string());
			eprintln!(
				"  {name:<20} {inserts:>10} {lookups:>10} {ops_per_node:>9.4} {removes:>8} {iterations:>6} {iterated_entries:>8} {entries_at_end:>9} {maximum_entries:>9} {capacity_at_end:>10} {maximum_capacity:>10} {max_key_text:>10} {out_of_bounds_walks:>6} {row_bytes:>9}"
			);
		}
		guard.clear();
	}
}

#[cfg(feature = "walker-counts")]
pub use collector::{print_report, record_file};

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn counted_map_tracks_exact_operation_counts() {
		let mut map: CountedMap<u64> = CountedMap::default();
		assert_eq!(map.insert(NodeId(4), 40), None);
		assert_eq!(map.insert(NodeId(12), 120), None);
		assert_eq!(map.insert(NodeId(4), 44), Some(40));
		assert_eq!(map.get(&NodeId(4)), Some(&44));
		assert_eq!(map.get(&NodeId(99)), None);
		assert!(map.contains_key(&NodeId(12)));
		assert!(!map.contains_key(&NodeId(7)));
		assert_eq!(map.remove(&NodeId(12)), Some(120));
		assert_eq!(map.remove(&NodeId(50)), None);

		let pairs: Vec<(NodeId, u64)> = map.iter().map(|(&key, &value)| (key, value)).collect();
		assert_eq!(pairs, vec![(NodeId(4), 44)]);
		let keys: Vec<NodeId> = map.keys().copied().collect();
		assert_eq!(keys, vec![NodeId(4)]);
		let values: Vec<u64> = map.values().copied().collect();
		assert_eq!(values, vec![44]);

		let snapshot = map.snapshot("test_map");
		assert_eq!(snapshot.name, "test_map");
		assert_eq!(snapshot.inserts, 3);
		assert_eq!(snapshot.lookups, 4);
		assert_eq!(snapshot.removes, 2);
		assert_eq!(snapshot.iterations, 3);
		assert_eq!(snapshot.iterated_entries, 3);
		assert_eq!(snapshot.entries_at_end, 1);
		assert!(snapshot.capacity_at_end >= 1);
		assert_eq!(snapshot.maximum_key, Some(99));
		assert_eq!(snapshot.row_bytes, std::mem::size_of::<(NodeId, u64)>());
	}
}
