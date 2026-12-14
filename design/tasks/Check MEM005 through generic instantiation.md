---
status: backlog
priority: Non classée
milestone: alpha
area: Generics
tags:
  - checks
  - unions
  - concurrency
  - generics
depends-on:
  - "[[Decide copy enforcement for generic copy conditions]]"
  - "[[Refresh generic union payloads after declaration changes]]"
---

# Check MEM005 through generic instantiation

**`MEM005` at instantiation, and through generic union instances.**
An error payload whose category depends on a type parameter (`type Failure<Item> = Errors { Bad = { item: Item } }`) is not checked where the type is instantiated: `Array<Failure<Task<Integer>>>` is accepted. The page asks for the check at each concrete instantiation, like the copy conditions of generics: do it with the generic conditions slice (after M12). A payload owning an instance of a generic union (`Bad = { held: Maybe<Task<Integer>> }`) is accepted too, since the query answers `Unresolved` for it until [generic union payloads](Refresh%20generic%20union%20payloads%20after%20declaration%20changes.md) are refreshed. Both are pinned by `instantiated_and_unresolved_payloads_are_not_refused_yet` (`check/error_payload_tests.rs`): turn it into a refusal test then. Error types built by `Schema.toType` (`check/schemas.rs`) are not checked either; a schema can't describe a unique value today.
