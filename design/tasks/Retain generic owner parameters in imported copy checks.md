---
status: blocked
priority: P1
milestone: alpha
area: Ownership
depends-on: ["[[Retain the declaration that supplies nested type names]]"]
tags: [ownership, generics, modules, checks]
---

# Retain generic owner parameters in imported copy checks

In [this import](../reviews/repros/alpha-callable/ty/main.fa), the [method](../reviews/repros/alpha-callable/ty/Dummy.fa) copies an array of the owner's parameter type. The type does not occur in the record's fields. On `1a904fba1` the program passes. Defining the same type locally gives the required `MEM003` when constructing `Dummy<Task<Integer>>`, even if the method is never called.

Publish every reachable generic binder and its copy requirements, including those of nested and namespace owners. An unused parameter alone confers no ownership. Moving the array at its last use must pass. Check both versions after edits and undo, with an independent importer left reusable.

Check the retained interface after removing the source tree. Give a private type and an exported type nested declarations with identical names and layouts, each copying its own parameter. Keep only the reachable parameter. At `2a9245a89` neither requirement survives. Enumerating all nested types in the trial publishes both. Check private namespaces, unrelated edits and declaration order in both package paths.

Add the binders that can be applied through a public declaration path, including the children exposed by an exported alias of a private record. Keep existing signature requirements. A public function can return a private type whose methods callers use. A hidden sibling with the same spelling must not supply a requirement for the public owner. Check the exact binder after discarding the source tree, including a reused report and an edit to the private sibling.

Check two exports separately. In a private record `Hidden`, declare `Shelf` with its nested type `Bucket<T>`. Export `Hidden.Shelf`. At `ed4fae1fc` callers can name the child, but the retained interface loses its copy witness. In a second file put `Shelf` at file scope and export `Shelf?`. The optional does not expose `Bucket`. At the same revision, changing the private method from a copy to a move changes the interface hash and rechecks the importer unnecessarily. Verify each public path against member lookup and check reuse with both incremental entry points.

Publish explicitly declared owners and their direct public children first. Preserve existing signature roots and the declaration's own ordered parameters. Direct exports, namespace declarations and accessible nested declarations must work without traversing inferred layout or value origins. A private edit under a container alias must preserve a valid reader's interface and avoid another check.

To finish this action, follow [the declaration that supplies nested names](Retain%20the%20declaration%20that%20supplies%20nested%20type%20names.md) for all alias paths. Check the original simple and chained aliases as well as qualified names, `use`, identity aliases and a public alias of a private record. Preserve the selected child and its evidence through edits, global merge and source tree disposal. Require the exact reachable set even when a single child is reached more than once.
