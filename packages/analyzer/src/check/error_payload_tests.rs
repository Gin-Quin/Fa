use std::sync::Arc;

use super::test_support::{analyzed, codes};
use crate::session::Session;
use crate::types::Ownership;

/// The `MEM005` diagnostics of `source`.
fn payload_messages(source: &str) -> Vec<(String, String)> {
	let (session, file) = crate::analyze_source(source);
	session
		.diagnostics(file)
		.iter()
		.filter(|diagnostic| diagnostic.code.id == "MEM005")
		.map(|diagnostic| {
			let span = diagnostic.location.span;
			let text = source[span.start as usize..span.end as usize].to_string();
			(text, diagnostic.message.clone())
		})
		.collect()
}

#[test]
fn a_unique_error_payload_is_rejected_at_its_declaration() {
	for (payload, owner) in [
		("Task<Integer>", "its payload `Task<Integer>` is unique"),
		(
			"{ task: Task<Integer> }",
			"`task` in its payload is `Task<Integer>`",
		),
		(
			"Array<Task<Integer>>",
			"an item of its payload is `Task<Integer>`",
		),
		(
			"(String, Task<Integer>?)",
			"the item `[1]` of its payload is `Task<Integer>`",
		),
	] {
		let source = format!("type Failure = Errors {{ Bad = {payload} }}\n");
		let found = payload_messages(&source);
		assert_eq!(found.len(), 1, "{source}: {found:?}");
		let (text, message) = &found[0];
		assert_eq!(text, payload);
		assert!(
			message.starts_with("`Failure.Bad` owns a unique value"),
			"{message}"
		);
		assert!(message.contains(owner), "{message}");
		assert!(
			message.contains("an identifier, a path or a message"),
			"{message}"
		);
	}
}

#[test]
fn each_member_with_a_unique_payload_has_its_own_diagnostic() {
	let source = "type Failure = Errors {\n\
		\tFirst = { task: Task<Integer> }\n\
		\tPlain = { message: String }\n\
		\tSecond = { tasks: Array<Task<Integer>>, other: Task<String> }\n\
		}\n";
	let found = payload_messages(source);
	assert_eq!(found.len(), 2, "{found:?}");
	assert!(found[0].1.starts_with("`Failure.First`"), "{found:?}");
	// the shortest path is named, the first field in name order on a tie
	assert!(found[1].1.starts_with("`Failure.Second`"), "{found:?}");
	assert!(
		found[1]
			.1
			.contains("`other` in its payload is `Task<String>`"),
		"{found:?}"
	);
}

#[test]
fn the_message_names_the_written_payload_and_the_path_to_the_unique_value() {
	let source = "type Work = Task<Integer>\n\
		type Container = { inner: { job: Work } }\n\
		type Choice = Union { Working = Work, Plain = String }\n\
		type Failure = Errors {\n\
		\tThroughAlias = Work\n\
		\tThroughField = { holding: Work }\n\
		\tThroughNestedField = Container\n\
		\tThroughOtherMember = { choice: Choice.Working }\n\
		\tThroughItems = { works: Array<Work> }\n\
		}\n";
	let found: Vec<String> = payload_messages(source)
		.into_iter()
		.map(|(_, message)| message)
		.collect();
	let expected = [
		"its payload `Work` is `Task<Integer>`",
		"`holding` in its payload is `Task<Integer>`",
		"`inner.job` in its payload is `Task<Integer>`",
		"`choice` in its payload is `Task<Integer>`",
		"an item of `works` in its payload is `Task<Integer>`",
	];
	assert_eq!(found.len(), expected.len(), "{found:#?}");
	for (message, reason) in found.iter().zip(expected) {
		assert!(message.contains(reason), "{message}\n{reason}");
	}
}

#[test]
fn a_resource_payload_is_named_rather_than_one_of_its_fields() {
	for child in ["Task<Integer>?", "Integer"] {
		let source = format!(
			"type Handle = {{ value: Integer, child: {child}, function destroy = (self) => {{}} }}\n\
			type Failure = Errors {{ Bad = Handle, Inside = {{ handle: Handle }} }}\n"
		);
		let mut session = Session::new();
		let file = session.set_source("payload.foreign", Arc::from(source.as_str()));
		session.analyze_file(file);
		let found: Vec<_> = session
			.diagnostics(file)
			.iter()
			.filter(|diagnostic| diagnostic.code.id == "MEM005")
			.map(|diagnostic| diagnostic.message.clone())
			.collect();
		assert_eq!(found.len(), 2, "{source}: {found:#?}");
		assert!(
			found[0].contains("its payload `Handle` is unique, a resource (it declares `destroy`)"),
			"{}",
			found[0]
		);
		assert!(
			found[1].contains("`handle` in its payload is `Handle`, a resource"),
			"{}",
			found[1]
		);
	}
}

