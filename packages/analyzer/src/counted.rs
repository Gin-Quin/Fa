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
		bump(self.iterated_entries);
		Some(item)
	}
}

fn bump(counter: &Cell<u64>) {
	counter.set(counter.get().saturating_add(1));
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
		self.maximum_key.set(Some(
			self.maximum_key
				.get()
				.map_or(key.0, |current| current.max(key.0)),
		));
	}

	pub fn insert(&mut self, key: NodeId, value: V) -> Option<V> {
		bump(&self.inserts);
		self.record_key(key);
		self.inner.insert(key, value)
	}

	pub fn get(&self, key: &NodeId) -> Option<&V> {
		bump(&self.lookups);
		self.record_key(*key);
		self.inner.get(key)
	}

	pub fn contains_key(&self, key: &NodeId) -> bool {
		bump(&self.lookups);
		self.record_key(*key);
		self.inner.contains_key(key)
	}

	pub fn remove(&mut self, key: &NodeId) -> Option<V> {
		bump(&self.removes);
		self.record_key(*key);
		self.inner.remove(key)
	}

	pub fn iter(&self) -> CountedIterator<'_, hash_map::Iter<'_, NodeId, V>> {
		bump(&self.iterations);
		CountedIterator {
			inner: self.inner.iter(),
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

	type FileRecord = (String, usize, [TableSnapshot; 3]);
	static RECORDS: OnceLock<Mutex<Vec<FileRecord>>> = OnceLock::new();

	fn lock() -> std::sync::MutexGuard<'static, Vec<FileRecord>> {
		RECORDS
			.get_or_init(|| Mutex::new(Vec::new()))
			.lock()
			.unwrap_or_else(|poisoned| poisoned.into_inner())
	}

	pub fn record_file(module: &str, node_count: usize, tables: [TableSnapshot; 3]) {
		lock().push((module.to_string(), node_count, tables));
	}

	pub fn print_report() {
		let mut guard = lock();
		if guard.is_empty() {
			return;
		}
		guard.sort_by(|left, right| left.0.cmp(&right.0));
		if std::env::var_os("FA_WALKER_COUNTS_PER_UNIT").is_some() {
			eprintln!(
				"module\tnodes\ttable\tinserts\tlookups\tremoves\titerations\twalked\tentries\tcapacity\tmaximum_key\tout_of_bounds\trow_bytes"
			);
			for (module, nodes, tables) in guard.iter() {
				for table in tables {
					let out_of_bounds = table.maximum_key.is_some_and(|key| key as usize >= *nodes);
					eprintln!(
						"{module}\t{nodes}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{out_of_bounds}\t{}",
						table.name,
						table.inserts,
						table.lookups,
						table.removes,
						table.iterations,
						table.iterated_entries,
						table.entries_at_end,
						table.capacity_at_end,
						table.maximum_key,
						table.row_bytes
					);
				}
			}
		}
		let total_nodes: u64 = guard.iter().map(|(_, nodes, _)| *nodes as u64).sum();
		let maximum_nodes = guard.iter().map(|(_, nodes, _)| *nodes).max().unwrap_or(0);
		eprintln!(
			"walker-counts: walks={} nodes={total_nodes} maximum_nodes={maximum_nodes}",
			guard.len()
		);
		for index in 0..3 {
			let first = guard[0].2[index];
			let (mut inserts, mut lookups, mut removes, mut iterations, mut walked) =
				(0, 0, 0, 0, 0);
			let (mut entries, mut maximum_entries, mut capacity, mut maximum_capacity) =
				(0, 0, 0, 0);
			let mut maximum_key: Option<u32> = None;
			let mut out_of_bounds = 0u64;
			for (_, nodes, tables) in guard.iter() {
				let table = tables[index];
				inserts += table.inserts;
				lookups += table.lookups;
				removes += table.removes;
				iterations += table.iterations;
				walked += table.iterated_entries;
				entries += table.entries_at_end;
				maximum_entries = maximum_entries.max(table.entries_at_end);
				capacity += table.capacity_at_end;
				maximum_capacity = maximum_capacity.max(table.capacity_at_end);
				if let Some(key) = table.maximum_key {
					maximum_key = Some(maximum_key.map_or(key, |current| current.max(key)));
					out_of_bounds += u64::from(key as usize >= *nodes);
				}
			}
			let ops_per_node = (inserts + lookups) as f64 / total_nodes.max(1) as f64;
			eprintln!(
				"  {:<18} inserts={inserts} lookups={lookups} ops/node={ops_per_node:.4} removes={removes} iterations={iterations}/{walked} entries={entries} (max {maximum_entries}) capacity={capacity} (max {maximum_capacity}) maximum_key={maximum_key:?} out_of_bounds={out_of_bounds} row_bytes={}",
				first.name, first.row_bytes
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
		let pairs: Vec<_> = map.iter().map(|(&key, &value)| (key, value)).collect();
		assert_eq!(pairs, vec![(NodeId(4), 44)]);

		let snapshot = map.snapshot("test_map");
		assert_eq!(snapshot.inserts, 3);
		assert_eq!(snapshot.lookups, 4);
		assert_eq!(snapshot.removes, 2);
		assert_eq!(snapshot.iterations, 1);
		assert_eq!(snapshot.iterated_entries, 1);
		assert_eq!(snapshot.entries_at_end, 1);
		assert_eq!(snapshot.maximum_key, Some(99));
		assert_eq!(snapshot.row_bytes, std::mem::size_of::<(NodeId, u64)>());
		assert!(snapshot.capacity_at_end >= 1);
	}
}
