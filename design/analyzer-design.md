# Semantic analysis

The analyzer turns a parsed file into facts and diagnostics for the editor, compile-time evaluator and code generators. See the [pipeline](parallel-pipeline.md) for multi-file scheduling, the [data model](analyzer-data-model.md) for storage changes and the [original design](archive/2026-12-13/analyzer-design.md) for the numbered decisions and milestones.

## 1. Entry points

| Concern | Start here |
| --- | --- |
| Source, parse diagnostics and per-file analysis | [Session](../packages/analyzer/src/session.rs) |
| Module lookup, exports and interface contracts | [Modules](../packages/analyzer/src/modules.rs) |
| Parser nodes exposed to checking | [Syntax views](../packages/analyzer/src/syntax.rs) |
| Expected types, dispatch and flow transfer | [Walker](../packages/analyzer/src/check/mod.rs) |
| Information published to consumers | [Analysis](../packages/analyzer/src/analysis.rs) |
| Shared decisions used during generation | [Resolved forms](resolved-forms.md) |

A7 of the original design covered a single session. Package analysis now uses independent worker sessions and publishes results through a shared store.

## 2. Data structures

### 2.1 Identity

Use node indices within a file and declaration keys across files. Keep the written owner of a type when resolving methods, defaults and finalizers. A shared structural shape cannot identify which declaration supplied a method.

### 2.2 Types

The [type store](../packages/analyzer/src/types/store.rs) interns types and their lists. Keep assignability, substitution and ownership as separate queries. Equal layout alone cannot authorize a write or an ownership transfer. For example, a wider record may be readable through a smaller shape even though a field replacement would be invalid.

When following a parameter constraint, prove the directed comparison or literal conversion within the current unfolding of recursive types. Repeating the same obligation along that branch supplies no evidence. Keep results that depend on an unfinished comparison out of the cache.

### 2.3 Symbols and scopes

Resolve a name in its lexical scope. Preserve the declaration identity when exporting a name or importing it through a proxy. A node index from another file cannot be used to index the caller's tree.

### 2.4 Flow state

The [flow layer](../packages/analyzer/src/flow/) represents places and facts about them. A path can include fields, items and narrowed payloads. Track the places a reference could designate at a program point separately from the type of the referenced value.

### 2.5 Effects and summaries

A function's public effects describe paths relative to its parameters and any external state it uses. Publish facts needed by callers in the interface and include them in its hash. Handle recursive groups before treating a missing effect as proof of purity.

### 2.6 Analysis tables

Keep types, symbol resolutions, checked operations and control-flow results alongside the original syntax. Store a fact once at its natural owner. In particular, argument ownership belongs to the bound call position, since one argument can be synthesized and have no source node.

### 2.7 Diagnostics

Use the [diagnostic registry](../packages/analyzer/src/diagnostics/codes/) and attach related spans to the primary error. Buffer diagnostics dependent on flow until the stable round. A type error already diagnosed at a store should not produce a cascade of ownership errors.

## 3. The walk

### 3.1 Checking a node

A1–A3. Pass expected types down to children, infer results on the way back and memoize the type work. Children must still participate in every flow visit. A loop can invalidate a narrowing after the first visit even when the expression type has already been computed.

### 3.2 Blocks and declarations

Scan block declarations without traversing their bodies. Resolve pending declarations on demand. Detect re-entry when a declaration depends on itself, distinguishing valid function recursion from an initialization cycle. Names in a top-level block have the lifetime of that block.

### 3.3 Branches and loops

Fork facts for each branch and join reachable exits. Keep exits through `break`, `continue`, return and errors distinct. Iterate loop transfers until stable. Definite facts require agreement, while a possible invalidation along one reachable path suffices to reject an unsafe access.

### 3.4 Recursion

Recursive calls can depend on effects being inferred in the same group. Defer checks needing the complete set of external reads until the summaries are final. A cycle of declarations inside one file and a cycle of modules are handled at different levels.

### 3.5 Effects

Map each callee path back to the caller's place, including the receiver, variadic items and callbacks the call can run. Check access to held references before allowing a change. Apply the [declared effect rules](decisions.md#exact-declared-effects) to what can escape the body.

### 3.6 Integer ranges and overflow elision

Use [integer intervals](../packages/analyzer/src/types/int.rs) to distinguish a definite failure, a proven safe operation and a runtime check. A loop bound can prove an access only while mutations preserve its premises. Reuse shared [proofs](../packages/analyzer/src/proofs.rs) across engines. A proof derived under checked arithmetic must stay valid if the selected build wraps.

### 3.7 Narrowing

A change to the payload alone can preserve a known tag. Replacing the enclosing value can change that tag. Follow aliases and calls when applying this distinction. Preserve the layout of the stored value when passing a narrowed reference.

### 3.8 Generics and deferred code

Apply substitutions to the complete callable contract, including owner paths, effects and type-dependent copy requirements. A closure, observer or task may read a place after the expression that created it. The [move analysis](../packages/analyzer/src/check/moves/) accounts for later reads before engines transfer ownership.

## 4. Adding a handler

1. Expose a typed syntax view and dispatch it from the walk. Supply child expectations and visit each evaluated child in order.
2. Memoize type computation and its diagnostics. Keep flow transfer, checks and flow diagnostics outside that memo.
3. Publish any new fact needed by other files. Update substitution, interface hashing and merging together. Use a shared lowering routine for a choice common to all engines.
4. Test the positive case and the refusal. Include loop re-entry, a second module or a generic instance when those change the answer. Follow the [component checks](compiler-architecture.md#tests-by-component).

The original §8 has a [worked handler sketch](archive/2026-12-13/analyzer-design.md#8-how-to-add-a-handler).
