//! Exact record sizes and per-file record counts (M3, `design/analyzer-data-model.md` §6).

use std::mem::size_of;
use std::path::Path;

use fa_analyzer::analysis::{Analysis, NodeFlags};
use fa_analyzer::flow::values::ValueOrigins;
use fa_analyzer::ids::TypeId;
use fa_analyzer::symbols::{Resolution, Scope, Symbol};
use fa_analyzer::syntax::View;
use fa_analyzer::types::TypeKind;
use fa_analyzer::types::store::TypeEntry;

#[test]
fn record_sizes() {
	let view = size_of::<View<'_>>();
	let symbol = size_of::<Symbol>();
	let resolution = size_of::<Resolution>();
	let type_entry = size_of::<TypeEntry>();
	let type_kind = size_of::<TypeKind>();
	let node_flags = size_of::<NodeFlags>();

	println!(
		"analyzer record sizes: View={view} Symbol={symbol} Resolution={resolution} TypeEntry={type_entry} TypeKind={type_kind} NodeFlags={node_flags} Scope={} Analysis={} ValueOrigins={}",
		size_of::<Scope>(),
		size_of::<Analysis>(),
		size_of::<ValueOrigins>()
	);
	assert_eq!(view, 112);
	assert_eq!(symbol, 60);
	assert_eq!(resolution, 12);
	assert_eq!(type_entry, 32);
	assert_eq!(type_kind, 12);
	assert_eq!(node_flags, 4);
}

fn report_file_counts(label: &str, source: &str) {
	let (session, file) = fa_analyzer::analyze_source(source);
	let tree = session.tree(file);
	let analysis = session.analysis(file);
	let nodes = tree.nodes.len();
	let capacity = tree.nodes.capacity();
	let unused = (capacity - nodes) as f64 / capacity.max(1) as f64 * 100.0;
	let typed = analysis
		.types
		.iter()
		.filter(|&&t| t != TypeId::UNSET)
		.count();
	let resolved = analysis
		.resolutions
		.iter()
		.filter(|&&r| r != Resolution::Unresolved)
		.count();
	let flagged = analysis.flags.iter().filter(|&&f| !f.is_empty()).count();
	println!(
		"{label}: nodes={nodes} cap={capacity} unused={unused:.2}% symbols={} scopes={} types={} typed={typed} resolved={resolved} flagged={flagged} (written_types={} arith={} calls={} functions={} intervals={} objects={} async_summaries={})",
		analysis.symbols.symbol_count(),
		analysis.symbols.scopes().len(),
		session.types.len(),
		analysis.written_types.len(),
		analysis.arith.len(),
		analysis.calls.len(),
		analysis.functions.len(),
		analysis.intervals.len(),
		analysis.objects.len(),
		analysis.async_summaries.len()
	);
	assert!(nodes > 0);
	assert_eq!(analysis.types.len(), nodes);
	assert_eq!(analysis.resolutions.len(), nodes);
	assert_eq!(analysis.flags.len(), nodes);
}

#[test]
fn record_counts_on_large_file() {
	if let Ok(paths) = std::env::var("FA_RECORD_COUNT_FILES") {
		for path in paths.split(':').filter(|entry| !entry.is_empty()) {
			let source = std::fs::read_to_string(Path::new(path))
				.unwrap_or_else(|error| panic!("failed to read {path}: {error}"));
			report_file_counts(path, &source);
		}
		return;
	}
	let mut generated = String::from("type Point = { x: Integer, y: Integer }\n");
	for index in 0..40 {
		generated.push_str(&format!(
			"function compute{index} = (value: Integer): Integer => {{\n\tmutable total = value + {index}\n\tlet point = Point {{ x = total, y = value * 2 }}\n\tfor step in 0..4 {{\n\t\ttotal += point.x + step\n\t}}\n\ttotal\n}}\n"
		));
	}
	report_file_counts("synthetic-40-functions", &generated);
}
