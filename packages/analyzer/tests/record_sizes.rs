//! Exact record sizes and per-file record counts (M3, `design/analyzer-data-model.md` §6).

use std::mem::size_of;
use std::path::Path;

use fa_analyzer::analysis::{
	Analysis, ArithEntry, CallInfo, FnInfo, NodeFlags, ObjectInfo, PatternInfo, TypeDecl,
};
use fa_analyzer::diagnostics::SourceSpan as AnalyzerSpan;
use fa_analyzer::flow::values::ValueOrigins;
use fa_analyzer::ids::{NodeId, Sym, SymbolId, TypeId};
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

	println!("analyzer record sizes:");
	println!("  View<'_>          = {view}");
	println!("  Symbol            = {symbol}");
	println!("  Resolution        = {resolution}");
	println!("  TypeEntry         = {type_entry}");
	println!("  TypeKind          = {type_kind}");
	println!("  NodeFlags         = {node_flags}");
	println!("  Scope             = {}", size_of::<Scope>());
	println!("  Analysis          = {}", size_of::<Analysis>());
	println!("  ArithEntry        = {}", size_of::<ArithEntry>());
	println!("  FnInfo            = {}", size_of::<FnInfo>());
	println!("  CallInfo          = {}", size_of::<CallInfo>());
	println!("  ObjectInfo        = {}", size_of::<ObjectInfo>());
	println!("  TypeDecl          = {}", size_of::<TypeDecl>());
	println!("  PatternInfo       = {}", size_of::<PatternInfo>());
	println!("  ValueOrigins      = {}", size_of::<ValueOrigins>());
	println!("  TypeId            = {}", size_of::<TypeId>());
	println!("  NodeId            = {}", size_of::<NodeId>());
	println!("  SymbolId          = {}", size_of::<SymbolId>());
	println!("  Sym               = {}", size_of::<Sym>());
	println!("  AnalyzerSpan      = {}", size_of::<AnalyzerSpan>());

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
	let typed_nodes = analysis
		.types
		.iter()
		.filter(|&&ty| ty != TypeId::UNSET)
		.count();
	let resolved_nodes = analysis
		.resolutions
		.iter()
		.filter(|&&resolution| resolution != Resolution::Unresolved)
		.count();
	let flagged_nodes = analysis
		.flags
		.iter()
		.filter(|&&flags| !flags.is_empty())
		.count();

	let sparse_entries = analysis.arith.len()
		+ analysis.coercions.len()
		+ analysis.forwards.len()
		+ analysis.loop_results.len()
		+ analysis.reference_layouts.len()
		+ analysis.reference_origins.len()
		+ analysis.reference_sensitive.len()
		+ analysis.compositions.len()
		+ analysis.intervals.len()
		+ analysis.instantiations.len()
		+ analysis.instantiated_methods.len()
		+ analysis.instantiation_origins.len()
		+ analysis.written_types.len()
		+ analysis.functions.len()
		+ analysis.function_owners.len()
		+ analysis.method_instantiations.len()
		+ analysis.calls.len()
		+ analysis.optional_receivers.len()
		+ analysis.optional_results.len()
		+ analysis.callback_types.len()
		+ analysis.requirement_args.len()
		+ analysis.escapes.len()
		+ analysis.non_escaping.len()
		+ analysis.type_decls.len()
		+ analysis.objects.len()
		+ analysis.moved_reads.len()
		+ analysis.patterns.len()
		+ analysis.constants.len()
		+ analysis.static_values.len()
		+ analysis.module_constants.len()
		+ analysis.comptime_branches.len()
		+ analysis.unrolled.len()
		+ analysis.unrolled_items.len()
		+ analysis.comptime_locals.len()
		+ analysis.parallel_operations.len()
		+ analysis.reactive_reads.len()
		+ analysis.reactive_writes.len()
		+ analysis.reactive_args.len()
		+ analysis.flush_after.len()
		+ analysis.relation_notifies.len()
		+ analysis.watches.len()
		+ analysis.externs.len()
		+ analysis.extern_calls.len()
		+ analysis.foreign_args.len()
		+ analysis.async_summaries.len()
		+ analysis.awaits.len()
		+ analysis.starts.len();

	let lines = source.bytes().filter(|&byte| byte == b'\n').count();
	println!(
		"record counts for {label} ({lines} lines, {} bytes):",
		source.len()
	);
	println!(
		"  tree: nodes={} (cap {}), spans={} (cap {}), source={} B",
		nodes,
		tree.nodes.capacity(),
		tree.spans.len(),
		tree.spans.capacity(),
		tree.source.len()
	);
	println!(
		"  symbols: {} symbols, {} scopes",
		analysis.symbols.symbol_count(),
		analysis.symbols.scopes().len()
	);
	println!("  types: {} entries in session store", session.types.len());
	println!(
		"  dense per-node: types={} ({} set), resolutions={} ({} resolved), flags={} ({} non-empty)",
		analysis.types.len(),
		typed_nodes,
		analysis.resolutions.len(),
		resolved_nodes,
		analysis.flags.len(),
		flagged_nodes
	);
	println!(
		"  sparse total={sparse_entries} (arith={}, coercions={}, intervals={}, calls={}, functions={}, objects={}, type_decls={}, written_types={}, non_escaping={}, moved_reads={}, async_summaries={})",
		analysis.arith.len(),
		analysis.coercions.len(),
		analysis.intervals.len(),
		analysis.calls.len(),
		analysis.functions.len(),
		analysis.objects.len(),
		analysis.type_decls.len(),
		analysis.written_types.len(),
		analysis.non_escaping.len(),
		analysis.moved_reads.len(),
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
