// Uses the helpers of `packages/analyzer/src/types/ownership/tests.rs` (`field`, `parameter`, `task`, `nominal`).
fn declared(session: &crate::Session, file: crate::ids::FileId, name: &str) -> TypeId {
	let analysis = session.analysis(file);
	assert!(
		analysis
			.diagnostics
			.iter()
			.all(|diagnostic| diagnostic.severity != crate::Severity::Error),
		"{name}: {:?}",
		analysis.diagnostics
	);
	analysis
		.symbols
		.symbols()
		.iter()
		.find(|symbol| session.types.syms.resolve(symbol.name) == name)
		.unwrap_or_else(|| panic!("no declaration for {name}"))
		.ty
}

fn analyze(session: &mut crate::Session, text: &str) -> crate::ids::FileId {
	let file = session.set_source("main", std::sync::Arc::from(text));
	session.analyze_file(file);
	file
}

#[test]
fn an_instance_of_a_generic_union_without_data_yet_stays_unfinished() {
	let mut types = TypeStore::new();
	let (param, parameter) = parameter(&mut types, false);
	let key = types.param(param).owner;
	let data = types.syms.intern("Data");
	let members = types.intern_sym_list(&[data]);
	let args = types.list(&[parameter]);
	let info = NominalInfo {
		key,
		args,
		kind: NominalKind::Union,
		members,
	};
	let generic = types.intern_nominal(info);
	types.set_generic_nominal(key, generic, vec![param]);
	let task = task(&mut types);
	let args = types.list(&[task]);
	let instance = types.nominal_instance(info, args);
	let member = types.member(instance, 0);
	assert_eq!(types.ownership(member), Ownership::Unresolved);
	types.set_payloads(generic, vec![parameter]);
	assert_eq!(types.nominal_instance(info, args), instance);
	assert_eq!(types.ownership(member), Ownership::Unique);
}

#[test]
fn an_edited_generic_union_rebuilds_its_instances() {
	let mut session = crate::Session::new();
	let file = analyze(&mut session, include_str!("revised-generic-before.fa"));
	let before = declared(&session, file, "Concrete");
	assert_eq!(session.types.ownership(before), Ownership::Ordinary);
	let file = analyze(&mut session, include_str!("revised-generic-after.fa"));
	let fresh = declared(&session, file, "FreshArgument");
	let after = declared(&session, file, "Concrete");
	assert_eq!(before, after, "the instance keeps its identity");
	assert_eq!(session.types.ownership(fresh), Ownership::Structure);
	assert_eq!(session.types.ownership(after), Ownership::Structure);
}

#[test]
fn completed_global_data_replace_a_local_placeholder() {
	let global = GlobalStore::new();
	let mut publisher = TypeStore::view(&global);
	let local = nominal(&mut publisher, "Choice", NominalKind::Union, &["Data"]);
	// the nominal is published before its data (`Merger`, split publication)
	let published = publisher.merger(None).nominal(local);
	let mut reader = TypeStore::view(&global);
	assert!(!reader.has_payloads(published));
	reader.set_payloads(published, vec![TypeId::UNSET]);
	let array = publisher.array(TypeId::INTEGER);
	publisher.set_payloads(local, vec![array]);
	assert_eq!(publisher.merger(None).nominal(local), published);
	let array = reader.array(TypeId::INTEGER);
	reader.set_payloads(published, vec![array]);
	let member = reader.member(published, 0);
	assert_eq!(reader.ownership(member), Ownership::Structure);
}
