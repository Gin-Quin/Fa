# Resolved forms: what the three engines read, and the ratchet that makes them mandatory

Design note for option C of `reports/audit-engines-contract.md` ([analyzer replacement](../../decisions.md#replace-the-analyzer-one-responsibility-at-a-time)). No code. First version written on 2026-11-25 from 07:09; **revised from 07:40 after the review `reports/review-design-resolved-forms.md`** (verdict: rework, keep option C). **A last pass followed the second review** ("Review of the revision" in the same file) and the lead's instruction to close the note as a working design: the end of a lifetime moved to §11, the check policy and the ratchet corrected, §7 cut down to tasks verifiable alone, §12 added. §10 answers the review finding by finding. Every `file:line` is of `26321ca4` (the review found no compiler change between it and `main` `20a814f9`). Nothing was built or run except `grep`, `wc` and the count scripts of the audit and of the review (`repros/design-resolved-forms/counts.py`).

How each statement is known: **measured** (a `grep` of this session or the review's script), **read** (the code or a page was read), **decided** (a choice of this note, with its reason), **to measure** or **to confirm** (something this note needs and does not have).

Paths: `comptime/lower.rs` is `packages/analyzer/src/comptime/lower.rs`; `generate/…` is `packages/codegen-js/src/generate/…`; in a column headed LLVM, `x.rs` is `packages/codegen-llvm/src/lower/x.rs`; `lower/…` without a column is `packages/analyzer/src/lower/…`.

## 0. The contract in one page

1. **A form is a resolved view of one node of the existing tree.** `Body::form(node)` returns a value of the enum `Form`; its children are node identifiers of the same tree, wrapped in **operands**. No second tree, no new identity.
2. **50 forms in a body, no declaration form.** Each of the 86 `View` variants has a named handling path: a form, a part of a form, a declaration read as today through `Analysis::functions` and `type_decls`, or "analyzer only" (§1.9).
3. **An operand states how it is consumed**: as a value with a transfer (`Fresh`, `Move`, `Copy`, `Share`), or as a reference with its contract (read only or written, its owner, whether it may designate nothing). A form states **what is evaluated, once, in which order**, and separately what each evaluated value is used for. An engine no longer keeps a list of sinks, a list of once-only operands or an argument order of its own.
4. **A built-in is a variant of a Rust enum generated from the registry** and checked in: identity only. Its facts stay in the one registry and reach the engines through the forms. Each engine routes built-ins through matches without a wildcard, at the owner level and at the member level.
5. **The ratchet is enforced by the compiler and recorded in a text file.** Every raw reading interface (`syntax::view`, the variants of `View`, the per-node tables and flags) is marked; an engine function that still uses one carries a mark naming the slice that will retire it; an unmarked use does not compile, whatever name it hides behind. The file lists the marked functions; names only leave.
6. **The rule** (the lead's): a decision about the program that all engines must take alike is fixed in `lower/` and adopted by the three engines in the same batch, or it is not accepted. A slice of forms is present in the three engines or in none, except the named transitions of E2 to E5.

What a form never holds: a representation, a layout, a destination, an inlining or storage hint, anything only one engine reads. Those stay where they are (the proofs' tables, `reference_layouts`, the flags `STRING_CODE_UNIT` and `CODE_POINT_COUNT`, the facts of `codegen-llvm/src/facts.rs`), and an engine may ignore every hint without changing what a program prints.

## 1. The forms, exact

### 1.1 The handle, the operand, the side enumerations

```rust
/// One function body (or the top level of a file). `Walking`: built while the analysis walk
/// runs (compile-time evaluation); `Published`: built from a finished analysis (the generators,
/// and compile-time evaluation of a body of another, finished file).
pub struct Body<'a, State> { tree: &'a TypedSyntaxTree, analysis: &'a Analysis, types: &'a TypeStore, root: NodeId, .. }

impl<'a, State> Body<'a, State> {
    pub fn form(&self, node: NodeId) -> Form<'a>;                 // looks through `Group`
    pub fn place(&self, node: NodeId) -> Option<PlaceRecipe<'a>>; // §2.3
}
impl<'a> Body<'a, Published> {
    pub fn operand(&self, node: NodeId, destination: Destination) -> Operand;   // with its transfer
    pub fn owed(&self, at: NodeId, edge: Edge) -> Owed<'a>;                     // a name only: open, §11.1
}
impl<'a> Body<'a, Walking> {
    pub fn operand(&self, node: NodeId, destination: Destination) -> Operand;   // transfer is never `Move`, §2.6
}

pub struct Operand {
    pub node: NodeId,
    pub consumption: Consumption,
    pub conversion: Option<Conversion>,  // None: the value already has the type its consumer expects
}

pub enum Consumption {
    /// The consumer gets a value.
    Value(Transfer),
    /// The consumer gets the place itself: the operand is evaluated to a designation, never to a copy.
    Reference(ReferenceContract),
}
pub enum Transfer { Fresh, Move, Copy, Share }
pub struct ReferenceContract {
    pub written: bool,                 // the consumer changes or invalidates what it designates
    pub owner: Option<PathId>,         // the collection it depends on, when the signature names one
    pub may_be_absent: bool,           // it may designate nothing
}
pub struct Conversion { pub target: TypeId, pub checked: bool }
pub enum Destination { Read, Immutable, Mutable }
```

**No rank in the operand.** The first version put a `rank` on each operand; the review showed that a rank orders inputs and cannot say that a value is kept and used twice. Order is now a property of the form: each form that has operands gives them as an **evaluation list** (§2.4).

**`Consumption::Value` and its transfer** (decided; `Share` is settled by [move and sharing rules](../../decisions.md#only-the-analyzer-decides-a-move)).

| Transfer | The operand | What the consumer may do | JavaScript | Native |
| --- | --- | --- | --- | --- |
| `Fresh` | builds its value (a constructor, an operator, `copy value`, a call whose result is a value) | take it: nobody else holds it | use it | take the temporary |
| `Move` | reads a place that no later code reads (`NodeFlags::MOVE`), or takes a move-only value out of its place (`Analysis::moved_reads`). **The operand's node is the read itself, so the owner that is given up is named** | take it; that owner is not destroyed again | use it; mark a resource's owner as moved (`generate/resources.rs:412`) | take the slot, clear it or lower its flag (`ownership.rs:1629`, `:1844`) |
| `Copy` | reads a place that stays valid, and the source or the destination can change later | make an independent value, if values of this type own memory on this target | `copy_into` (`generate/objects.rs:1420`) | `emit_copy` (`ownership.rs:370`) |
| `Share` | reads a place that stays valid, and neither side can change while the consumer holds the value | look at the source's storage: no program can tell an alias from a copy | alias | borrow, or copy when the destination outlives the source |

`Destination::Read` (an operand of an operator, a condition) gives `Share` or `Fresh`. Which types own memory stays the engine's business (`lower/copies.rs:13`–15). The native engine still moves instead of copying when the value it holds is one of its own temporaries (`ownership.rs:1571` `fresh`).

**`copy value` is a form, not a transfer** (§1.5, `Copy`): the two generators copy the expression itself wherever it stands, including under a reader that stores nothing (`generate/expressions.rs:226`, `mod.rs:2984`). Its result is `Fresh` for whoever consumes it. "Store that must copy" (`Transfer::Copy`) and "the program asked for a copy" (`Form::Copy`) are two decisions and stay two.

**`Consumption::Reference`** is how an argument of a reference parameter, a receiver, the place of a `use` and the place of a write are consumed. Its three facts come from the signature, independently of each other:
- `written`: the signature's `mutates` or `invalidates` paths root at this parameter (`mod.rs:1576`–1588);
- `owner`: `ParamSig::reference` (`types/mod.rs:474`, "dependent collection owner"): a parameter of type `Item in owner` is a reference **even when the callee only reads it** (`mod.rs:1601`–1611; `comptime/lower.rs:2483`–2494 takes the same bit);
- `may_be_absent`: the checked fact that the reference may designate nothing (the flow's absence and narrowing, `check/references.rs:1985`). The optionality of its type is only the conservative answer for a signature's result: two references of one optional type differ (§11.3).
An engine passes a `Reference` operand as a designation in every case; whether a borrowed aggregate that is *not* a reference is also passed by pointer is its representation (`borrows_parameter`, `mod.rs:1603`).

**A conditional operand** (`if`, `when`, `catch`, `??`, a block, a loop with `break` values). Its result inputs are `lower::copies::result_inputs` (`lower/copies.rs:43`, completed by E2 with `loop_results`). The rule (decided, replacing the first version's "strongest transfer"):
- **the transfer is stated at each result input**: `Body::operand(input, destination)` for each of them. A `Move` is therefore always on the read that gives its owner up, on the path that is taken;
- the conditional node itself, asked as an operand, answers only **a storage requirement**: `Copy` if any input is `Copy`, else `Share` if any is `Share`, else `Fresh`. It is never `Move`. It is what `value_place_root` answers today by picking a representative root, a mutable one first (`lower/copies.rs:66`–87), and it is conservative: copying after the join also copies a branch that built a fresh value;
- an engine that emits one expression (a JavaScript conditional expression) may apply the requirement after the join; it still does, on each branch, what a `Move` input requires (give the owner up). An engine that sends the destination into the branches (`generate/statements.rs:98` `into`; the native `region`, `ownership.rs:2164`) applies each input's own transfer and nothing after the join. Never both.

**`Conversion`**: `target` is `Analysis::coercions[node]`; `checked` is `NodeFlags::SINK_CHECK`. How it is done from the pair of types stays in each engine (`generate/numbers.rs:848`–892; `values.rs:892`). The conversion of the *result* of a compound assignment is a field of `Update`, not of its right-hand operand (§1.8).

**Side enumerations** (decided; closed lists, matched without a wildcard).

| Enumeration | Values | Replaces |
| --- | --- | --- |
| `Transfer` (4) | `Fresh`, `Move`, `Copy`, `Share` | `MOVE`, `moved_reads`, `lower::copies::copies`, each engine's list of sinks |
| `RecipeStepKind` (4) | `Field`, `Index`, `Key`, `Payload` | the shape tests of `references.rs:485` `is_place`, `generate/references.rs:1221` `reference_parts`, `comptime/lower.rs:1695` `place`; `NARROWED` |
| `IndexAccess` (3, exists: `lower/index.rs:21`) | `Checked`, `FromEnd`, `Direct` | `INDEX_CHECK` and the interval test |
| `IterationSource` (9) | §1.7.1 | the `match` on the iterable's type in three engines |
| `Check` (8) | `Overflow`, `SafeIntegerOverflow`, `Divisor`, `MinimumDivision`, `Exponent`, `Shift`, `Range`, `Bounds` | the ten check flags |
| `Test` (3, exists as is: `lower/when.rs:50`) | `Equals(Literal)`, `InRange { start, end, inclusive }`, `IsType(TypeId)` | each engine's reading of a pattern |
| `CallResult` (3) | `Value`, `Reference { owner, may_be_absent }`, `ElementsOf(NodeId)` | `PLACE` on a call, `FnSig::reference`, `lower::copies::element_view` |
| `Edge` (3) | `Normal`, `Failure`, `Cancellation` | §2.5 |
| `Builtin` | one variant per registry entry, generated (§3) | the path literals |

`Check` has eight values where the audit budgeted six: `SafeIntegerOverflow` (`OVERFLOW_JS`: 2 qualified reads in `codegen-js`, none elsewhere) and `MinimumDivision` (`MIN_DIV_GUARD`: 2 in `codegen-llvm`, none elsewhere; the review's `counts.py`) are each read by one generator today, but they are run-time checks, not hints. They are values of a set (`Checks`, one byte). **The build option that turns overflow checks off is stated by one function of `lower/`, and it states exactly what the two generators do today; no behaviour changes with the forms.** Without overflow checks the native engine drops `OVERFLOW_NATIVE` and `SINK_CHECK` (`mod.rs:947`–955) and JavaScript drops `OVERFLOW_JS`, `OVERFLOW_NATIVE` and `SINK_CHECK` (`generate/mod.rs:915`–923; a sink then wraps instead of checking, `generate/numbers.rs:848`). So the option removes `Overflow`, `SafeIntegerOverflow` and the implicit range check at a sink (`Conversion::checked`), and nothing else: `Divisor`, `MinimumDivision` (`arith.rs:448`–471), `Exponent`, `Shift`, `Bounds` and the check of an explicit conversion (`Convert::checks`, from `CONVERSION_CHECK`) stay in every build. The revision said the sink check stayed; that was a change of behaviour and is withdrawn. The compile-time engine has no such option and reads no check flag (measured: the flags named in `comptime/` are `CODE_POINT_COUNT`, `GENERIC_APPLICATION`, `TYPE_EXPR`, `UTF8_ITERATION`): it evaluates as a checked build, as today. Reading the domain from the form changes the type it computes in (row 7 of the audit), which is a fix with its own case, not a change of check policy.

### 1.2 Values (6 forms)

Columns of every table below: the fields; the views, flags and tables the form replaces; the function that handles the construct today in each engine.

| Form | Fields | Replaces | Compile time (`comptime/lower.rs`) | JavaScript (`generate/`) | LLVM |
| --- | --- | --- | --- | --- | --- |
| `Constant` | `value: ConstantValue` = `Integer(I256)`, `Float(f64)`, `BigInteger(&str)`, `String(&str)`, `Boolean(bool)`, `None`, `Computed(&Value)` | views `Integer`, `Float`, `BigInt`, `String`, `Boolean`, `None`, `EmptyGroup`; a `Negate` or `Percentage` of a literal; every node of `constants`; names of `static_values`, `module_constants`, `comptime_locals`; flag `CONST_FOLDED` (`Test::Equals` keeps `lower::when::Literal`, a subset of these values) | `:751`–765, `number` `:438`, `big_int` `:1019`, constants `:738`–740, statics `:570` | `expressions.rs:55`–62, `numbers.rs:46`, `:86`, `:94`, `constants.rs` | `mod.rs:2737`–2758, `arith.rs:72`, `big_integers.rs:142`, `mod.rs:2529` `immutable_scalar`, `constants.rs:53`, `:89` |
| `Local` | `symbol: SymbolId` | view `Name` resolved to `Resolution::Local` of a binding, parameter, loop variable, catch or pattern binding; `SymbolKind::NameAlias` | `read_symbol` `:556` | `expressions.rs:293` `name` | `mod.rs:3034` `name` |
| `Global` | `declaration: DeclKey` | `Name` or `Access` resolved to a module-level value of this file or another (`Resolution::External`), a namespace member | `is_module_level` `:547`, `external` `:676` | `mod.rs:598`–667 `find_module_values`, `modules.rs:168` | `find_shared_locals`, `mod.rs:2489`–2503 |
| `FunctionValue` | `function: DeclKey`, `instance: Option<ListId>`, `methods: &[GenericMethod]` | `Name` or `Access` resolved to a function or `Resolution::Method`; flag `GENERIC_APPLICATION`; `instantiations`, `instantiated_methods`, `method_instantiations`, `function_owners` | `callee_function` `:2265`, `generic_value` `:2452` | `generics.rs:85`, `functions.rs:37` | `generic_values.rs`, `calls.rs:984`–1090 |
| `Closure` | `function: NodeId`, `captures: &[Capture]` with `Capture { symbol: SymbolId, by: Reference or Value(Transfer) }` | view `Lambda` as a value, a local `Function` that captures; `escapes`, `FnInfo::captures`, the three capture scans | `lambda` `:1482`, `default_captures` `:303` | `functions.rs:227` `lambda`, `references.rs:1884`–1946, `reactivity.rs:724` | `closures.rs:199` `lambda_value`, `:33` `find_captures`, `mod.rs:1548` |
| `Member` | `union: NominalId`, `member: u16` | view `ImplicitMember`; `Name` or `Access` resolved to `Resolution::Member` (a member without data) | `:775`, `member_kind` `:536` | `expressions.rs:87` | `mod.rs:2808` |

### 1.3 Constructors (5 forms)

A list field is **borrowed** when the list exists today in the tree or in the analysis (the cell names it), and **computed** otherwise (an iterator of the form; nothing is stored). The first version wrote `&[Operand]` for both; this is the normative reading.

| Form | Fields | Replaces | Compile time | JavaScript | LLVM |
| --- | --- | --- | --- | --- | --- |
| `Object` | `info: &ObjectInfo` as it is (`analysis.rs:1401`: `ty`, `decl`, `member`, `fields` in declaration order, each `Given(node)`, `Default(node)`, `Constant(index)`, `None`, `Spread(node)`); `evaluations` (computed): the written fields and the spreads in source order, each once. A spread is one evaluation, identified by its node; the fields that say `Spread(node)` project from that one value | views `Object`, `TypedObject`, `Spread` in an object, `Assignment` as a field; `objects`, `inline_field_orders`, `field_constants`, `json_defaults`. A member of a named union built with data is this form with `info.member` set (the first version's `Variant` is gone: one node, one form) | `object` `:1968`, spread `:1985` | `objects.rs:112`, fields `:170`, `:278` | `objects.rs:967`, order `:984`–991 |
| `Tuple` | `items` (computed operands, written order) | view `Tuple` | `:789` | `objects.rs:796` | `tuples.rs:68` |
| `Collection` | `built: TypeId` (the analyzed type of the literal: an `Array` view also builds `Bytes`, a set, a map and the other kinds, `comptime/lower.rs:1033`–1044), `items` (computed): `One(Operand)` or `Spread(Operand)`, written order | views `Array`, `Spread` in an array | `array` `:1031` | `collections.rs:49`, `objects.rs:805` | `arrays.rs:251` |
| `Template` | `parts` (computed): `Text(&str)` or `Value(Operand)`, written order | view `Template` | `:755` | `strings.rs:30` | `text.rs:1489` |
| `Range` | `start`, `end: Option<Operand>`, `inclusive: bool` | view `Range` | `:794` | `objects.rs:813` | `tuples.rs:524` |

The order of an object literal's defaults against its written fields is "the given values in the written order, then the defaults" natively (`objects.rs:984`–991) and was not read for JavaScript: it is one of the two points to settle by a probe before family 10 is cut (§8).

### 1.4 Places and reads (5 forms)

| Form | Fields | Replaces | Compile time | JavaScript | LLVM |
| --- | --- | --- | --- | --- | --- |
| `Field` | `target: Operand`, `member: u16` (the position in the `Access` node's member list: `View::Access` holds several, `syntax.rs:415`), `field: FieldReference` = `Declared(ShapeId, u16)`, `Position(u16)`, `Property(Builtin)`; `payload: Option<TypeId>` | view `Access`, `Index` with a static key (`key_reads`); `Resolution::Field`; flag `NARROWED` | `access` `:1843` | `objects.rs:350` | `objects.rs:1636`, `:1922` |
| `Index` | `target: Operand`, `index: Operand`, `kind: RecipeStepKind` (`Index` or `Key`), `access: IndexAccess`, `slice: bool` | view `Index`; `lower::index`; `INDEX_CHECK` | `:805`, `borrow_value` `:1293` | `objects.rs:1011`, `:832` | `tuples.rs:301`, `mod.rs:2798` |
| `Chain` | `receiver: Operand`, `steps` (computed, in application order), `result: TypeId` | view `OptionalAccess`, and every `Access`, `Index`, `Call`, `Await` or `Start` above an optional step; `optional_receivers`, `optional_results` | `:1751`, `:1781` | `optionals.rs:25`, `:62`, `:66`–108, guard `:248` | `objects.rs:1951`, `:2003`, `calls.rs:30`, `objects.rs:2079` |
| `Fallback` | `operands: NodeList` (borrowed): each is evaluated only if every one before it is absent, at most once | view `Fallback` | `:858` | `objects.rs:1054` | `patterns.rs:156` |
| `Dereference` | `reference: SymbolId`, `may_be_absent: bool` | `Name` resolved to a symbol of kind `Use`, `MutableUse` or a reference parameter; the native table `nullable_references` (`mod.rs:274`) | `read_symbol` `:556`, `:1214` | `references.rs:152`, `:226` | `mod.rs:3057`–3062, `references.rs:1110` |

```rust
pub struct ChainStep {
    pub node: NodeId, pub member: u16,     // a stable position: the node, and the member inside an `Access`
    pub action: ChainAction,
    pub optional: bool,                    // written `?.`: tested before the action
    pub present: TypeId,                   // the type of the value the action applies to, absence removed
}
pub enum ChainAction {
    Field(FieldReference),
    Index { index: Operand, access: IndexAccess },
    Call(NodeId),        // the `Call` form of that node, read with `Body::call`; its receiver is the bound value
    Await(NodeId),       // the awaited call, inside the same guard
    Start(NodeId),       // the started call, inside the same guard (`generate/optionals.rs:66`)
}
```

**What a chain evaluates, said once.** The receiver is evaluated once and bound. Each step applies its action once to the bound value of the step before it and binds its result. An optional step first tests the bound value: when it is absent the result of the whole chain is `none`, and no later step, argument, `await` or `start` is evaluated. A group ends a chain. `Body::form` answers `Chain` for the outermost node of a chain only; the engine reads the steps and never asks `Body::form` for a node inside them (`Body::call(node)` gives the arguments of a `Call` step, with its receiver marked as bound). That removes the recursion the review saw, and the private state the JavaScript generator keeps for it today (`chain_active`, `chain_values`, `generate/optionals.rs:36`–60).

`reference_layouts` is no longer a field of `Dereference` nor of `Borrow`: it has one reader (JavaScript, three reads; the native engine never reads it), so it stays that engine's table.

### 1.5 Operators (9 forms)

| Form | Fields | Replaces | Compile time | JavaScript | LLVM |
| --- | --- | --- | --- | --- | --- |
| `Arithmetic` | `operator` (the seven of `ArithOp`, `Negate`, `Percentage`), `operands` (computed, written order, each once), `domain: Domain`, `interval: Option<IntervalId>`, `checks: Checks`, `result: Option<Conversion>` | views `Arithmetic`, `Negate`, `Percentage`; `arith`, `intervals`; six check flags | `:1070`, `:425`, `:390`–423 | `numbers.rs:142`, `:634`, `:105`, `:250`–300 | `arith.rs:135`, `:620`, `:677`, `:94`–119 |
| `Compare` | `first: Operand`, `rest` (borrowed operators, computed operands): pairs `(CompareOp, Operand)` | view `Comparison` | `:1159` | `expressions.rs:461` | `arith.rs:1435` |
| `Equal` | `left`, `right: Operand`, `negated: bool`, `compared_as: TypeId` | view `Equality`; the `Equals` test of a pattern | `:837` | `expressions.rs:393` | `arith.rs:1326` |
| `Logic` | `operator: And or Or`, `operands: NodeList` (borrowed; short-circuit, each at most once) | view `Logic` | `:846` | `expressions.rs:362` | `arith.rs:1480` |
| `Not` | `operand: Operand` | view `Not` | `:857` | `expressions.rs:187` | `mod.rs:2775` |
| `Is` | `value: Operand`, `tests` (computed, the `Test` of `lower/when.rs:50` with its two bound nodes and `inclusive`), `negated: bool` | view `Is`; `TYPE_EXPR`; `fields_patterns` | `:866`, `:465`, `:484` | `when.rs:335`, `:372`–446 | `mod.rs:2996` |
| `IsIn` | `value`, `container: Operand`, `containment`: `Range`, `Items`, `Keys`, `Text`; `negated: bool` | view `IsIn` | `:871`–898 | `expressions.rs:145`–186 | `tuples.rs:856` |
| `Convert` | `value: Operand`, `target: TypeId`, `checks: Checks` | `Call` with `Callee::Conversion`; `forwards`; `CONVERSION_CHECK` | `:824` | `numbers.rs:848`–892 | `calls.rs:1938` |
| `Copy` | `value: Operand` (consumed as `Value(Share)`); the result is a new, independent value of the operand's type | view `Copy` | erased `:786` (values are shared and copied on write) | `expressions.rs:226` | `mod.rs:2984` |

`Domain` = `Integer(ComputeType)`, `Float`, `BigInteger`, `Text`, `Fields` (the union and difference of field sets, which the native engine and the compile-time lowering both special-case: `arith.rs:141`, `comptime/lower.rs:1071`), `OfParameter(ParamId)` (§2.2).

**`Compare`, said once**: `first` is evaluated; then, for each pair in order, its operand is evaluated **exactly once**, compared with the value before it, and the chain stops at the first comparison that is false. A middle operand is one evaluation with two uses: `lower/compare.rs`, read by the three engines (tasks 7 to 9; the compile-time lowering evaluated it twice before them).

### 1.6 Calls (2 forms)

```rust
pub struct Call<'a> {
    pub callee: Callee,
    /// What is evaluated, in this order, each exactly once: the callee when it is a value; the
    /// receiver; the written arguments in source order, named ones included; the items of a
    /// variadic argument in order. Computed from `CallInfo::arguments` and
    /// `lower::calls::written_positions`, the one source of both lists.
    pub evaluations: Evaluations<'a>,          // items: (Operand, parameter index)
    /// Per parameter, in parameter order: `CallInfo::arguments` as it is
    /// (`Given`, `Default`, `Variadic`, `Missing`, `Receiver`).
    pub parameters: &'a [Argument],
    pub defaults: DeclKey,                     // the declaration that owns the omitted parameters' defaults
    pub requirements: &'a [RequirementArg],
    pub result: CallResult,                    // what the call gives back
    pub fails: Option<TypeId>,                 // what it can throw: independent of `result`
    pub callback_errors: Option<TypeId>,
    pub callback_visit: Option<CallbackVisit>, // a built-in that takes a callback: `Once`, `EachItem`, `UntilDecided`
    pub checks: Checks,
}
pub enum Callee { Function { declaration: DeclKey, instance: Option<ListId> }, Value(Operand),
                  Builtin(Builtin), Member(TypeId), Foreign { declaration: DeclKey, symbol: &'a str } }
pub enum CallResult { Value, Reference { owner: Option<PathId>, may_be_absent: bool }, ElementsOf(NodeId) }
```

| Form | Replaces | Compile time | JavaScript | LLVM |
| --- | --- | --- | --- | --- |
| `Call` | views `Call`, `PartialApplication`, `Spread` in arguments, `Assignment` as a named argument; `calls`, `lower::calls`, `requirement_args`, `instantiations`, `instantiated_methods`, `foreign_args`, `extern_calls`, `callback_types`, `parallel_operations`; flags `PLACE` on a call, `CAN_FAIL`, `PASSES_ERRORS`, `CALLBACK_CALL`, `GENERIC_APPLICATION`, `CAPACITY_CHECK`, `SHIFT_CHECK`; `FnSig::reference`, `FnSig::fresh`; `lower::copies::element_view`; the path strings | `call` `:2022`, `arguments` `:2482`–2525, `bind_generics` `:2223`, `call_receiver` `:1820` | `functions.rs:588`, `:943`, `:980`–1061, `:1163`, defaults `:411`–460 | `calls.rs:18`, `:40`, `:241`, `:276`–303, `:726`, `:1594`, `arrays.rs:1032`, `tables.rs:2137`; `mod.rs:1571`–1611 |
| `Compose` (`steps: NodeList`, borrowed from `compositions`) | view `Compose`; `compositions` | refused `:951` | `functions.rs` | `compose.rs` |

**Evaluation and binding are two lists from one source.** `evaluations` is the order in which things run; `parameters` is where each value goes. An engine evaluates the first list, binds each value, then passes the second. Named arguments are evaluated in written order (`generate/functions.rs:980`–1061 does; `comptime/lower.rs:2482`–2525 walks the parameter slots, and the review's `named-argument-order.test.fa` fails: 12 for 21).

**Each operand's consumption** (§1.1) comes from the parameter it binds: `Reference` when the parameter is a reference or is written by the callee; `Value(Move)` when the parameter keeps its argument (the kept bit is the declaration's: [argument ownership](../../decisions.md#who-owns-an-argument); a built-in's is in the registry) and the read is the last one; `Value(Copy)` when it keeps it and the source lives on; `Value(Share)` otherwise.

**`result` is independent of `fails`.** `Reference`: the callee's signature borrows its result from a collection (`FnSig::reference`, `types/mod.rs:494`; for a built-in, one element: `get`, `find`); the consumer reads a place, and its transfer is `Copy` or `Share`, never `Fresh`. `ElementsOf(receiver)`: a new collection that holds elements of its receiver as they are stored (`filter`, `values`, `keys`, the non-in-place `sort` and `reverse`, the set operations: `lower/copies.rs:97`–137 `element_view`, which already separates the two cases): the container is fresh, its elements are not. `Value`: everything else.

**Defaults** (read: `documentation/functions/defining-functions.md:114`, `:731`–734; `documentation/advanced/concurrency.md:135`): an omitted parameter's default runs during call binding, after the written arguments, before the body; its errors are errors of the call. For `start`, binding happens when the task is created, in the starting code. A default that fails releases the owned arguments already evaluated: that is the `Failure` edge of §2.5 at the call node, with nothing special to say. `Call::defaults` names the owner whose "synchronous default entry" the engine calls; where that entry's code is emitted is the engine's.

`Argument::Missing` is a required argument that was not given, an error the analysis already reported (`analysis.rs:1646`): it never reaches an engine. A parameter left open by `with` needs a case of its own when `with` is accepted; the checker refuses it today (`check/functions.rs:1645`).

### 1.7 Control (15 forms)

| Form | Fields | Replaces | Compile time | JavaScript | LLVM |
| --- | --- | --- | --- | --- | --- |
| `Block` | `statements: &[NodeId]`, `result: Option<NodeId>` | views `Module`, `Block`, `Do` | `:742`, `:987` | `statements.rs:115`, `:148` | `mod.rs:2628` `block`, `:2948` |
| `If` | `condition: Operand`, `then: NodeId`, `otherwise: Option<NodeId>`, `kept: Option<bool>` (an `@if`: the branch that exists) | view `If`; `comptime_branches` | `if_expr` `:1511` | `statements.rs:120`–135, `expressions.rs:191` | `mod.rs:3302` |
| `When` | `decisions: DecisionList` as it is (a `Vec` built on request, `lower/when.rs:87`: the subject, its type, and per arm its tests, binding and value); the names an arm binds are `arm_bindings` (`:211`) | view `When`; `lower::when::DecisionList`, `arm_bindings` | `when` `:2529`, `bind_as` `:2630` | `when.rs:24`, `:130`, `:301` | `patterns.rs:328`, `:443`, `:518` |
| `Loop` | `body: NodeId`, `results: &[NodeId]` | view `Loop`; `loop_results` | `:986`, `:1240` | `statements.rs:373` | `mod.rs:3608` |
| `While` | `condition: Test(Operand) or Binding(NodeId)` (the node of a `Destructure`), `body: NodeId` | views `While`, `WhileLet` | `:962`, `while_let` `:1533` | `statements.rs:385`, `:407` | `mod.rs:3357`, `:3389`–3426 |
| `For` | `iteration: Iteration`, `body: NodeId` (§1.7.1) | view `For`; `UTF8_ITERATION`; `SymbolKind::LoopVariable`; `unrolled`, `unrolled_items`, `key_loops`, `key_loop_bodies` | `for_loop` `:1562`–1646 | `statements.rs:433`–830 | `mod.rs:3429`–3505, `arrays.rs:2568`, `tables.rs:1884`, `pools.rs:766`, `iterators.rs:524`, `patterns.rs:789`, `:1000`, `tuples.rs:756`, `constants.rs:494` |
| `Break` | `target: NodeId`, `value: Option<Operand>` | view `Break` | `:988` | `statements.rs:868` | `mod.rs:3646` |
| `Continue` | `target: NodeId` | view `Continue` | `:989` | `statements.rs:169` | `mod.rs:2957` |
| `Return` | `value: Option<Operand>` | view `Return` | `:990` | `statements.rs:170`, `objects.rs:1554` | `mod.rs:2971`, `:2257` |
| `Throw` | `error: Operand` | view `Throw` | `:992` | `errors.rs:29` | `mod.rs:2832`, `objects.rs:748` |
| `Catch` | `value: NodeId`, `binding: SymbolId`, `handler: NodeId` | view `Catch` | `catch` `:1649` | `errors.rs:35` | `objects.rs:824` |
| `Try` | `value: NodeId`, `errors: TypeId` | view `Try` | `:991` | `expressions.rs:53` | `mod.rs:2806` |
| `Await` | `value: Operand`, `info: &AwaitInfo` as it is (`kind`, `suspends`, `cancelled`, `immediate_task`) | view `Await`; `awaits` | refused `:750` | `tasks.rs:822` | `tasks.rs:1746` |
| `Start` | `work: Call(NodeId) or Block(NodeId)`, `info: &StartInfo` as it is (`detached`, `block`, `captures`, `copies`) | view `Start`; `starts` | refused `:750` | `tasks.rs:1060` | `tasks.rs:1905`, scan `:1962` |
| `Assert` | `condition: Operand` | view `Assert` | `:999` | `statements.rs:1069` | `mod.rs:3672` |

#### 1.7.1 The iteration

```rust
pub struct Iteration<'a> {
    pub source: IterationSource,
    pub iterable: Operand,                 // what is evaluated, once, before the first round
    pub bindings: Bindings<'a>,            // computed: one per name the loop binds
    pub expansion: Expansion<'a>,          // `Runtime`, `Unrolled(&[Value])`, `PerKey` (a key loop: one body per key, §2.2)
    pub parallel: Option<NodeList<'a>>,
    pub fused: Option<NodeId>,             // a cheaper source that gives the same items (see below)
}
pub struct IterationBinding {
    pub symbol: SymbolId,
    pub role: BindingRole,  // `Item`, `Key`, `Value` or `Position`
    pub designates: bool,   // the name is the element inside the collection: a write through it changes the collection
}
```

| Source | The iterable is | Binds |
| --- | --- | --- |
| `Range` | a range value | each integer |
| `Items` | `Array`, `InlineArray`, `GrowingArray`, `OrderedColumnar`, a tuple, a C array, a `Bytes` value | each item; a position |
| `SetItems` | `Set`, `GrowingSet` | each item, in insertion order (an item of a set is never written through) |
| `MapEntries` | `Map`, `GrowingMap` | each key and value, in insertion order |
| `Slots` | `Pool`, `GrowingPool`, `Columnar`, `GrowingColumnar` | each live slot |
| `Links` | `RelationPool(index)`: the links of a relation | each linked element |
| `Characters` | a `String` | each character |
| `Produced` | an iterator chain | each produced value |
| `Fields` | a key set (a key loop) | each key; §2.2 |

Corrections to the first version (the review's finding 8, checked): there are **thirteen** `CollKind` values, `RelationPool(u16)` included (`types/mod.rs:223`–239); sets and maps are two sources because they bind different things; a `Bytes` value is `Items` (the native engine lowers it through `for_items`, `mod.rs:3472`–3474).

**Designation is per binding, and it is semantic.** The value of a map entry designates the entry when the body writes through it (JavaScript rewrites the name into `map.get(key)`, `generate/statements.rs:554`–585); the item of an array or a slot designates the element (`SymbolKind::LoopVariable { copy: false }`); a key, a position, a set item, a character and a produced value never do. `for item in items.values()` designates the items of `items` (`generate/statements.rs:539`–541): the source is then `Items` over the receiver, stated by the form, not found again by each engine. The compile-time lowering borrows the iterable only for a `TypeKind::Collection` that is not a map (`comptime/lower.rs:1588`–1601), which is board task 23 for `Bytes`.

**Fusion is a hint with a proof, apart from the source.** `text.toUtf8()` used only as an iterable (`UTF8_ITERATION`, read by JavaScript and compile time and recognized by the native engine by itself) and a direct `codePoints()` call have the source `Items` over the array the call would build. `fused` names the receiver whose bytes or code points give the same items without building it: an engine may use it or evaluate the iterable as written. It is the one place where a hint sits beside a form, because the engine must know *which node* it replaces; ignoring it changes no output.

**Expansion.** `Unrolled` (an `@for` whose items are known: `unrolled`, `unrolled_items`) and `PerKey` (`key_loops`, `key_loop_bodies`) say that the body exists once per item or per key; `Runtime` is a loop.

### 1.8 Statements (8 forms)

| Form | Fields | Replaces | Compile time | JavaScript | LLVM |
| --- | --- | --- | --- | --- | --- |
| `Let` | `symbol: SymbolId`, `kind: BindingKind`, `value: Option<Operand>` | views `Declaration` (`let`, `mutable`, `static`), `ExportValue` | `:899` | `statements.rs:883` | `mod.rs:3095` |
| `Borrow` | `symbol: SymbolId`, `kind`: `Use`, `MutableUse`, `Reuse` or `Provide(TypeId)`; `place: Operand` (consumed as `Reference`) | views `Use`, `Reuse`, `Provide`; `reference_sensitive` | `:1183`, `:915`, `:1293` | `references.rs:936`, `:1140`, `:1793` | `references.rs:727`, `:856`, `:935` |
| `Destructure` | `value: Operand`, `pattern: &PatternInfo` as it is (`ty`, `elements`, `rest: Option<(SymbolId, TypeId)>`), `transfers` (computed, one per bound name) | views `Destructuring`, `ObjectPattern`, `ArrayPattern`, `TuplePattern`, `DestructuredParameter`; `patterns` | `:2661`, `:2630` | `patterns.rs:226`, `:47`, `:111` | `tuples.rs:889`, `:918` |
| `Assign` | `place: Operand` (`Reference`, written), `value: Operand` | view `Assignment` as a statement | `:1439` | `statements.rs:957` | `mod.rs:3177`, `:3186` |
| `Update` | `place: Operand` (`Reference`, written), `operator`, `value: Operand`, `domain: Domain`, `checks: Checks`, `result: Option<Conversion>` | view `CompoundAssignment`; `arith`; the coercion on the node itself (`arith.rs:837`, `generate/numbers.rs:804`) | `:1114`–1158 | `numbers.rs:725` | `arith.rs:808` |
| `UpdateFields` | `place: Operand` (`Reference`, written), `fields` (computed): `(Sym, Operand)` in written order | view `UpdateFields` | `:1454` | `objects.rs:1333` | `objects.rs:2408` |
| `Watch` | `info: &WatchInfo` as it is (`body`, `cleanup`, `subscription`) | view `Watch`; `watches` | refused `:954` | `reactivity.rs:414` | `reactivity.rs:918` |
| `Reactive` | `symbol: SymbolId`, `kind: Source or Derived`, `value: Operand` | view `Declaration` of kind `reactive` or `derived` | refused `:912` | `reactivity.rs` | `reactivity.rs` |

**What each write evaluates, said once.**
- `Assign`: the place is evaluated to a designation (its root, then each index, left to right), then the value, then the store (`documentation/values/declaring-values.md:106`; board task E7 for the native engine).
- `Update`: the place is evaluated **once** to a designation, which is used for the read of the old value and for the store. The compile-time lowering evaluates the place's index twice today (`comptime/lower.rs:1146`; the review's probe: 2 calls for 1). `result` is the conversion of the computed value before the store; the right-hand operand has its own.
- `UpdateFields`: the place once, then every value in written order, then every store in written order (`documentation/values/objects.md:97`–108: "evaluating every value first, from left to right, then assigning").

Whether the old value of an `Update` is read before or after its right-hand side runs is not said by the pages I read; §12 asks the question with a recommended answer, and `Update` is not cut before it (§11.2).

**Family 12's fields**, stated here and not in prose: `Assign`, `Update`, `UpdateFields` and `Call` gain `after: WriteEffects<'a>` (`notifies: &[ReactivePlace]` from `reactive_writes`, `relations: &[u32]` from `relation_writes`, `unlinks: &[u32]` from `relation_unlinks`, `notify_relations: bool` from `relation_notifies`); `Local`, `Field` and `Index` gain `tracked: Option<&ReactivePlace>` from `reactive_reads`. All are borrowed, all have two readers (the two generators). The compile-time engine refuses `Watch`, `Reactive`, `Await` and `Start` as forms, with `Refusal::NotAtCompileTime` (§3.1); "two readers" for those four forms means the two generators, which is the rule.

### 1.9 Every view, and the path that handles it

| Views | Handled by |
| --- | --- |
| `Module`, `Block`, `Do` | `Block` |
| `Integer`, `Float`, `BigInt`, `String`, `Boolean`, `None`, `EmptyGroup` | `Constant` |
| `Template`; `Range`; `Tuple`; `Array` | `Template`; `Range`; `Tuple`; `Collection` |
| `Object`, `TypedObject` | `Object` |
| `Spread` | an evaluation of `Object`, `Collection` or `Call`: no form of its own |
| `Name` | `Local`, `Global`, `FunctionValue`, `Member`, `Constant` or `Dereference`, by its resolution |
| `ImplicitMember` | `Member` |
| `Group` | transparent: `Body::form` looks through it; it ends a chain |
| `Copy` | `Copy` |
| `Access` | one `Field` per member, or steps of a `Chain`, or `Global`, `FunctionValue`, `Member`, `Constant` |
| `OptionalAccess` | `Chain` |
| `Index` | `Index`, a step of a `Chain`, or `Field` for a key read |
| `Call` | `Call`, `Convert`, or a step of a `Chain` |
| `PartialApplication`; `Compose` | `Call` with open parameters; `Compose` |
| `Arithmetic`, `Negate`, `Percentage` | `Arithmetic` (or `Constant`) |
| `Equality`; `Comparison`; `Logic`; `Not`; `Fallback`; `Is`; `IsIn` | `Equal`; `Compare`; `Logic`; `Not`; `Fallback`; `Is`; `IsIn` |
| `Declaration` | `Let` or `Reactive` |
| `Use`, `Reuse`, `Provide` | `Borrow` |
| `Destructuring`, `ObjectPattern`, `ArrayPattern`, `TuplePattern`, `DestructuredParameter` | `Destructure` (and the bindings of a `When` arm) |
| `Assignment` | `Assign`; as a field or a named argument, an evaluation of `Object` or `Call` |
| `CompoundAssignment`; `UpdateFields` | `Update`; `UpdateFields` |
| `If`; `When`; `Loop`; `For` | the same names |
| `While`, `WhileLet` | `While` |
| `Break`, `Continue`, `Return`, `Throw`, `Catch`, `Try`, `Assert`, `Watch` | the same names |
| `Await`, `Start` | the same names, or a step of a `Chain` |
| `Lambda` | `Closure` or `FunctionValue`; as a function type, analyzer only |
| `Function`, `ExportFunction`, `Parameters`, `TypeDecl`, `ExportType`, `Namespace`, `ExportNamespace`, `ExportValue`, `Test` | **declaration**: read as today through `Analysis::functions` (`FnInfo`) and `type_decls`; the body of a function is a `Block`, the value of an `ExportValue` is a `Let`. No form: nothing in the engines' handling of declarations is a decision three engines take differently in the audit's 29 rows |
| `Error`, `Unsupported` | **analyzer only**: a file with an error is not generated; `Body::form` answers a refusal the engine reports with the node, as today (`mod.rs:2736`, `:2981`) |
| `ErrorType`, `Union`, `Optional`, `RefType`, `Throws`, `Requires`, `Effect`, `Readonly`, `Link` | **analyzer only**: type expressions; an engine sees the `TypeId` they denote |

86 views: 64 feed the 50 forms (`Copy` now among them), `Group` is transparent, `Spread` is a part, 9 are declarations, 11 are analyzer only.

### 1.10 The flags and the tables

| Flag (23) | Becomes |
| --- | --- |
| the ten check flags | `Checks`, `IndexAccess`, `Conversion::checked` |
| `MOVE` | `Transfer::Move` |
| `PLACE` | `Consumption::Reference`, `Body::place`; on a call, `CallResult::Reference` |
| `NARROWED` | `RecipeStepKind::Payload`, `Field::payload` |
| `CONST_FOLDED` | `Constant` |
| `TYPE_EXPR` | never an operand: a `TypeId` in the form that tests or converts |
| `CAN_FAIL`, `PASSES_ERRORS`, `CALLBACK_CALL` | `Call::fails`, `Call::callback_errors` |
| `GENERIC_APPLICATION` | `FunctionValue::instance`, `Callee::Function::instance` |
| `UTF8_ITERATION` | `Iteration::fused` |
| `STRING_CODE_UNIT`, `CODE_POINT_COUNT` | hints: they stay flags (3, 1, 0 and 2, 2, 2 qualified reads in JavaScript, LLVM, compile time) |
| `UNREACHABLE` | analyzer only (no engine reads it) |

Tables an engine keeps reading directly, because they are not per-node decisions: `types`, `symbols`, `functions`, `type_decls`, `relations`, `relation_sides`, `async_summaries`, `externs`, `derived_params`, `key_set_params`, `submitted_works`, `interval_values`. Tables with one engine reader, which stay that engine's (representation): `reference_layouts`, `reference_sensitive` (JavaScript); `non_escaping` (native storage). Tables no engine reads today and that are **kept** until the family that could use them is done (the audit's decision 7): `reference_origins` (the set of places a reference may designate, in the flow's own place identifiers: `check/references.rs:416`–431), `written_types` (§2.5 reads it for the destructor), `instantiation_origins`. `build_inputs` is settled by the lead's decision, not here. Every other per-node table appears in a "replaces" cell.

### 1.11 The budget

| | Budget | How it is checked |
| --- | ---: | --- |
| Forms in a body | 50 (unchanged: `Variant` left, `Copy` entered) | a count of the variants of `Form` in `lower/form.rs`, in the ratchet test |
| Declaration forms | 0 (was 5: no reader, no task) | — |
| Public fields of the form structures | 170 | a count in the same scan |
| `packages/analyzer/src/lower/`, non-test lines, the generated enum apart | 5,000 (unchanged) | `wc` in the same test; 900 physical lines today, tests included |
| A field read by fewer than two engines | 0 | the acceptance of each adoption batch names, per field, the function that reads it in each engine (the comment-only proxy of the first version is dropped) |

The revision adds content (a reference contract, evaluation lists, the edges of §2.5, per-binding iteration) and removes some (declaration forms, `Variant`, the facts table of the built-in enum, `reference_layouts` in forms, the rank). I keep 5,000 because the largest additions reuse records that exist (`ObjectInfo`, `CallInfo`, `PatternInfo`, `DecisionList`, `WatchInfo` are fields as they are) instead of new structures. Lines per family: the handle, the enum and the dump 600; operands and consumption 450; patterns and `when` 450 (407 exist); chains 300; iteration 300; calls 550; places and writes 450; closures 200; constants 200; arithmetic 250; constructors 300; errors, async and what is owed 550; reactivity and relations 300; reserve 100. If family 11 cannot hold in 550, the budget is raised then, by a decision that names the lines, not now by caution.

## 2. The questions the audit left open, settled

### 2.1 A function per node, behind a handle that can hold a memo

**Decided: `Body::form(node)` is a pure function of the tree and the analysis. The engines only ever hold a `Body`, so a memo can be put behind the same calls without changing one of them.**

- It is what the existing shared decisions already are (`decision_list`, `index_access`, `copies`, `written_positions`).
- It is **not** allocation-free today and the note does not claim it: `decision_list` returns a `Vec` of decisions (`lower/when.rs:87`–94), `result_inputs` a `Vec` and recurses (`lower/copies.rs:43`–87). The rule is narrower: a form borrows every list that exists (`NodeList`, `CallInfo::arguments`, `ObjectInfo::fields`, `PatternInfo::elements`, `loop_results`) and computes the others on request; a repeated computation is memoized only when a measurement shows it.
- "No copies of trees" (`design/compiler-architecture.md`, performance principles) holds by construction.

**What to measure, and where.**
1. Generation alone: the phase `generation` of `--timings`, which the driver times apart from writing (`packages/cli/src/build.rs:449`–467). The audit's "20 to 33% of the check time" is build minus check, writing and the driver included: it is not this number, and no per-phase figure exists yet. The first adoption of a hot construct produces the baseline.
2. The workloads: the 100-file and the 2,000-file inputs of `benchmarks/compiler/`, and one fixture written for this purpose: a function of 200 nested conditionals whose branches read places, and a chain of 200 links (the two shapes where an on-demand answer walks again at each level).
3. On the reserved core (`taskset -c 7`), nine runs, the median and the spread; a change inside the spread of the baseline is "no change".
4. Peak resident memory of the same runs (`/usr/bin/time -v`).
5. Check time (`benchmarks/compiler/check_speed.py`): compile-time evaluation builds forms during the analysis, so `fa check` is concerned as soon as the compile-time lowering adopts a family.
6. The number of `Body::form` and `Body::operand` calls per node of a body (a counter under `debug_assertions`).
7. The size of `Form`: a test asserts `size_of::<Form>() <= 48`. An integer literal is 32 bytes (`I256`); `Constant` therefore holds the node and decodes on request, and a form with two operands holds two nodes and two bytes of consumption, not two full `Operand` values with their conversions (the conversion is asked with the operand).

**The threshold**: an adoption batch that adds more than the spread and more than 1% to generation or to check, or the series more than 3%, or more than 1.5 form requests per node, or any growth of peak memory beyond 2%. Then, in this order: memoize the storage requirement of a conditional operand and the steps of a chain, per body, in two small maps dropped with the body; only if that is not enough, **one** table per file of generated code (not one per body: a body-sized share of one vector indexed by node), owned by the generation of that file and dropped with its analysis.

The parallel note on the analyzer's data model (dense per-node tables) makes `Body::form` cheaper without changing it.

### 2.2 What depends on a generic instance

**Decided: a form is computed on the generic body and holds nothing that depends on the instance; what depends on it is asked through `lower::instance`, with the instance context each engine already has.**

Correction to the first version: the compile-time engine does **not** erase generics. It binds the type arguments of a call and passes value parameters as hidden arguments (`comptime/lower.rs:2038`–2045, `bind_generics` `:2223`, `:226`–243). So two of the three engines have an instance (compile time, native), and JavaScript erases types and passes hidden parameters (`generate/generics.rs:85`).

| What | Asked through | Read today at |
| --- | --- | --- |
| the type of a node, a `TypeId` of a form that holds a parameter | substitution in the `TypeStore` with the instance's arguments | `mod.rs:488` `instance_types`, `units.rs:329` |
| the function a call through a constraint reaches | `lower::instance::callee(call, methods)` from `instantiated_methods` | `calls.rs:1140`–1150; `generate/generics.rs:85`; `comptime/lower.rs:2223` |
| the bodies of a key loop | `lower::instance::key_loop(for, instance)` from `key_loop_bodies` | `constants.rs:494`; `generate/statements.rs:433`; `comptime/lower.rs:1575` |
| the source of an iteration whose iterable has a parameter type | `lower::instance::iteration(for, instance)`; the form says `IterationSource` of the constraint when it is determined, else the query | not located for a parameter-typed iterable: to confirm in the iteration batch |
| the domain and checks of an operator on a value of parameter type | `Domain::OfParameter(ParamId)`: the engine takes the domain of the instance's type and keeps every check | to confirm in family 9 (`check/numbers.rs` on such an operand was not read) |
| whether a `Copy` costs anything, how a value is represented | the engine, from the substituted type | `values.rs:320` |

Not dependent on the instance, by rule: consumption (whether an operand reads a place, whether either side can change, whether it is the last use are properties of the body), the evaluation lists, `IndexAccess`, the steps of a chain, what is owed at an edge.

**Availability is in the type.** `Body<Walking>` gives the facts the walk writes; `Body<Published>` adds those of the seven finish passes (§2.6). A compile-time evaluation that enters a function of another file whose analysis is finished (`check/comptime.rs:277`–288) builds a `Body<Published>` for it. The contract tests of the handle cover: a generic reference result, a key loop of two instances, and an evaluation started while the walk of the same file is incomplete.

### 2.3 How a form refers to a place

**Decided, and corrected: the engines get a recipe to evaluate a place; the identity of a place stays the analyzer's, and there is one of each.**

The first version proposed a `PlaceForm` with its own roots and steps *and* a second identity inside it. The review is right that this is two representations. The two needs are different:

- **Identity** (is this the same place, does it overlap, what may this reference designate) is a question of checking. The flow state already interns places (`flow/mod.rs:28`–110: a root, a parent, a step) and reference origins already use those identifiers, as **sets** of possible origins (`check/references.rs:416`–431; the single representative of `:1059`–1069 exists only for run-time type metadata, as its comment says). No engine asks an identity question today. So no form carries a `PlaceId`; if an engine needs one later, it is added with its two readers.
- **Evaluation** (how to reach it, once) is what an engine needs:

```rust
/// How to evaluate a place expression to a designation. Each step's input is evaluated once, in order.
pub struct PlaceRecipe<'a> { pub root: RecipeRoot, pub steps: RecipeSteps<'a> }   // computed from the node
pub enum RecipeRoot { Local(SymbolId), Global(DeclKey), Reference(SymbolId), Value(NodeId) }
pub struct RecipeStep { pub kind: RecipeStepKind, pub node: NodeId, pub member: u16, pub result: TypeId }
```

A step names the node that makes it (and the member, for an `Access`); the operand of an `Index` or `Key` step and its `IndexAccess` come from that node's `Index` form. `Value(node)` is a place inside the result of an expression (a call that gives a reference: `CallResult::Reference`). A recipe is the checked syntax of the place, resolved: it is derived from the same nodes the walk built its place from, so the two cannot name different things, and it is the designation `Consumption::Reference` promises.

**For L0** (the analyzer audit's S9): the canonical identity is the flow place; the effect paths of signatures (`types/mod.rs:547`) become flow places rooted at a parameter, substitution at a call renames the root; `ReactivePlace` follows. The forms ask nothing of L0 except that it keeps `Analysis::reference_origins` and the walk's place of a node reachable for the day an engine needs them. **Change to E2**: `place_root` answers `RecipeRoot` (its `Local` and `Global`), not a third enumeration.

### 2.4 How evaluation is stated

**Decided: every form that has operands gives an evaluation list: what is evaluated, in which order, each entry exactly once per evaluation of the form. Where a value is used more than once, or where the order of evaluation differs from the order of use, the form has a second list that says where each evaluated value goes. A node never appears twice in an evaluation list.** An engine walks the first list and consumes the second; it has no order and no "evaluate again" of its own to decide.

| Form | Evaluated, in order, once each | Then used |
| --- | --- | --- |
| `Call` | the value callee; the receiver; the written arguments in source order, named included; variadic items | bound to `parameters` in parameter order; omitted parameters take their defaults during binding (§1.6) |
| `Object` | the written fields and the spreads, in source order | each field takes its written value, its projection of a spread, its default, a constant or `none` (`ObjectInfo::fields`) |
| `Compare` | `first`; then each operand, only while the comparisons so far are true | operand *i* is the right side of comparison *i* and the left side of comparison *i + 1* |
| `Update` | the place, to a designation, once; the right-hand value, once | the designation is read and stored to. Whether the read comes before the right-hand value runs is §12, question 1 (recommended: before, as the native engine does) |
| `UpdateFields` | the place, to a designation; every value | every store, in written order, after the last value |
| `Assign` | the place, to a designation; the value | one store |
| `Chain` | the receiver; each step's own inputs when its turn comes | each step consumes the bound result of the one before; an absent optional step ends the chain |
| `When`, `Is` | the subject | every test and every binding reads the bound subject |
| `Destructure` | the value | every bound name projects from it |
| `For` | the iterable | every round |
| `Arithmetic`, `Equal`, `Tuple`, `Collection`, `Template`, `Range`, `IsIn`, `Convert`, `Copy`, `Not` | the operands in written order | the operator, once |
| `Logic`, `Fallback`, `If`, `Catch` | each part at most once, in order, as the form says | — |

The three probes of the review are the three rows where evaluation and use differ and where the compile-time lowering has its own order today: `Compare` (`comptime/lower.rs:1159`–1176 duplicates the middle operand), `Update` (`:1146` evaluates the place twice), `Call` (`:2482`–2525 evaluates in parameter order). With the lists, the lowering has nothing to choose: tasks 7 and 10 of §7 fix the comparison and the call, and the compound assignment is open (§11.2), with the probes as the cases that fail before and pass after.

The dump prints the two lists of each form (§5.2), so a wrong order is a wrong line of text, reviewed once, not three implementations compared by running programs.

### 2.5 What is owed when a lifetime ends

**Open.** The revision designed a query here and claimed that the only dynamic fact is a move. The second review showed that claim wrong (a resource parameter is owned by the callee when its default was chosen and borrowed when it was supplied). The family that needs this comes after the explicit-copy work, so it is not designed further now: §11.1 says what must be covered and what a design must decide. `Body::owed` in §1.1 is a name, not an interface.

### 2.6 What the compile-time lowering becomes

**Decided: `comptime/lower.rs` stays, as the translation of forms into the machine's code (`interpreter/src/ir.rs`, which stays the machine's own). It reads `Form` where it reads `View`, family by family.** It goes from 2,734 lines to 1,600 to 1,900 (the audit's estimate): it loses its own reading of patterns, chains, calls, borrows and places and its number kind rebuilt from the type (`:390`–423), and gains `arith` and `coercions`, which it never reads today.

**Compile-time evaluation runs during the walk** (`check/comptime.rs:47` `evaluate_at`, `:853`, `:933` build a `Lowerer`), before the seven finish passes (`check/mod.rs:746`–759: `finish_modules`, `finish_tasks`, `finish_implicit_writes`, `finish_c_library`, `finish_relations`, `finish_moves`, `finish_reactivity`). So `Body<Walking>`:
- gives every fact the walk writes (types, resolutions, `calls`, `arith`, `coercions`, `patterns`, `loop_results`, captures; measured by the files of their `insert` sites: `check/numbers.rs`, `control.rs`, `effects.rs`);
- has no `owed` and never answers `Transfer::Move`: a read of a place is `Copy` or `Share`, which is a correct reading for an engine that shares values and copies on write (`comptime/lower.rs:786`). It does answer `Consumption::Reference` (a signature fact) and every evaluation list;
- each batch's first task lists the tables its forms read and which pass writes each. A form that needs a finish fact for the compile-time engine is a design error to raise before code.

Its 47 `unsupported(` and 10 `impure(` exits become typed refusals of a form or of a built-in (§3.1), counted.

## 3. The identity of a built-in

### 3.1 The enum: identity only, and exhaustive routing

**Decided.**
- **Generated from the registry as it is**, `builtins::all()` (`builtins/mod.rs:257`–299), not from a count of string literals. The first version's "348 paths" was a regular expression over the source and is withdrawn: entries are also produced by macros (`builtins/numbers.rs:160`–234), and the only true list is the registry's. Task 6 of §7 prints its length.
- **Two levels**: an owner and a member. The owner of a path is everything before its last separator, the member what follows: `Array#push` gives `Builtin::Array(ArrayMember::Push)`, `console.log` gives `Builtin::Console(ConsoleMember::Log)`, `std.time.now` gives `Builtin::StdTime(StdTimeMember::Now)`; a path without separator (`Integer`, `console`) is `Builtin::Name(Name::Integer)`. Each segment is put in Pascal case. When an owner has `#name` and `.name`, the associated one is `NameFunction`. The generator fails on any other collision and its test lists every path with the variant it produced, so the mapping is reviewed, not assumed.
- **Checked in**, `packages/interpreter/src/builtin.rs`: the two-level enum, `path()`, and the conversions with the registry's index. **Nothing else.** It lives in the interpreter crate because that is the lowest crate that matches built-ins (`analyzer/Cargo.toml:11` depends on it). A test of the analyzer renders it from `builtins::all()` and compares; `FA_UPDATE_BUILTINS=1` rewrites it.
- **No facts in that file** (corrected: the first version generated a table of facts there, which would have been a second schema of `Signature` and effects below the crate that owns them). The facts of a built-in have one source, the registry (`builtins/mod.rs:186`–245 `Signature`, the effects once T5 has made them one list), and they reach the engines **resolved, through the forms**: a kept parameter is the operand's consumption, a written receiver is `Consumption::Reference { written }`, the result is `Call::result`, how a callback is visited is `Call::callback_visit`, whether it can fail is `Call::fails`. An engine never asks the registry for a fact, so it cannot keep a list of paths for one.
- **The interpreter's own operations are not built-ins.** `Fields#union`, `Fields#difference` (`interpreter/src/builtins.rs:602`–603) and `$Json.bindDefaults` are operations the lowering emits, with no registry entry. They become variants of a small `Operation` enum of the interpreter's code, beside `Builtin`; they do not enter the generated file.
- **The index is not identity.** Registry indexes follow the enumeration of the component tables and will change when the prelude becomes Fa source. Identity is the path. I found no evidence that an index is persisted (the review found none in the object key, `units.rs:52`–56, `:93`–95); task 6 greps the interface and the cache keys for `BuiltinId`, and if one is persisted the key's version is raised when the order changes.

**Routing that the compiler checks at both levels.** Each engine has one entry function for a built-in call and one for a built-in property. Its outer `match` is over `Builtin` and names every owner; each owner arm calls a function whose `match` is over that owner's member enum and names every member. Neither has a wildcard arm (`clippy::wildcard_enum_match_arm` is denied on these functions, and clippy is part of every acceptance). A new owner fails to compile in the three outer matches; a new member in the three member matches. Other code may test a built-in (`matches!(builtin, Builtin::Array(ArrayMember::Push))`, as the recognizers do), but nothing else routes.

**A built-in an engine does not run is an explicit arm with a typed reason**, reported with the node:

```rust
pub enum Refusal {
    NotAtCompileTime,            // impure or foreign: a rule of the language, known from the registry
    NotOnThisTarget(&'static str), // a documented target restriction, with its diagnostic code; `fa check` already reported it
    NotImplemented,              // a gap of this engine
}
```

The first two are not gaps and come from one source (the registry's purity and target facts; today `comptime/lower.rs:372`–384 and `:1196`–1212 are lists of paths). The ratchet counts the arms that answer `NotImplemented`, per engine, and that count only goes down: it is the "explicit list", with a reason per entry, at the place where the call is lowered.

### 3.2 What the registry must state per built-in

One source: the registry today, the prelude's Fa declarations after P0. The form that carries each fact to the engines is named.

| Fact | Where it is written today | Reaches the engines as |
| --- | --- | --- |
| parameters, in order, with names and defaults | `Signature` (`builtins/mod.rs:186`–245) | `Call::parameters`, `Call::defaults` |
| effect on the receiver and on each parameter | twice: `builtins/array.rs:372`–435 and `builtins/effects.rs` (T5 makes it one) | `Consumption::Reference { written }` |
| a parameter is kept | a list of paths (`check/effects.rs:1898`); for user functions the declaration's kept bit ([argument ownership](../../decisions.md#who-owns-an-argument)) | `Consumption::Value(Move or Copy)` |
| how a callback is visited | nowhere: each engine (`arrays.rs:1830`–1883 stops, `tables.rs:2312`–2330 does not) | `Call::callback_visit` |
| a callback's errors pass through | `CALLBACK_CALL`, `callback_types` | `Call::callback_errors` |
| the result: a value, a reference to an element, a new collection of the receiver's elements | a suffix match (`check/references.rs:1072`–1160) and a list of names (`lower/copies.rs:97`–137) | `Call::result` |
| evaluable at compile time; available on a target | lists of paths (`comptime/lower.rs:372`, `:1196`); `AN004` at check time | `Refusal` |
| suspends or blocks | `builtins/concurrency.rs:273`–298 | `Await`, `async_summaries` |

"Stops at the first deciding item" (`UntilDecided`) is settled for every collection kind ([iterator consumption](../../decisions.md#iterator-chains-are-single-use), board task E8). **T5 and E8 each change the registry, their one source**: T5 the effects, E8 a new column for the visit. Neither writes into the generated file. E8 also corrects the native loop: a behaviour fix the lead decided, landed with its probes.

What the registry does **not** state: the algorithm of a built-in (the stability of `sort`, the hash of a key, the range of `Integer.parse`), written three times in three runtimes; that is the later study.

### 3.3 The contract with the "prelude in Fa" design (P0)

1. **The generator's input is the registry's list of paths**, whatever fills the registry. The enum lands before P0; P0 changes what fills the registry and no engine.
2. **A fact that Fa syntax can say is said in Fa syntax** (`mutates self`, `invalidates`, `throws`, `async`, a result of type `Item in self`, the kept bit as a user signature declares it). For the two that have none (how a callback is visited, not evaluable at compile time) P0 chooses the spelling; this note requires only that it is per declaration and that `lower/` reads it from the registry.
3. **A path is identity**; an index is not, and nothing persists one (or a version is raised, §3.1).
4. Renaming or removing a path is a compile error in the three engines; adding a member or an owner is a compile error in each engine until it has an arm.
5. `Resolution::Builtin` and `Callee::Builtin` keep their meaning.

## 4. The twelve families, in order

The order is the audit's (the damage of its §4). A family is adopted in **slices**: a slice is a set of forms that one batch brings to the three engines together (one task in `lower/` with its expected dumps, one task per engine). The table gives, per family, its forms, the entry points of each engine and what the family closes; the checks of a batch (ratchet, dump, goldens, IR, regression case, suite) are defined once in §7.1. "Leaves" names code that is deleted.

| # | Family | Forms | Adoption: compile time (`comptime/lower.rs`) | Adoption: JavaScript (`generate/`) | Adoption: LLVM | Oracle beyond goldens, IR and ratchet | Closes |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | Operands: transfer and conversion at every sink | `Operand`, `Body` | every sink takes its conversion from the operand and reads `arith` (`:899`, `:1439`, `:1968`, `:1031`, `:2482`, `:1070`) | the 26 sites of `copy_into` and `copy_stored` (`objects.rs:1420`, `:1691`) take an operand; the return (`objects.rs:1554`), the destructuring (`patterns.rs:226`), the captures (`references.rs:1908`); `replaced_root_read` `:1471`, `reusable_array` `:1614`, `is_owned_local` `:1656` leave | E3, then `take` and `owned_as` (`ownership.rs:1629`, `:2184`) receive the operand; `convert` takes `operand.conversion` where it reads `analysis.coercion` | E2's three cases; `generated_reference_matrix`; `analyzer/tests/value_semantics_table.rs`; the IR diff of E3 with every lost move explained | board 10, 27, M4; rows 3, 4, 7, 15 |
| 2 | Patterns and `when`: one list of tests, one equality | `When`, `Is`, `Destructure` | `when` `:2529`–2627, `bind_as` `:2630`, `destructure` `:2661`, `is_pattern` `:465`–536 | `when.rs:24`–446 (its own walk for `is`, `:372`–446, leaves), `patterns.rs:47`–233 (the syntax test of `:111` leaves) | `patterns.rs:328`–786 (`value_in_type` `:706` leaves for equality), `tuples.rs:889`–1040, `mod.rs:2996`–3031 | `dense-when.js` unchanged; `constant-pattern.fa` prints `3 3 2 2`; the `T-WHEN-*` cases; `codegen-js/tests/long_when.rs`; new cases: tuple bindings of an arm, an object rest without named fields, `as { a, b }` at compile time | board 16; rows 5, 10, 11 |
| 3 | Optional chains | `Chain`, `Fallback` | `optional_expression` `:1751`, `optional_guards` `:1781`, `:858` (E5c) | `optionals.rs:25`–248 (E5) | `objects.rs:1951`–2075, `calls.rs:30`; `without_none` `objects.rs:2079` leaves (E5b) | `optional-calls.js` first; `analyzer/tests/optional_chains.rs`; `optional-calls.fa` leaves three skip lists; the whole-program and the per-unit pipelines accept the same chains | board 31; rows 8, 9 |
| 4 | Iteration and loop results | `For`, `Loop`, `While`, `Break`, `Continue` | `:962`–989, `while_let` `:1533`, `for_loop` `:1562`–1646 | `statements.rs:373`–868 | two tasks: `mod.rs:3357`–3668; then the seventeen `for_*` functions of `arrays.rs`, `tables.rs`, `pools.rs`, `iterators.rs`, `patterns.rs`, `tuples.rs`, `relations.rs`, `packed.rs` | the `Bytes` case of board task 23 on seven engines; `hot-loops.js`; identical IR is required here (loops are the hot path) | board 23; row 6 |
| 5 | Calls and the built-in enum | `Call`, `Compose`, `Convert`, `Copy`, `Builtin` | the enum in the interpreter (`builtins.rs:563`–1043, `strings.rs:108`–335, `callbacks.rs:52`–98) and `:2058`; then `call` `:2022`–2222, `arguments` `:2482` | the enum (`functions.rs:1163`–1435 and the literals of twelve files); then `functions.rs:588`–1140 | the enum in two tasks (`calls.rs`, `text.rs`, `io.rs`; then `arrays.rs`, `tables.rs` and the rest: 317 literals); then `calls.rs:18`–395; the receiver walk `calls.rs:673` and the text test `calls.rs:46` leave | one probe per callback method counting the calls on each engine (E8); the `number-api` cases leave the skip lists or enter `refused` | E8; rows 23, 32 |
| 6 | Assignment and places (with L0) | `Assign`, `Update`, `UpdateFields`, `Field`, `Index`, `Dereference`, `Borrow`, `PlaceRecipe` | `:1114`–1158, `:1183`–1481, `place` `:1695`–1740, `access` `:1843` | `statements.rs:957`–1043, `numbers.rs:725`, `objects.rs:350`, `:1011`, `:1333`, `references.rs:936`–1347 | `mod.rs:3177`–3287, `arith.rs:808`, `objects.rs:1636`, `:2224`, `:2408`, `references.rs:727`–954; `is_place` `references.rs:485` leaves | `order.fa` on every target; `generated_reference_matrix`; `codegen-js/tests/reference_abi.rs`; cases for a write of a union's common field and a `use` of an owned optional field | E7's second half; rows 16, 18, 31 |
| 7 | Closures and captures | `Closure`, `FunctionValue` | `lambda` `:1482`, `default_captures` `:303`, `generic_value` `:2452` | `functions.rs:227`, `references.rs:1884`–1946; the capture scan by span `reactivity.rs:724` leaves | the three scans leave (`closures.rs:33`–73, `tasks.rs:1962`, `parallel.rs:615`); `mod.rs:1548` | `design/reviews/repros/local-captures/c06c` and `c02c` as cases; the two fixtures of board task 24 leave the skip lists | board 12 and 24 in part; rows 19, 20 |
| 8 | Constants and compile-time branches | `Constant`, `Local`, `Global`, `Member`, `If` | `:556`–720, `:738`–782, `if_expr` `:1511` | `expressions.rs:55`–63, `:87`, `:293`; the scan `mod.rs:598`–667 leaves | `mod.rs:2529`, `:3034`, `:3302`; the alias following of `constants.rs:53` and `:89` leaves | a `static` `Set` with `Float \| String` keys runs natively; a namespace with a `mutable` collection runs on Bun | board 17; rows 12, 17 |
| 9 | Arithmetic and comparison | `Arithmetic`, `Compare`, `Equal`, `Logic`, `Not`, `IsIn` | `:1070`–1182; the number kind `:390`–423 leaves | `numbers.rs:105`–300, `:634`, `expressions.rs:362`–525 | `arith.rs:94`–260, `:620`–677, `:1326`–1480, `tuples.rs:856` | `checks.js`, `check-bits.js`; identical IR is required; the widened arithmetic of `design/todo.md:12` prints at compile time what Bun prints | rows 7, 15 |
| 10 | Constructors, bindings and blocks | `Object`, `Tuple`, `Collection`, `Template`, `Range`, `Let`, `Block` | `:742`, `:755`, `:789`–794, `:899`, `array` `:1031`, `object` `:1968` | `objects.rs:112`–350, `:796`–832, `collections.rs:49`, `strings.rs:30`, `statements.rs:883` | `objects.rs:967`, `arrays.rs:251`, `tuples.rs:68`, `:524`, `text.rs:1489`, `mod.rs:2628`, `:3095` | `types.js`; a rest object prints in one order on every engine; `do { …; none }` at the type of its destination leaves three skip lists | rows 13, 14 |
| 11 | Errors, async, `destroy` | `Throw`, `Catch`, `Try`, `Return`, `Await`, `Start`, `Assert`, `Body::owed` | `:990`–999, `catch` `:1649`; async stays refused | `errors.rs:29`–35, `tasks.rs:822`, `:1060`, `resources.rs`; the scans `mod.rs:1077` and `tasks.rs:135`–262 leave | `objects.rs:746`–911, `tasks.rs:1746`, `:1905`; the lambda walk `arrays.rs:1589` leaves; `Cleanup::Dispose` reads `owed` | the `14-async` cases (35) and the async programs; resource cases whose `destroy` prints, same order on JavaScript and natively | starts after M12 |
| 12 | Reactivity and relations | `Watch`, `Reactive`, `WriteEffects` | refused, as a form | `reactivity.rs`, `relations.rs` | `reactivity.rs`, `relations.rs` | `11-reactivity` (17 cases), `08-relations` (25) | — |

Notes.
- **Every form is in exactly one family**: family 2 has 3 forms (`When`, `Is`, `Destructure`), 3 has 2, 4 has 5, 5 has 4 (`Call`, `Compose`, `Convert`, `Copy`), 6 has 7, 7 has 2, 8 has 5, 9 has 6, 10 has 7 (`Variant` is gone), 11 has 7, 12 has 2, which is 50; the operand of family 1 is not a form.
- **A family is adopted in slices** (§5.1): a slice is a set of forms, or of sources of one form, that the three engines adopt in one batch. The cells above are the entry points of each engine, not one task each: families 4, 5, 6 and 10 are three or four slices each. The estimate stays the audit's 55 to 80 tasks, now counted as about 25 batches.
- **Shared views.** `Access`, `Index` and `Call` are read by families 3, 5 and 6; `Name` by 7 and 8; `Declaration` by 10 and 12. A family does not wait for a view to disappear: it is done when its *functions* are (§5.1). The raw variant is retired by its last consumer.
- **The native shape recognizers** (the audit's class (o)) are not a class apart for the ratchet (§5.1): a function that reads the tree to choose a representation is marked as such with its reason; a function of those files that takes a program decision (`collection_storage.rs:332`–333 calls the last-use tests) is marked with its family like any other.
- **Order.** The table is the order of the families' damage. The order of the first tasks is §7's alone: instruments, the built-in enum's identity, then the two slices whose cases fail today.

## 5. The ratchet and the dump

### 5.1 The ratchet

The first version counted occurrences of names per engine. The review showed three ways it fails: a read hidden behind another spelling (`self.a.arith`, a local alias, a wrapper named `view`), a view shared by several families that can never reach zero for one of them, and whole files exempted as "recognizers" although they take program decisions. The second design does not count spellings.

**The boundary is marked, and the compiler resolves the names.**
1. Every raw reading interface of the analyzer is marked with `#[deprecated(note = "raw contract: read through fa_analyzer::lower, design/resolved-forms.md")]`: `syntax::view`, each variant of `View`, each per-node table of `Analysis` and its accessor (`arith`, `coercion`, `call`, `flags_of`, `has_flags`, …), each constant of `NodeFlags`, `Builtin::path` and `builtins::get`. The lint is the compiler's: it fires on the item whatever it is called at the use site, through an alias, a re-export, a destructuring or `self.a`.
2. The crates that are not engines allow the lint at their root (the analyzer outside `comptime`, the language server, the command line, the proofs). The three engines deny it at their root, **together with `unfulfilled_lint_expectations`**: `codegen-js`, `codegen-llvm`, `interpreter`, and the module `comptime` of the analyzer.
3. An engine function that still reads raw carries `#[expect(deprecated, reason = "raw: <slice>")]` (the toolchain is 1.100). `expect` and not `allow`: when the function no longer reads anything raw, the expectation is unfulfilled. By itself that is only a warning (the second review compiled it: with `deny(deprecated)` alone a stale `#[expect]` passes); it is an error because the same crate roots deny `unfulfilled_lint_expectations`, so a mark cannot outlive its reason.
4. An engine's own wrapper that hands out a raw type (`generate/mod.rs:858` `view`, `mod.rs:939` `view`, the `flags` and table wrappers) is marked `#[deprecated]` in the engine, so its callers are raw readers too. The test checks by a scan of signatures that no unmarked engine function returns `View`, `NodeFlags` or a reference to a per-node record.
5. **Nothing relies on the boundary before it is proved.** Task 1 of §7 marks three items only, one of each kind (a variant of `View`, a field of `Analysis`, a constant of `NodeFlags`), and a `trybuild` test compiles four small sources against the real crates that must each fail: the variant in a pattern through an alias, the field through a local binding, the flag constant, and a stale `#[expect]`. The second review already compiled the first two cases and the stale expectation on stand-alone sources with this toolchain; the constant produced by `bitflags!` is the unknown, and if the lint does not fire on it the same task gives flag reads a marked accessor and proves that instead. A fifth source, a marked wrapper that returns a `bool` to an unmarked caller, must compile: it is kept as the written record of what the boundary does not see. Only then does marking proceed, one slice at a time (§11.2). The parser's public `TypedSyntaxTree::nodes` and `at` (`packages/parser/src/typed_syntax_tree.rs:11`) are raw interfaces too and are marked with the analyzer's.

**The list.** `packages/analyzer/tests/engine-contract.txt`, written by the test `packages/analyzer/tests/engine_contract.rs`, which scans the engines' sources for the marks (the scan reads only the attribute it defines; names are the compiler's business):

```
# Engine functions that still read the analyzed tree raw. Lines only leave this file.
# Rewritten by FA_UPDATE_CONTRACT=1 cargo test -p fa-analyzer --test main engine_contract::
budget forms 50
budget form-fields 170
budget lower-lines 5000
transition 1a javascript    # E2: the transfer of a stored value, JavaScript first
transition 3a javascript    # E5: the optional chain, JavaScript first
compile-time  4a  comptime/lower.rs  for_loop
javascript    4a  generate/statements.rs  for_items
llvm          4a  lower/arrays.rs  for_items
llvm          representation  lower/views.rs  view_of        # reads the shape of a literal to choose a block copy; no program decision
llvm          1a  lower/collection_storage.rs  owned_storage # calls the last-use tests: a program decision in a recognizer file
compile-time  refusal-not-implemented  9
```

(The lines are illustrations; task 2 of §7 writes the first file.)

**What the test enforces.**
1. *Lines only leave.* A marked function absent from the file fails the test. `FA_UPDATE_CONTRACT=1` rewrites the file and refuses to add a line; adding one needs a hand edit, which review and the integration script see as a `+` line. The integration script compares the file with the trunk's.
2. *A slice is in three engines or in none.* A slice name (`4a`) that appears in some engine columns and not in all fails the test, unless a `transition` line names it. The transitions are the ones E2 to E5 opened; none may be added. This is the lead's rule as a test: a batch that adopts a slice in one engine does not pass on the trunk.
3. *Shared views do not block a family.* A slice is a set of functions, not of views. `View::Access` stays marked as long as any function of any slice uses it; its last consumer removes the variant from the engines' reach.
4. *No exempt file.* A function marked `representation` reads the tree to choose a layout or a code shape and has its reason on the line; that list may shrink and may not grow without the lead. A function of a "recognizer" file that takes a program decision carries its slice.
5. *The budgets*: the variants of `Form`, the public fields of the form structures, the non-test lines of `lower/`, and the count of `Refusal::NotImplemented` arms per engine.

**What tasks 1 and 2 must show red, as tests of the test** (each a fixture source the scan and a compile-fail test run on): a `View` variant matched through an alias (`use View as V`); a table read through `self.a` and through a local binding; a raw read added to an unmarked function while one is removed from another (the same total); a slice left in one engine only.

**Its limit, said plainly.** Inside a function that is already marked, a new raw read is not seen by the compiler. Three things bound it: the function must lose its mark for its slice to complete; the large dispatchers are converted first to `match body.form(node)` with one fallback arm that calls a marked `raw_expression`, so that what remains raw is a shrinking function with one arm per view; and the review of an adoption task reads those functions. Whether a field of a form is really read by two engines is likewise evidence of the batch's acceptance (the function that reads it, per engine), not a scan.

### 5.2 The text dump of the forms

**One renderer, one command**: the second section of T7's differential dump (`fa check --dump-analysis <file>`). The first version allowed a second flag; it is withdrawn. If T7 has not landed, task 5 of §7 lands T7's command with the forms section only, and T7 adds the tables to it.

```
== forms 1 target=bun file=cli/tests/programs/optional-calls.fa
body function shout@41
  47 Return
     evaluates 46 as value(fresh)
  46 Chain : String?
     evaluates 42 as value(share)
     step 43.0 field optional present=String
     step 44 call
     step 45 call
  44 Call builtin=String.Trim result=value fails=no : String
     evaluates receiver bound
     binds parameter 0 = receiver
  …
```

Rules.
- A version number in the header (`forms 1`): a change of format is a change of version, and two binaries with different versions are not compared.
- The path is relative to the package root; the target is printed (the analysis reads `target`); a generic body is printed once, uninstantiated.
- One block per body, in the order of the declarations; inside, one entry per node that has a form, in node order. A body is named by its declaration's name and node number; a local by its name and the node number of its declaration (a name and a line are not unique).
- For every form, its evaluation list and then its use list (§2.4), every field in declaration order, each operand with its consumption and conversion. Lists are printed in their own order; nothing depends on a hash map, an address or the machine.
- The printer is one `match` over `Form` without a wildcard, and its patterns name every field: `..` is not allowed in `lower/dump.rs` (checked by the ratchet test), so a new field does not compile until it is printed.
- A node whose slice is not written prints `raw <View>`; the number of `raw` lines over the 25 golden sources is a line of `engine-contract.txt` and only goes down.

**A deterministic dump can be consistently wrong**, so determinism is not its acceptance. For each slice, three to six small sources have an expected dump **written by hand from the specification before the code** (`packages/analyzer/tests/forms/*.fa` with `*.forms`), reviewed as a statement of the rule; the dumps of the 25 golden sources are checked in beside them as a regression net.

## 6. Risks and their signals

| Risk | Early signal | Where it is seen | What to do |
| --- | --- | --- | --- |
| The forms become the 62 tables again | a 51st form; more than 170 fields; `lower/` above 5,000 lines; a field named after a target or a representation | the budgets of the ratchet test, at every `cargo test` | the task deletes something or is refused; a native need stays a table of that engine |
| A slice stalls after one engine, as `lower/` did | a slice name present in fewer than three columns | check 2 of the ratchet: it fails, it does not warn | the batch does not land |
| An engine keeps its own decision beside the form | a marked function that survives the batch that was to retire it; a function that reads a form and is still marked | the batch's diff of `engine-contract.txt` | the batch does not land until the functions it named are unmarked |
| A raw read hides inside a function already marked | — (not seen mechanically: §5.1, the limit) | review; the fallback dispatcher's arm list | dispatchers are converted first |
| Generation or check gets slower, or heavier | §2.1's threshold, measured against the spread | the report of each batch that touches a hot construct | memoize the two walks; then one table per file |
| The output changes without anybody deciding it | a golden or IR difference outside the list the batch declared | `golden.rs`; `scripts/ir-oracle.sh` (§7.1) | a difference is a fix with its case, declared before, or it is reverted |
| A form needs a fact the walk has not written (§2.6) | a `static` whose value differs from the same code at run time | `Body<Walking>` has no `owed` and no `Move`; for a form whose facts a finish pass writes the boundary is not yet real (§11.3) | the batch's first task lists who writes each table |
| A form starts to depend on the generic instance (§2.2) | a field documented "for this instance" | `Body::form` takes no instance; the dump prints a body once | the question goes to `lower::instance` |
| The ownership series and family 1 edit the same lines | two open tasks naming the same function | the board | family 1's native slice is E3 (M4), sequenced by the lead |
| The native engine loses moves when it trusts the transfer | copies appearing in the IR oracle; a benchmark outside the noise | E3's report, then each native slice of family 1 | each lost move is "unsound before" or goes to the owner of `check/moves/graph.rs` |
| A destroy runs twice or not at all on an edge | a trace that differs between JavaScript and native, or between the two native pipelines | the gate cases of family 11 (§2.5) | no adoption before the traces agree |
| The count of refusals grows instead of the coverage | `refusal-not-implemented` rising | the ratchet | a new built-in lands with its three arms |

## 7. The first tasks after this note

Last pass (second review, then the lead's closing instruction): this section lists **only tasks that the reviewer and I both hold verifiable alone in one to two hours**. Each names the case that is red before it and its gate. What the reviewer judged too large as cut, and that I could not cut smaller with a case and a gate in this pass, is in §11 with its reason. The landing unit for a shared behaviour stays the three-engine batch; the tasks of a batch are green one by one.

### 7.1 The checks, reproducibly

| Check | Command, and what it compares |
| --- | --- |
| Goldens | `cargo test -p fa-codegen-js --test main golden::` (25 Bun snapshots, `codegen-js/tests/golden.rs:14`–55): byte-identical, or exactly the differences the task declared beforehand, by file |
| IR, whole-program pipeline | `scripts/ir-oracle.sh <directory>` (task 3), before and after, then `diff -r`. Inputs: every `benchmarks/**/main.fa` that compiles, which is 26; the four `benchmarks/audit/ports/*` are refused on purpose (`reports/review-moves-liveness-graph.md:48`, where this oracle was first run). Built into an empty directory with `cargo run --release -p fa-codegen-llvm --example build -- <file> -O0 --emit-ir --output=<directory>` (`packages/codegen-llvm/examples/build.rs:7`–12), the overflow option written explicitly in the script. The per-unit pipeline is **not** covered by passing the same file to `fa build`, which chooses that pipeline only for an eligible package and can fall back (`packages/cli/src/build.rs:776`): its oracle needs a named multi-file package and is open (§11) |
| Regression case | `<name>.test.fa` with `static` values and `@test` asserts, which is what makes the compile-time engine evaluate it (`fa check` exits 0; a `-- prints:` line alone does not: `analyzer/tests/cases.rs:16`); and a twin with `-- prints:` for Bun, Node, web and the LLVM targets |
| Suite | `cargo fmt --all`, `cargo clippy --workspace --all-targets`, `cargo test --workspace`; with LLVM enabled when the task touches `codegen-llvm` and for the landing of a batch |

### 7.2 What this note changes in E2 to E8

| Task | Change |
| --- | --- |
| E2 | `place_root` answers `RecipeRoot` (§2.3); `transfer` takes a `Destination`; the transfer is stated at each result input, the conditional node answers a storage requirement (§1.1) |
| E3 | it asks `lower::copies::is_move` instead of naming `NodeFlags::MOVE` |
| E4, E7 | none |
| E5 | the `Chain` of §1.4 for the synchronous chain it already covers; `Await` and `Start` inside the guard are a later slice (§11) |
| E6 | replaced by the iteration slices, which are open (§11) |
| E8 | a behaviour fix the lead decided: it adds the visit to the registry and corrects the native loop in the same task. The three engines read the visit from the form only when routing is cut (§11) |

### 7.3 The tasks, instruments and the built-in enum first

"Lines" are non-test lines of Rust added and removed.

**1. The boundary fires: proof on three items.**
- *Scope.* Mark `#[deprecated]` one item of each kind, chosen at the start for having fewer than ten uses in the engines (candidates: the variant `View::Fallback`, the field `Analysis::loop_results`, the constant `NodeFlags::MOVE`). The three engines deny `deprecated` **and `unfulfilled_lint_expectations`** at their root; each function that uses one of the three items gets `#[expect(deprecated, reason = "raw: …")]`. Nothing else is marked.
- *Files.* `packages/analyzer/src/{syntax.rs,analysis.rs}`, the roots of `codegen-js`, `codegen-llvm`, `interpreter`, `analyzer/src/comptime/mod.rs`, the few functions concerned; `packages/analyzer/tests/boundary/` with a `trybuild` test.
- *Lines.* +15, −0.
- *Red before.* Four fixtures that must fail to compile and compile on the trunk: the variant matched through an alias; the field read through a local binding; the flag constant read in an unmarked function; an `#[expect]` on a function that reads nothing raw.
- *Gate.* The four fail for the stated reason; a fifth fixture, `known_gap_boolean_wrapper` (a marked wrapper that returns `bool`, called from an unmarked function), compiles, and is kept as the written record of what the boundary does not see; goldens identical. If the flag constant made by `bitflags!` does not trigger the lint, the task says so, gives that kind a marked accessor in this same task, and its fixture uses the accessor.
- *Depends on.* Nothing.

**2. The contract list.**
- *Scope.* `engine_contract.rs` scans the marks of task 1 into `engine-contract.txt`; lines only leave; a slice's adoption is recorded by explicit lines (`slice <name> <engine>`), three or none except a named `transition`.
- *Files.* `packages/analyzer/tests/{engine_contract.rs,engine-contract.txt,contract-fixtures/}`. *Lines.* 0.
- *Red before.* Three fixture trees the test must reject: a mark added, a slice recorded for one engine only, a count of `raw` dump lines raised.
- *Gate.* The three rejections; under one second. *Depends on.* Task 1.

**3. The IR oracle of the whole-program pipeline.**
- *Scope.* `scripts/ir-oracle.sh` and its manifest, as §7.1 says. *Lines.* 0 of Rust.
- *Red before.* A scratch change of one lowering line (not committed) must produce a non-empty `diff -r`; the report shows it.
- *Gate.* Two consecutive runs on the trunk are identical; the 26 inputs are listed by path. *Depends on.* Nothing.

**4. The dump renderer, on one decision that is already shared.**
- *Scope.* `lower/dump.rs` renders a `DecisionList` (the subject, each arm's tests with range bounds and inclusivity, its binding, its value) in the format of §5.2; a library test, no command.
- *Files.* `packages/analyzer/src/lower/{mod.rs,dump.rs}`, `packages/analyzer/tests/{forms.rs,forms/}`. *Lines.* +80, −0.
- *Red before.* Two expected dumps written by hand first (a `when` with a range and a binding; one with alternatives and `else`); exchanging two arms in `decision_list` by hand makes the test fail.
- *Gate.* The two dumps; no `..` in the renderer's patterns. *Depends on.* Nothing.

**5. The dump in the command.**
- *Scope.* The forms section of `fa check --dump-analysis <file>` (T7's command; this task creates it with that one section if T7 has not landed): the version line, the relative path, the target, one block per body; `when` nodes rendered, every other node `raw <View>`; the `raw` baseline of the 25 golden sources enters `engine-contract.txt` here, once. This task also adds the count line to `engine_contract.rs` and the fixture tree with a raised count that task 2 listed (deferred here by the lead on 2026-11-25: there is nothing to count before the dump).
- *Files.* `packages/cli/src/lib.rs`, `packages/analyzer/src/lower/dump.rs`. *Lines.* +70, −0.
- *Red before.* A test compares the dump of one golden source across one and eight threads and against its checked-in text.
- *Gate.* That test; `check_speed.py` inside its spread. *Depends on.* Tasks 2 and 4.

**6. The built-in enum: identity.**
- *Scope.* §3.1: the generated, checked-in two-level enum with `path`, `index`, `from_index`; no fact, no engine change. `path` is the spelling used by diagnostics and by the generator; string dispatch on it is what later tasks retire, and it is not marked by task 1.
- *Files.* `packages/interpreter/src/{builtin.rs,lib.rs}`, `packages/analyzer/src/builtins/mod.rs`, `packages/analyzer/tests/builtin_enum.rs`. *Lines.* +40; the generated file apart.
- *Red before.* The staleness test fails when a registry entry is added by a scratch edit; a round-trip test over every entry of `builtins::all()`.
- *Gate.* The mapping path to variant printed and reviewed (`console.log`, `std.time.now`, an owner with `#name` and `.name`); the `grep` that answers whether a registry index is persisted. *Depends on.* Nothing.

**7. A comparison evaluates each operand once, at compile time** (first task of the batch `Compare`).
- *Scope.* The form `Compare` in `lower/` (`first`, then operator and operand pairs: §1.5) with its dump; `comparison` (`comptime/lower.rs:1159`–1176) binds each middle operand to a slot.
- *Lines.* `lower/` +50; compile time +15, −20.
- *Red before.* `compare-once.test.fa` (the comparison half of the review's `evaluation-once.test.fa`: 2 calls for 1 on the trunk), and a false-prefix probe (`3 < middle() < 1 < never()`: `never` is not called).
- *Gate.* `fa check` exits 0 on both; the hand-written dump of a three-operand comparison. *Depends on.* Task 4.
- *Done* (forms-compare, 2026-12-06): `lower/compare.rs`; `tests/cases/comptime/compare-once.fa`, `tests/forms/compare-three-operands.forms`.

**8. The JavaScript generator reads `Compare`.** `comparison_chain` (`generate/expressions.rs:461`). Lines +15, −20. Red before: the twin case with `-- prints:` fails when the middle operand is duplicated by hand. Gate: goldens identical; the function is unmarked if task 1 marked it. Depends on 7.
- *Done* (forms-compare, 2026-12-06): goldens identical; the twin is `tests/cases/flow/comparison-chain-once.fa`.

**9. The LLVM generator reads `Compare`.** `arith.rs:1435`. Lines +15, −20. Red before: the same twin on the native target. Gate: the IR oracle identical. Depends on 3 and 7. **Tasks 7 to 9 land as one batch**, and record `slice 9a` for the three engines.
- *Done* (forms-compare, 2026-12-06): IR byte-identical on the 26 inputs; `slice 9a` recorded for the three engines.

**10. A direct call of a function of the program evaluates its arguments in written order, at compile time** (first task of the batch `Call`, direct calls).
- *Scope.* `Call::evaluations` and `parameters` for a `Callee::Function` whose arguments are `Given` or `Receiver`, synchronous. Out of scope, and still routed by the code that exists (the form answers "not this slice" for them): a value callee, variadic arguments, reference arguments, omitted parameters, `start`. `arguments` (`comptime/lower.rs:2482`–2525) evaluates the first list into slots and passes the second.
- *Lines.* `lower/` +80, −20; compile time +30, −20.
- *Red before.* The review's `named-argument-order.test.fa` (12 for 21 on the trunk).
- *Gate.* `fa check` exits 0; the hand-written dump of a call with two named arguments out of order. *Depends on.* Task 4.

**11. The JavaScript generator reads it** (`generate/functions.rs:980`–1061, the same subset). Lines +20, −40. Red before: the twin with `-- prints:` fails when the order is taken from the parameters by hand. Gate: goldens identical. Depends on 10.

**12. The LLVM generator reads it** (`calls.rs:276`–303: the sort by source span leaves for this subset). Lines +20, −30. Gate: the IR oracle identical; the twin on the native target. Depends on 3 and 10. **Tasks 10 to 12 land as one batch** (`slice 5a`).

**Order.** 1, 3, 4 and 6 have no dependency and start together; then 2 and 5; then the two batches, `Compare` before `Call` because both edit `comptime/lower.rs`.

## 8. What the lead must decide

Already settled by the [original architecture decision](../../archive/decisions-2026-12-13.md#architecture-designed-replacement-resolved-forms-and-the-data-layout-lead-2026-11-25) and only recorded here: `Share`; `every` and `some` stop early; the kept bit belongs to the declaration; `build_inputs`. The three questions about the language are §12, each with a recommended answer.

1. **The built-in enum**: identity only, generated from the registry, checked in, in the interpreter crate, two levels. The alternative for its home is a new crate below the analyzer and the interpreter.
2. **`Check` has eight values**; the build option removes the two overflow checks and the implicit sink check, exactly as the two generators do today (§1.1).
3. **The boundary by the `deprecated` lint** (§5.1): accepted only once task 1 has proved it; it costs an allow at the root of the crates that are not engines.
4. **The budget stays** at 50 forms and 5,000 lines as ceilings, with no declaration forms.
5. **The open section** (§11): who designs the end of a lifetime with its family, and in which order the families of §11.2 get their first small task.
6. **P0** takes §3.3 as its contract; **L0** takes §2.3.

## 9. Method and limits

- First version: the engines audit in full, §4 to §8 of the analyzer audit, the summaries of the two readings, the decision sections of the four sub-readings, the design pages named in the task, `View`, `NodeFlags`, the fields of `Analysis`, `lower/when.rs`, `lower/copies.rs`, the place types, the three dispatchers.
- Revision: the review in full; the slices it cites and I re-read (`comptime/lower.rs:2482`–2525, `mod.rs:1571`–1611, `lower/copies.rs:90`–137, the two explicit-copy arms, `generate/optionals.rs:20`–110, `check/references.rs:416`–431 and `:1059`–1069, `types/mod.rs:223`–239 and `:471`–497, `analysis.rs:1386`–1415, `generate/statements.rs:539`–605, `comptime/lower.rs:1575`–1601, `mod.rs:3443`–3503, [original architecture decision](../../archive/decisions-2026-12-13.md#architecture-designed-replacement-resolved-forms-and-the-data-layout-lead-2026-11-25)); the two probe programs; the pages on defaults, `start`, cancellation, `.=` and destruction at the lines the review gives; the review's `counts.py`, run.
- **Not read**: the callable metadata graph the pages mention for default owners (I name its owner as a `DeclKey` and no more); the code of the three cleanup mechanisms beyond their function lists; `check/numbers.rs` on an operand of parameter type; the JavaScript order of an object literal's defaults.
- **Not verified by a build**: that the `deprecated` lint fires on a variant in a pattern, on a field and on a `bitflags!` constant (task 1 proves it, with a stated fallback); the command of the IR oracle (task 3 runs it).
- The dump of §5.2 and the lines of `engine-contract.txt` are written by hand as examples.
- Last pass: the second review in full; the two mask functions (`mod.rs:947`–955, `generate/mod.rs:915`–923), `analysis.rs:1640`–1648, `documentation/advanced/concurrency.md:181` and `:789`, `arith.rs:813`–818, `reports/review-moves-liveness-graph.md:46`–50. I did not open the conditional-ownership code the review cites (`generate/functions.rs:431`, `ownership.rs:54`, `mod.rs:2064`, `tasks.rs:886`); §11.1 takes it from the review. The sections the second review marks "partly closed" beyond what this pass corrected are listed in §11.3, not fixed.
- The tables of §1.2 and §1.7 are those of the first version, with the corrections of this revision applied to the cells the review named; the review verified their source anchors.
- Counts, with their convention (the review's `counts.py`): raw `View::` occurrences 174, 542, 870 (compile time, JavaScript, LLVM); path-literal occurrences 287, 296, 323 when a digit is allowed in the member (906), or the audit's 847 without; these are spellings, not registry entries. The rule of `design/parallel-pipeline.md:297` asks a written reason for a new pass over all nodes; it is not a ban.

## 10. Answers to the review

| Finding | Answer |
| --- | --- |
| 1. Call and operand forms erase distinctions | **Accepted.** `Consumption` separates a value from a reference with its contract (`written`, `owner`, `may_be_absent`), from the signature and independent of effects (§1.1); `CallResult` has three values and is independent of `fails` (§1.6); `copy value` is the form `Copy` (§1.5); a `Move` is stated on the read that gives the owner up, and a conditional node answers only a storage requirement (§1.1). The cases the review lists belong to the gates of the slices that are still open (§11.2, §11.3) |
| 2. Evaluation order cannot represent once-only evaluation | **Accepted.** The rank is gone; a form gives an evaluation list and, where order and use differ, a use list (§2.4). The comparison and named-argument probes are the red-before cases of tasks 7 and 10; the compound-assignment probe waits with `Update` (§11.2). A precision: two of the three were in the first version as predictions (`comptime/lower.rs:1146` and `:1169`, from row 33 of the audit); the review ran them, and found the third |
| 3. The destruction query cannot say what is owed on a failing or cancelling edge | **Accepted in full after the second review.** I had refused a separate initialization state; the second review showed conditional ownership that is not a move (a defaulted against a supplied resource parameter), so the refusal is withdrawn. The design is not attempted here: §11.1 states what it must cover and decide |
| 4. The ratchet can miss a decision and block a family | **Accepted.** Names are resolved by the compiler (marked interfaces, denied in the engines); the list is of functions, by slice; a slice is in three engines or none; no file is exempt (§5.1). One limit remains and is stated: a new raw read inside a function already marked |
| 5. The enum's coverage proof and metadata source | **Accepted.** Identity only in the generated file; facts stay in the registry and reach the engines through the forms; routing is exhaustive at the owner and member levels; refusals are typed; the interpreter's own operations are not built-ins; the index is not identity (§3) |
| 6. Signatures disagree with their implementation | **Accepted.** Borrowed or computed is stated per list; `DecisionList`, `ObjectInfo`, `CallInfo`, `PatternInfo`, `WatchInfo`, `AwaitInfo`, `StartInfo` are fields as they are; `Variant` is gone; `Collection` carries the built type; `Domain` has `Fields` and `OfParameter`; `Update::result` is apart from the right-hand operand; the declaration forms are dropped; family 12's fields are in §1.8 |
| 7. The place and generic seams | **Accepted.** One identity (the flow place, in the analyzer) and one recipe (in the forms), no identity in a form (§2.3); `reference_origins` is kept; `reference_layouts` leaves the forms; `Body<Walking>` and `Body<Published>` are two types; compile time is no longer described as erasing generics (§2.2) |
| 8. Iteration is underspecified | **Accepted.** Thirteen collection kinds, nine sources, designation per binding, fusion as a hint beside the form, expansion apart; adoption by source slice (§1.7.1); the pilot is open (§11.2) |
| 9. Task order, acceptance, dependencies | **Accepted, twice.** The second review judged eight of the ten batches too large as cut; §7 now holds twelve tasks that both of us hold verifiable alone (the instruments, the enum's identity, `Compare`, the direct call), and the rest is in §11.2 with what each needs first |
| 10. The performance gate and the dump | **Accepted.** Generation timed apart from writing, a noise policy, peak memory, check time, a deep fixture, a size assertion at 48 bytes, one memo per file if any; one renderer, a version, unique names, no `..` in the printer, a stored `raw` baseline, expected dumps written by hand (§2.1, §5.2) |
| 11. Counts | **Accepted**; §9 gives the convention and the review's figures. "348 paths" is withdrawn |
| 12. Decision references and names | **Accepted.** §8 separates what is settled from what is asked; `Destructure`, `compared_as`, `RecipeStepKind` replace `Bind`, `at`, `PlaceStepKind` |

**What I kept against the direction of the review**, in one place: the budget (50 forms, 5,000 lines) is unchanged although the forms now say more, because the additions reuse existing records; the two-level enum in the interpreter crate; `Check` with eight values. The second review upheld these three as reasonable and overturned the fourth (no initialization state), which is withdrawn.

## 11. Open: to be designed with its family

Nothing in this section is ready to be cut into tasks. Each entry says what must be covered and what a design must decide.

### 11.1 The end of a lifetime (family 11, after the explicit-copy work)

§2.5 of the revision proposed a query `Body::owed(at, edge)` and claimed that the only dynamic fact is a move. **That claim is wrong**, and I withdraw my disagreement with the first review on this point. The second review showed conditional ownership that is not a move:
- a parameter of a resource type is **owned by the callee when its default was chosen and completed, and borrowed when the caller supplied it**. JavaScript keeps a flag that starts false and is set only on the default path, and reads it at the common cleanup point (`generate/functions.rs:431`, `:475`–481). The native engine has a cleanup kind for exactly this, `Cleanup::Flagged`, "a parameter given its default value" (`ownership.rs:54`), registered where the given and default paths join (`mod.rs:2064`); the conditional snapshots of a started task register the same kind (`tasks.rs:886`). At the same exit, with no move, one path owns and the other does not;
- a failure of a call is two different events: during the evaluation of its arguments and defaults (the caller still owns what it evaluated) and after the hand-off (the callee owns what it keeps). One "failure at the call node" merges them.

**What a design must cover.**
1. The three edges: a normal end, a failure, a cancellation. Cancellation is specified: the task's own cancellation signal is kept by no `catch`, only its scope exits run (`documentation/advanced/concurrency.md:789`), and awaiting another cancelled task raises `Cancelled` (`:181`); values are destroyed as at the end of a scope (`:179`).
2. Conditional ownership: supplied against defaulted resource parameters; the snapshots of a started task; a move on some path.
3. A commit point per call: before it, the caller cleans up what it evaluated; after it, the callee does.
4. Partial construction: the completed fields of an object literal when a later one fails (`documentation/values/objects.md:350`); the arguments already evaluated when a default of a `start` fails (`documentation/advanced/concurrency.md:135`).
5. Replacement through an evaluated designation (an index, a reference), the written `destroy` bound to the written type (`documentation/advanced/memory-management.md:357`), and module exit across files (`documentation/reference/language-reference.md:720`).

**What it must decide.** Whether the shared fact is a list per exit or a predicate "still owned here" per owner; where the conditional bit is stated (the form of the parameter, or the cleanup query); what the commit point of a call is in the `Call` form; which of these cases the compile-time engine evaluates and which it refuses. **Its gate**: traces of `destroy` identical on JavaScript and the two native pipelines for a supplied against an omitted resource parameter, a later default that fails, a callee that fails after the hand-off, a partial object literal, a move on one branch, an indexed replacement, a cancellation at an `await`, and module exit with two files.

Until then `Body::owed` is a name, not an interface; no task depends on it.

### 11.2 Families whose first tasks I could not cut small enough in this pass

| Work | Why it is not in §7 | What is needed first |
| --- | --- | --- |
| Marking every raw interface and every engine function (the full boundary) | it is an inventory across three engines, not one task; and a wrapper that returns an ordinary value is not seen | task 1's proof; then one marking task per slice as it is adopted, not one sweep. `TypedSyntaxTree::nodes` and `at` are public and must be marked with the analyzer's interfaces (`packages/parser/src/typed_syntax_tree.rs:11`) |
| The optional chain in three engines | E5 has not landed; "family 3 done" also includes `Fallback`, and `Await` and `Start` inside the guard have no task and no case | E5; then E5b and E5c on the synchronous chain only, each with a fixture path for the whole-program and for the per-unit pipeline; the per-unit IR oracle on a named multi-file package |
| Ownership: the operand adopted at the 26 JavaScript sinks and the 68 native `take` sites | it follows E2, E3 and the explicit-copy work, and shares §11.1's conditional ownership | those three; then one sink kind per task |
| The compound assignment (`Update`) | the order of the old-value read is a language question (§12, question 1), and the interpreter's `Assign` evaluates the value and then the place (`interpreter/src/machine.rs:323`–326): keeping a designation is a change of the machine, not of the lowering | the answer; a probe where the right side fails after the place was evaluated |
| Arithmetic and conversions at compile time | compute type, sink conversion, update and check policy are four contracts; the widened-arithmetic case cannot catch a sink that stops being checked | the policy of §1.1 as fixtures: a narrow sink in a checked and in an unchecked build, an explicit conversion that fails in both; the build option explicit in the IR oracle; then the compute type at one sink |
| Routing built-ins through the enum | converting the interpreter's code to carry a `Builtin` touches every producer and consumer, beyond one owner; map and set paths are read in five generator files and five interpreter files (`interpreter/src/builtins.rs:563`, `tables.rs:2175`) | a behaviour-preserving typed boundary in the interpreter as its own task; one marked fallback, proved unreachable for a migrated owner from calls, properties and recognizers; a test that a new owner and a new member fail to compile; whether a kept callback is the kept bit of a function-typed parameter or a fact of its own |
| Iteration | items, ranges, direct and fused bytes, `@for`, `break` are independent paths | a narrow pilot: board task 23's write through the variable of a direct `Bytes` loop; fused text and unrolled bodies apart |

### 11.3 Points of the form contract the second review left open

They do not block §7's tasks, which use `DecisionList`, `Compare` and the direct `Call` only; each must be closed in the first task of the family that needs it.
- One stored shape per form: `Constant` and `Equal` are described once as holding values and once as holding nodes (§1.2, §1.5 against §2.1); `Field` is one form per member while `Body::form` takes one node; `Body::call` has no signature.
- `Callee::Value(Operand)` and the evaluation list both name the value callee; the list's entries need a case that is not a parameter (the callee, a bound receiver).
- `ReferenceContract::may_be_absent` must be the checked fact (flow absence and narrowing, `check/references.rs:1985`), not the optionality of the type; two references of one optional type differ (`documentation/advanced/reference-checking.md:185`).
- `Call::defaults` needs an absent case for a callable value and the generic binding of the written owner (`documentation/functions/defining-functions.md:731`).
- `Iteration::fused` is a hint inside a form, against §0: it becomes a query. `Expansion::Unrolled` must also carry the per-item branch choices and constants of `unrolled_items` (`analysis.rs:1173`), which both generators read.
- `Body<Walking>` shares `form` and `place` with `Body<Published>`: what a walking caller gets for a form whose facts a finish pass writes (`Await`, `Start`) is not defined. `AwaitInfo::kind` holds a string-valued primitive (`analysis.rs:1039`), against the enum's end state.
- The domain of an operator on a parameter type and the source of an iteration over one need a typed unresolved case resolved in one place, not per engine.
- A hot-source baseline for §2.1 must exist before the first hot adoption; the memo's key and lifetime against target and analysis state are not stated.

## 12. Language questions for the lead

1. **In `target += value`, is the old value of the target read before or after `value` is evaluated?** The pages I read do not say. Recommended: **before**. The target is evaluated once to a place, its value is read, `value` is evaluated, the result is stored. It is JavaScript's order, which `documentation/values/declaring-values.md:106` already takes as the reference for assignment, and it is what the native engine does (`arith.rs:815`–817: the place, then the load). One sentence in `declaring-values.md`; a probe on the three engines before the `Update` form is cut.
2. **In an object literal, when do the defaults of the omitted fields run, against the written fields and the spreads?** Recommended: **the written fields and the spreads in source order, each once, then the defaults of the omitted fields in declaration order**. It is what the native engine does (`objects.rs:984`–991) and what a call does with its omitted parameters (`documentation/functions/defining-functions.md:114`). I did not read the JavaScript order: a probe first; one sentence in `documentation/values/objects.md`.
3. **Does a `catch` stop the cancellation of its own task?** Answered by the implementation section, not by the page's main text: the signal "that no `catch` keeps" (`documentation/advanced/concurrency.md:789`), while awaiting another cancelled task raises `Cancelled`, which a `catch` does see (`:181`). Recommended: **say it in the main text**, one sentence under "Cancelling a task" (`:167`): a task that is cancelled runs its scope exits and none of its `catch` handlers.