#[test]
fn error_payloads_allow_ordinary_data_collections_and_shared_handles() {
	let source = "use { Mutex, Channel, AtomicInteger, AtomicBoolean } = std.concurrency\n\
		type Failure = Errors {\n\
			Empty\n\
			Text = { message: String }\n\
			Items = { items: Array<Integer> }\n\
			Protected = { mutex: Mutex<Task<Integer>>, channel: Channel<Integer>, count: AtomicInteger, ready: AtomicBoolean }\n\
		}\n";
	analyzed(source);
}

#[test]
fn recursive_resources_are_rejected_after_their_targets_resolve() {
	let source = "type Held = { failure: Failure?, function destroy = (self) => {} }\n\
		type Failure = Errors { Bad = { owner: Held } }\n";
	let mut session = Session::new();
	let file = session.set_source("payload.foreign", Arc::from(source));
	session.analyze_file(file);
	let found: Vec<_> = session
		.diagnostics(file)
		.iter()
		.map(|d| d.code.id)
		.collect();
	assert_eq!(found, ["MEM005"]);
}

#[test]
fn known_unique_generic_payloads_are_rejected_and_dependent_ones_are_deferred() {
	assert_eq!(
		codes("type Failure<Item> = Errors { Bad = { task: Task<Item> } }\n"),
		["MEM005"]
	);
	assert!(codes("type Failure<Item> = Errors { Bad = { item: Item } }\n").is_empty());
}

/// Known limits, pinned so that closing them shows here (`design/todo.md`,
/// "MEM005 at instantiation"): a payload whose category depends on a type
/// parameter is not checked where the type is instantiated, and a payload
/// owning an instance of a generic union is `Unresolved` for the query.
#[test]
fn instantiated_and_unresolved_payloads_are_not_refused_yet() {
	analyzed(
		"type Failure<Item> = Errors { Bad = { item: Item } }\n\
		let failures: Array<Failure<Task<Integer>>> = []\n\
		console.log(failures.length)\n",
	);
	analyzed(
		"type Maybe<Item> = Union { Some = Item, Nothing }\n\
		type Failure = Errors { Bad = { held: Maybe<Task<Integer>> } }\n",
	);
}

#[test]
fn every_standard_library_error_payload_is_data() {
	let mut types = crate::types::TypeStore::new();
	for error in crate::builtins::errors::ERRORS {
		let ty = crate::builtins::errors::error_type(&mut types, error.name).unwrap();
		assert!(!types.is_unique(ty), "{}", error.name);
		assert_ne!(types.ownership(ty), Ownership::Dependent, "{}", error.name);
	}
}

/// An error type built from a schema is not checked by `MEM005`: a schema
/// describes data only, so the schema of a resource rebuilds its data fields,
/// without its destructor. If it ever kept the destructor, this test fails and
/// the schema path must be checked too.
#[test]
fn an_error_rebuilt_from_the_schema_of_a_resource_holds_its_data_only() {
	let source = "type Handle = { value: Integer, function destroy = (self) => {} }\n\
		static resourceSchema = @typeToSchema(Handle)\n\
		static errorSchema = Schema.Named {\n\
		\tname = \"Rebuilt\"\n\
		\tdefinition = Schema.NamedUnion {\n\
		\t\terrors = true\n\
		\t\tmembers = [{ name = \"Bad\", definition = resourceSchema }]\n\
		\t}\n\
		}\n\
		type Rebuilt = TypeFromSchema<errorSchema>\n\
		function fail = (): Integer throws Rebuilt.Bad => {\n\
		\tthrow Rebuilt.Bad { value = 7 }\n\
		}\n\
		console.log(fail() catch error => error.value + 1)\n";
	let mut session = Session::new();
	let file = session.set_source("schema.foreign", Arc::from(source));
	session.analyze_file(file);
	let found: Vec<_> = session
		.diagnostics(file)
		.iter()
		.map(|diagnostic| format!("{} {}", diagnostic.code.id, diagnostic.message))
		.collect();
	assert!(found.is_empty(), "{found:#?}");
	let types = session.types();
	let declared = |name: &str| {
		session
			.analysis(file)
			.symbols
			.symbols()
			.iter()
			.find(|symbol| types.syms.resolve(symbol.name) == name)
			.unwrap_or_else(|| panic!("the type `{name}`"))
			.ty
	};
	let (handle, rebuilt) = (declared("Handle"), declared("Rebuilt"));
	assert!(types.is_resource(handle));
	let crate::types::TypeKind::NamedUnion(nominal, _) = types.kind(rebuilt) else {
		panic!("`Rebuilt` is {}", session.display_type(rebuilt));
	};
	let payload = types.payload(nominal, 0);
	// a data type of the same name and fields, not the resource
	assert_ne!(payload, handle);
	assert!(!types.is_resource(payload));
	assert_eq!(types.ownership(payload), Ownership::Ordinary);
}
