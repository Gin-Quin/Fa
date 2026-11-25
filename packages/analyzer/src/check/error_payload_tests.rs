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
		("Task<Integer>", "its payload is `Task<Integer>`"),
		("{ task: Task<Integer> }", "its field `task` is `Task<Integer>`"),
		("Array<Task<Integer>>", "its payload is `Array<Task<Integer>>`"),
		(
			"(String, Task<Integer>?)",
			"its payload is `Tuple<String, Task<Integer>?>`",
		),
	] {
		let source = format!("type Failure = Errors {{ Bad = {payload} }}\n");
		let found = payload_messages(&source);
		assert_eq!(found.len(), 1, "{source}: {found:?}");
		let (text, message) = &found[0];
		assert_eq!(text, payload);
		assert!(message.starts_with("`Failure.Bad` owns a unique value"), "{message}");
		assert!(message.contains(owner), "{message}");
		assert!(message.contains("an identifier, a path or a message"), "{message}");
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
	// one unique field is named, the first in name order
	assert!(found[1].1.starts_with("`Failure.Second`"), "{found:?}");
	assert!(found[1].1.contains("field `other` is `Task<String>`"), "{found:?}");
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
	assert!(
		codes(
			"type Failure<Item> = Errors { Bad = { item: Item } }\n\
			function fail = (task: Task<Integer>): Void throws Failure<Task<Integer>> => throw Failure<Task<Integer>>.Bad { item = task }\n"
		)
		.iter()
		.all(|code| *code != "MEM005")
	);
	assert!(
		codes(
			"type Maybe<Item> = Union { Some = Item, Nothing }\n\
			type Failure = Errors { Bad = { held: Maybe<Task<Integer>> } }\n"
		)
		.iter()
		.all(|code| *code != "MEM005")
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
