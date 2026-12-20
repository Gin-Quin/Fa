use std::sync::Arc;

use crate::ids::{FileId, NominalId, TypeId};
use crate::types::{Mode, TypeKind, TypeStore};
use crate::{Session, Severity};

fn declared(session: &Session, file: FileId, name: &str) -> TypeId {
	let analysis = session.analysis(file);
	let errors: Vec<_> = analysis
		.diagnostics
		.iter()
		.filter(|diagnostic| diagnostic.severity == Severity::Error)
		.collect();
	assert!(errors.is_empty(), "{errors:?}");
	analysis
		.symbols
		.symbols()
		.iter()
		.find(|symbol| session.types.syms.resolve(symbol.name) == name)
		.expect("type declaration")
		.ty
}

fn revision(session: &mut Session, source: &str) -> FileId {
	let file = session.set_source("main", Arc::from(source));
	session.analyze_file(file);
	file
}

fn nominal(types: &TypeStore, ty: TypeId) -> NominalId {
	let TypeKind::NamedUnion(nominal, _) = types.kind(ty) else {
		panic!("named union")
	};
	nominal
}

#[test]
fn retained_analysis_keeps_instance_payloads() {
	let mut session = Session::new();
	let before = revision(&mut session, include_str!("retained-instance-before.fa"));
	let old_type = declared(&session, before, "UnusedAfterEdit");
	let old_nominal = nominal(&session.types, old_type);
	let old_literal = session.types.string_literal("old");
	assert_eq!(session.types.payload(old_nominal, 0), old_literal);
	assert!(session.types.satisfies(old_literal, old_type));

	revision(&mut session, include_str!("retained-instance-after.fa"));
	assert_eq!(declared(&session, before, "UnusedAfterEdit"), old_type);
	let published = session.types.merger(None).ty(old_type);
	let consumer = TypeStore::view(session.types.global());
	let nominal = nominal(&consumer, published);
	let local_payload = session.types.payload(old_nominal, 0);
	let old_match = session
		.types
		.literal_member(old_literal, old_type, old_nominal);
	let cached_match = session.types.satisfies(old_literal, old_type);
	let published_payload = !consumer.payload(nominal, 0).is_unset();
	eprintln!(
		"local_payload_missing={}, literal_member={old_match:?}, cached_assignable={cached_match}, published_payload_present={published_payload}",
		local_payload.is_unset()
	);
	assert_eq!(
		(local_payload, old_match, cached_match, published_payload),
		(old_literal, Some(0), true, true)
	);
}

#[test]
fn retained_box_still_has_data_for_lowering() {
	let mut session = Session::new();
	let before = revision(&mut session, include_str!("retained-instance-before.fa"));
	let data_type = declared(&session, before, "OldBox");
	let nominal = nominal(&session.types, data_type);
	let original = session.types.payload(nominal, 0);
	assert!(matches!(
		session.types.kind(original),
		TypeKind::Collection(..)
	));
	revision(&mut session, include_str!("retained-instance-after.fa"));
	let current = session.types.payload(nominal, 0);
	eprintln!(
		"a data-bearing member now appears bare: {}",
		current.is_unset()
	);
	assert_eq!(current, original);
}

#[test]
fn rebuilt_instance_does_not_disagree_with_checker_cache() {
	let mut session = Session::new();
	let before = revision(&mut session, include_str!("retained-instance-before.fa"));
	let old_type = declared(&session, before, "ReusedAfterEdit");
	let literal = session.types.string_literal("reused");
	assert!(
		session
			.types
			.assignable(literal, old_type, Mode::Read)
			.is_ok()
	);
	let after = revision(&mut session, include_str!("retained-instance-after.fa"));
	let new_type = declared(&session, after, "ReusedAfterEdit");
	let nominal = nominal(&session.types, new_type);
	let uncached_result = session
		.types
		.literal_member(literal, new_type, nominal)
		.is_some();
	let cached_result = session
		.types
		.assignable(literal, new_type, Mode::Read)
		.is_ok();
	eprintln!(
		"reused_id={}, uncached_match={uncached_result}, cached_assignable={cached_result}",
		old_type == new_type
	);
	assert_eq!(cached_result, uncached_result);
}

#[test]
fn observed_diagnostics_after_member_payload_edit() {
	let before = include_str!("retained-instance-before.fa");
	let after = concat!(
		include_str!("retained-instance-after.fa"),
		"let used: ReusedAfterEdit = \"reused\"\n",
	);
	let mut session = Session::new();
	let before = revision(&mut session, before);
	assert!(
		session.diagnostics(before).is_empty(),
		"{:?}",
		session.diagnostics(before)
	);
	let updated = revision(&mut session, after);
	let (fresh, fresh_file) = crate::analyze_source(after);
	let code_ids = |session: &Session, file| {
		session
			.diagnostics(file)
			.iter()
			.map(|diagnostic| diagnostic.code.id)
			.collect::<Vec<_>>()
	};
	let reused = code_ids(&session, updated);
	let fresh = code_ids(&fresh, fresh_file);
	eprintln!("edited source: reused diagnostics={reused:?}, fresh diagnostics={fresh:?}");
	assert_eq!(fresh, ["E-TYPE-1"]);
	assert_eq!(reused, fresh);
}

#[test]
fn checker_cache_can_remember_a_placeholder_after_global_completion() {
	let global = crate::types::store::GlobalStore::new();
	let mut producer = TypeStore::view(&global);
	let module = producer.module("review");
	let key = producer.decl_key(module, &["Choice"], 0);
	let name = producer.syms.intern("Data");
	let members = producer.intern_sym_list(&[name]);
	let nominal = producer.intern_nominal(crate::types::NominalInfo {
		key,
		args: crate::ids::ListId::EMPTY,
		kind: crate::types::NominalKind::Union,
		members,
	});
	let published = producer.merger(None).nominal(nominal);
	let declared = producer.string_literal("token");
	let global_literal = producer.merger(None).ty(declared);
	let mut reader = TypeStore::view(&global);
	reader.set_payloads(published, vec![TypeId::UNSET]);
	let member = reader.member(published, 0);
	let literal = reader.string_literal("token");
	assert_eq!(literal, global_literal);
	assert!(!reader.satisfies(literal, member));
	producer.set_payloads(nominal, vec![declared]);
	assert_eq!(producer.merger(None).nominal(nominal), published);
	reader.set_payloads(published, vec![literal]);
	let cached = reader.satisfies(literal, member);
	let payload = reader.payload(published, 0);
	let text = match reader.kind(payload) {
		TypeKind::StringLit(sym) => Some(reader.syms.resolve(sym)),
		_ => None,
	};
	let expected = text == Some("token");
	eprintln!("payload={text:?}, cached_literal_acceptance={cached}");
	assert_eq!(cached, expected);
}
