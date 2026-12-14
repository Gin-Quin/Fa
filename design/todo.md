# Open work

Open [tasks.base](tasks.base) in Obsidian with the repository root as the vault. **Table** and **Board** show all tasks in priority order. **Board** uses the optional [Kanban Base](https://community.obsidian.md/plugins/kanban-base) plugin. Dragging a card updates its `status`.

- **By priority** groups tasks from `P1` (highest) to `P5`, followed by `Non classée`. **Next** shows ranked tasks that are still open.
- **By tag** groups tasks by their first tag, then sorts by priority. To find a tag in any position, filter the **Tags** column in **Table**, or enter `file.hasTag("javascript")` in the advanced filter.
- **By area** groups tasks by domain. **Blocked** lists tasks waiting on a dependency.

Keep one Markdown note per independent action in `design/tasks/`. Use the action as its filename and link it here under the relevant heading. Keep expected behavior, reproductions and related reports together.

- Set `area` to the domain. In `tags`, put the main topic first and include the lowercase domain and relevant cross-cutting tags such as `javascript`, `native` or `tests`. Use a YAML list without the `#` prefix.
- Set `status` to `backlog`, `todo`, `blocked`, `done` or `abandoned`. Keep rejected ideas as `abandoned` with a brief explanation in the note.
- Preserve earlier identifiers in `ids` as a list of strings.

[Queue](#0.%20Next,%20in%20order) · [Compiler issues](#1.%20Trunk%20follow-ups) · [Language](#2.%20Language%20semantics) · [Coverage](#3.%20Completeness) · [Components](#Components%20%28decided%202026-12-03,%20not%20started%29) · [Links](#Contained%20links%20%28adopted,%202026-11-16%29) · [Performance](#4.%20Performance) · [Tools](#5.%20fa%20check%20and%20the%20three%20project%20shapes)

Record completed work in the [journal](journal.md) and lasting choices in [decisions.md](decisions.md). Earlier investigations and branch names are in the [December snapshot](archive/2026-12-13/todo.md).

## 0. Next, in order

The current alpha work covers memory safety, ownership, references, concurrency, cancellation and reactivity. Recheck dated reports against the current compiler. Track new blockers found during review alongside existing failures.

Set `priority` to `P1` through `P5` for the numbered groups below, or `Non classée` for unranked work. Keep these links in sync when priorities change or tasks leave the queue.

1. Cancellation and subscriptions
   - [Cancel tasks held in local collections on JavaScript](tasks/Cancel%20tasks%20held%20in%20local%20collections%20on%20JavaScript.md)
   - [Skip pending observers when their task is cancelled](tasks/Skip%20pending%20observers%20when%20their%20task%20is%20cancelled.md)
   - [Close escaped subscriptions at scope exit](tasks/Close%20escaped%20subscriptions%20at%20scope%20exit.md)
2. Resource cleanup
   - [Run generic resource finalizers once per instance](tasks/Run%20generic%20resource%20finalizers%20once%20per%20instance.md)
   - [Drop generic union members on JavaScript](tasks/Drop%20generic%20union%20members%20on%20JavaScript.md)
   - [Destroy omitted fields in JavaScript callback results](tasks/Destroy%20omitted%20fields%20in%20JavaScript%20callback%20results.md)
3. Temporaries and early exits
   - [Cancel tasks in awaited temporary records](tasks/Cancel%20tasks%20in%20awaited%20temporary%20records.md)
   - [Unwind thrown detached arguments in evaluation order](tasks/Unwind%20thrown%20detached%20arguments%20in%20evaluation%20order.md)
   - [Release earlier detached arguments on control flow exits](tasks/Release%20earlier%20detached%20arguments%20on%20control%20flow%20exits.md)
   - [Release moved arguments when later evaluation throws](tasks/Release%20moved%20arguments%20when%20later%20evaluation%20throws.md)
4. Reactive aliases and captures
   - [Notify observers through tuple fields on JavaScript](tasks/Notify%20observers%20through%20tuple%20fields%20on%20JavaScript.md)
   - [Notify writes through collection element aliases](tasks/Notify%20writes%20through%20collection%20element%20aliases.md)
   - [Track reactive sources for other element references](tasks/Track%20reactive%20sources%20for%20other%20element%20references.md)
   - [Notify writes through rebindable reactive aliases](tasks/Notify%20writes%20through%20rebindable%20reactive%20aliases.md)
   - [Treat stored state captures as snapshots on JavaScript](tasks/Treat%20stored%20state%20captures%20as%20snapshots%20on%20JavaScript.md)
   - [Refresh generic unique captures in JavaScript watches](tasks/Refresh%20generic%20unique%20captures%20in%20JavaScript%20watches.md)
5. Recursive and callback effects
   - [Refresh recursive function value effects](tasks/Refresh%20recursive%20function%20value%20effects.md)
   - [Validate declared effects after recursive inference](tasks/Validate%20declared%20effects%20after%20recursive%20inference.md)
   - [Propagate rotated parameter effects to convergence](tasks/Propagate%20rotated%20parameter%20effects%20to%20convergence.md)
   - [Track module arguments per callback](tasks/Track%20module%20arguments%20per%20callback.md)
   - [Preserve mutations of flat records in native borrowed lambdas](tasks/Preserve%20mutations%20of%20flat%20records%20in%20native%20borrowed%20lambdas.md)

**Current scope (owner, 2026-12-13).** Prioritize correctness, robustness and developer productivity. Measure changes to the development loop. Defer unrelated optimizations. Keep diagnostic information in [development and test builds](#5.%20fa%20check%20and%20the%20three%20project%20shapes).

**Before the first public alpha** — [Compiler distribution](#Compiler%20distribution).

### Other work by area

The following IDs identify earlier task proposals. Verify dated findings against the current branch before implementation.

- [Unify iteration lowering across engines](tasks/Unify%20iteration%20lowering%20across%20engines.md) · E6, 23
- [Evaluate direct calls in written order](tasks/Evaluate%20direct%20calls%20in%20written%20order.md) · 37, F10, F11, F12
- [Generate the built-in identity enum](tasks/Generate%20the%20built-in%20identity%20enum.md) · F6
- [Hash every interface field in one pass](tasks/Hash%20every%20interface%20field%20in%20one%20pass.md) · T3
- [Read node kinds without decoding nodes](tasks/Read%20node%20kinds%20without%20decoding%20nodes.md) · T4
- [Use one effect list per built-in call](tasks/Use%20one%20effect%20list%20per%20built-in%20call.md) · T5
- [Remove unused analyzer facts and functions](tasks/Remove%20unused%20analyzer%20facts%20and%20functions.md) · T6
- [Expose the analysis dump and compare compiler runs](tasks/Expose%20the%20analysis%20dump%20and%20compare%20compiler%20runs.md) · T7, F5
- [Simplify diagnostic emission sites](tasks/Simplify%20diagnostic%20emission%20sites.md) · T8
- [Unify symbol declaration lookup](tasks/Unify%20symbol%20declaration%20lookup.md) · T9
- [Pair relations once](tasks/Pair%20relations%20once.md) · T10
- [Use recorded relation writes in reactivity checks](tasks/Use%20recorded%20relation%20writes%20in%20reactivity%20checks.md) · T11
- [Share type child traversal](tasks/Share%20type%20child%20traversal.md) · T12
- [Consolidate remaining type traversals](tasks/Consolidate%20remaining%20type%20traversals.md) · T13
- [Read parameter names from FnInfo](tasks/Read%20parameter%20names%20from%20FnInfo.md) · T14
- [Remove small analyzer duplications](tasks/Remove%20small%20analyzer%20duplications.md) · T15
- [Consolidate duplicated analyzer blocks](tasks/Consolidate%20duplicated%20analyzer%20blocks.md) · T16
- [Move proofs into fa-proofs](tasks/Move%20proofs%20into%20fa-proofs.md) · T17
- [Remove legacy parenthesized generic migration](tasks/Remove%20legacy%20parenthesized%20generic%20migration.md) · T18
- [Share constant integer evaluation](tasks/Share%20constant%20integer%20evaluation.md) · T14
- [Investigate intermittent native worker deadlocks](tasks/Investigate%20intermittent%20native%20worker%20deadlocks.md) · 14
- [Print native errors with Mutex payloads](tasks/Print%20native%20errors%20with%20Mutex%20payloads.md) · 29
- [Share optional chain lowering across engines](tasks/Share%20optional%20chain%20lowering%20across%20engines.md) · E5, 31
- [Measure edit to first output](tasks/Measure%20edit%20to%20first%20output.md) · B1
- [Compare incremental analysis with a clean build](tasks/Compare%20incremental%20analysis%20with%20a%20clean%20build.md) · B4
- [Reuse analysis between native builds](tasks/Reuse%20analysis%20between%20native%20builds.md) · B3
- [Measure function versus file cache granularity](tasks/Measure%20function%20versus%20file%20cache%20granularity.md) · B5
- [Verify benchmark tool availability](tasks/Verify%20benchmark%20tool%20availability.md) · 8

### Remaining cross-cutting work

See also [diagnostics and tooling](#5.%20fa%20check%20and%20the%20three%20project%20shapes), [coverage](#3.%20Completeness), [ownership](#Ownership%20and%20callable%20implementation%20work), [links](#Contained%20links%20%28adopted,%202026-11-16%29) and [pool ports](#Deferred%20Goose%20pool%20ports).

- [Audit reference checks and moves across suspension and iteration](tasks/Audit%20reference%20checks%20and%20moves%20across%20suspension%20and%20iteration.md)
- [Evaluate shared immutable function environments](tasks/Evaluate%20shared%20immutable%20function%20environments.md)
- [Review sort staging](tasks/Review%20sort%20staging.md)
- [Define callback failure semantics](tasks/Define%20callback%20failure%20semantics.md)
- [Decide growth through a field versus assignment](tasks/Decide%20growth%20through%20a%20field%20versus%20assignment.md) · L1

## 1. Trunk follow-ups

| Area | Issues |
| --- | --- |
| Tasks | [Requirements](#Task%20ownership%20and%20requirements) · [Cleanup](#Task%20cleanup%20and%20conditional%20values) · [Returned tasks](#Returned%20tasks%20and%20cancellation) · [Detached calls](#Detached%20calls%20and%20argument%20lifetime) |
| Types and patterns | [Narrowing and field order](#Narrowing,%20field%20order%20and%20test%20coverage) · [Runtime type tests](#Runtime%20type%20tests%20and%20printing) · [Unions](#Unions%20and%20patterns) · [Collections and arithmetic](#Patterns,%20native%20collections%20and%20arithmetic) |
| Reactivity | [Calls and aliasing](#Reactive%20calls%20and%20aliasing) · [Reads and subscriptions](#Reactive%20reads%20and%20subscriptions) |
| Calls | [Cross-module closures](#Closures%20and%20references%20across%20modules) · [Writable views](#Writable%20views%20and%20variadics) · [Generic lifetimes](#Calls,%20callbacks%20and%20generic%20lifetimes) · [Escaping functions](#Escaping%20functions%20and%20stored%20tasks) |
| Ownership | [Held references](#References%20held%20across%20operations) · [Moves and destruction](#Moves,%20destruction%20and%20temporary%20values) · [Compiler costs](#Compiler%20costs%20and%20remaining%20ownership%20cases) |
| Tests | [Harness and performance](#Test%20harness%20and%20performance) |

### Task ownership and requirements

- [Trace named tasks passed to detached starts](tasks/Trace%20named%20tasks%20passed%20to%20detached%20starts.md)
- [Drop unused requirements from recursive task results](tasks/Drop%20unused%20requirements%20from%20recursive%20task%20results.md)
- [Resolve local providers inside started blocks](tasks/Resolve%20local%20providers%20inside%20started%20blocks.md)
- [Allow reassignment after a kept start takes ownership](tasks/Allow%20reassignment%20after%20a%20kept%20start%20takes%20ownership.md)
- [Check recursive task arguments against actual escapes](tasks/Check%20recursive%20task%20arguments%20against%20actual%20escapes.md)
- [Name kept task parameters in CONC018](tasks/Name%20kept%20task%20parameters%20in%20CONC018.md)

### Narrowing, field order and test coverage

- [Narrow optional integers in literal patterns](tasks/Narrow%20optional%20integers%20in%20literal%20patterns.md)
- [Compare the largest UInt64 with its literal on native](tasks/Compare%20the%20largest%20UInt64%20with%20its%20literal%20on%20native.md)
- [Narrow optional sized integers to literal values](tasks/Narrow%20optional%20sized%20integers%20to%20literal%20values.md)
- [Check fixtures omitted by the stall harness](tasks/Check%20fixtures%20omitted%20by%20the%20stall%20harness.md) · G7
- [Distinguish integer kinds in analyzer type tests](tasks/Distinguish%20integer%20kinds%20in%20analyzer%20type%20tests.md)
- [Preserve Pick and Omit field order at compile time](tasks/Preserve%20Pick%20and%20Omit%20field%20order%20at%20compile%20time.md)
- [Preserve declaration order for equal record shapes](tasks/Preserve%20declaration%20order%20for%20equal%20record%20shapes.md)
- [Invalidate field order after edits](tasks/Invalidate%20field%20order%20after%20edits.md)

### Runtime type tests and printing

- [Distinguish Pool and Columnar in type tests](tasks/Distinguish%20Pool%20and%20Columnar%20in%20type%20tests.md)
- [Distinguish integer runtime kinds at compile time](tasks/Distinguish%20integer%20runtime%20kinds%20at%20compile%20time.md)
- [Review shared identity in JavaScript worker copies](tasks/Review%20shared%20identity%20in%20JavaScript%20worker%20copies.md)
- [Print synchronous native worker handles consistently](tasks/Print%20synchronous%20native%20worker%20handles%20consistently.md)
- [Format nested pointers in JavaScript](tasks/Format%20nested%20pointers%20in%20JavaScript.md)
- [Recognize typed pointers on Bun](tasks/Recognize%20typed%20pointers%20on%20Bun.md)
- [Complete documented toString support](tasks/Complete%20documented%20toString%20support.md)
- [Infer generic union items from arguments](tasks/Infer%20generic%20union%20items%20from%20arguments.md)
- [Adapt numeric literal patterns to union members](tasks/Adapt%20numeric%20literal%20patterns%20to%20union%20members.md)
- [Adapt numeric comparison literals to optional types](tasks/Adapt%20numeric%20comparison%20literals%20to%20optional%20types.md)
- [Narrow wider union values at compile time](tasks/Narrow%20wider%20union%20values%20at%20compile%20time.md)
- [Distinguish integer and enum discriminants](tasks/Distinguish%20integer%20and%20enum%20discriminants.md)
- [Resolve identical record alternatives](tasks/Resolve%20identical%20record%20alternatives.md)

### Reactive calls and aliasing

- [Skip native watches for unchanged absent values](tasks/Skip%20native%20watches%20for%20unchanged%20absent%20values.md)
- [Suggest yielding only where allowed](tasks/Suggest%20yielding%20only%20where%20allowed.md)
- [Resolve module value uses by identity](tasks/Resolve%20module%20value%20uses%20by%20identity.md)
- [Align copy semantics for mutating parameter aliases](tasks/Align%20copy%20semantics%20for%20mutating%20parameter%20aliases.md)
- [Deduplicate REF013 on a single statement](tasks/Deduplicate%20REF013%20on%20a%20single%20statement.md)

### Task cleanup and conditional values

- [Release loop task borrows after group await](tasks/Release%20loop%20task%20borrows%20after%20group%20await.md)
- [Cancel tasks held in local collections on JavaScript](tasks/Cancel%20tasks%20held%20in%20local%20collections%20on%20JavaScript.md)
- [End module array writes after awaiting a task](tasks/End%20module%20array%20writes%20after%20awaiting%20a%20task.md)

### Unions and patterns

- [Convert collections of wider records on native](tasks/Convert%20collections%20of%20wider%20records%20on%20native.md)
- [Build native unions containing compile-time collections](tasks/Build%20native%20unions%20containing%20compile-time%20collections.md)
- [Print tuples inside unions on Bun](tasks/Print%20tuples%20inside%20unions%20on%20Bun.md)
- [Update native tags when widening union storage](tasks/Update%20native%20tags%20when%20widening%20union%20storage.md)
- [Compare native unions with enumeration members](tasks/Compare%20native%20unions%20with%20enumeration%20members.md)
- [Check integer ranges inside unions on Bun](tasks/Check%20integer%20ranges%20inside%20unions%20on%20Bun.md)
- [Store optional type arguments in native unions](tasks/Store%20optional%20type%20arguments%20in%20native%20unions.md)
- [Print generic enumeration members on JavaScript](tasks/Print%20generic%20enumeration%20members%20on%20JavaScript.md)
- [Avoid double copying narrowed conditionals on JavaScript](tasks/Avoid%20double%20copying%20narrowed%20conditionals%20on%20JavaScript.md)
- [Check each alternative of a type test](tasks/Check%20each%20alternative%20of%20a%20type%20test.md)
- [Infer literal arms from other when branches](tasks/Infer%20literal%20arms%20from%20other%20when%20branches.md)
- [Lower compile-time conditional values on native](tasks/Lower%20compile-time%20conditional%20values%20on%20native.md)
- [Check Void breaks in value loops](tasks/Check%20Void%20breaks%20in%20value%20loops.md)
- [Preserve Float32 and Percentage union members on JavaScript](tasks/Preserve%20Float32%20and%20Percentage%20union%20members%20on%20JavaScript.md)
- [Review shared union member selection](tasks/Review%20shared%20union%20member%20selection.md)
- [Match integer patterns in native unions](tasks/Match%20integer%20patterns%20in%20native%20unions.md)
- [Align Int64 equality and literal matching](tasks/Align%20Int64%20equality%20and%20literal%20matching.md)
- [Record integer width selection for union literals](tasks/Record%20integer%20width%20selection%20for%20union%20literals.md)
- [Read optional fields through native record unions](tasks/Read%20optional%20fields%20through%20native%20record%20unions.md)

### Returned tasks and cancellation

- [Convert recursive task results in native inline arrays](tasks/Convert%20recursive%20task%20results%20in%20native%20inline%20arrays.md)
- [Support computed arguments in kept native starts](tasks/Support%20computed%20arguments%20in%20kept%20native%20starts.md)
- [Drop JavaScript record tasks in the required order](tasks/Drop%20JavaScript%20record%20tasks%20in%20the%20required%20order.md)
- [Evaluate omitted defaults at start time on JavaScript](tasks/Evaluate%20omitted%20defaults%20at%20start%20time%20on%20JavaScript.md)
- [Align fatal stops in synchronous JavaScript scripts](tasks/Align%20fatal%20stops%20in%20synchronous%20JavaScript%20scripts.md)
- [Escape reserved filenames in asynchronous JavaScript](tasks/Escape%20reserved%20filenames%20in%20asynchronous%20JavaScript.md)
- [Reduce quadratic checking of await catch expressions](tasks/Reduce%20quadratic%20checking%20of%20await%20catch%20expressions.md)
- [Generate nested key set loops on JavaScript](tasks/Generate%20nested%20key%20set%20loops%20on%20JavaScript.md)
- [Respect native task wake order](tasks/Respect%20native%20task%20wake%20order.md)
- [Align JavaScript task completion and yield flushing](tasks/Align%20JavaScript%20task%20completion%20and%20yield%20flushing.md)
- [Cancel tasks in awaited temporary records](tasks/Cancel%20tasks%20in%20awaited%20temporary%20records.md)
- [Recognize more fresh task results for cancellation](tasks/Recognize%20more%20fresh%20task%20results%20for%20cancellation.md)
- [Preserve joins for nested fresh functions](tasks/Preserve%20joins%20for%20nested%20fresh%20functions.md)
- [Track tasks removed from module arrays](tasks/Track%20tasks%20removed%20from%20module%20arrays.md)
- [Cancel returned tasks on native](tasks/Cancel%20returned%20tasks%20on%20native.md)
- [Stabilize the test harness environment](tasks/Stabilize%20the%20test%20harness%20environment.md)

### Reactive reads and subscriptions

- [Distinguish literal string keys in REA003](tasks/Distinguish%20literal%20string%20keys%20in%20REA003.md)
- [Track reactive getOrInsert reads](tasks/Track%20reactive%20getOrInsert%20reads.md)
- [Align module mutations inside watches](tasks/Align%20module%20mutations%20inside%20watches.md)
- [Notify native watches during module destruction](tasks/Notify%20native%20watches%20during%20module%20destruction.md)
- [Track variadic loop element writes on native](tasks/Track%20variadic%20loop%20element%20writes%20on%20native.md)
- [Notify observers through tuple fields on JavaScript](tasks/Notify%20observers%20through%20tuple%20fields%20on%20JavaScript.md)
- [Release native reactive sources after structural conversion](tasks/Release%20native%20reactive%20sources%20after%20structural%20conversion.md)
- [Skip pending observers when their task is cancelled](tasks/Skip%20pending%20observers%20when%20their%20task%20is%20cancelled.md)
- [Run awaited variadic watches before cancellation on Bun](tasks/Run%20awaited%20variadic%20watches%20before%20cancellation%20on%20Bun.md)
- [Close escaped subscriptions at scope exit](tasks/Close%20escaped%20subscriptions%20at%20scope%20exit.md)
- [Notify writes through collection element aliases](tasks/Notify%20writes%20through%20collection%20element%20aliases.md)
- [Track reactive sources for other element references](tasks/Track%20reactive%20sources%20for%20other%20element%20references.md)
- [Speed up native reactive child lookup](tasks/Speed%20up%20native%20reactive%20child%20lookup.md)
- [Notify writes through rebindable reactive aliases](tasks/Notify%20writes%20through%20rebindable%20reactive%20aliases.md)
- [Share capture facts for closures and observers](tasks/Share%20capture%20facts%20for%20closures%20and%20observers.md)

### Patterns, native collections and arithmetic

- [Allow static literals in type tests](tasks/Allow%20static%20literals%20in%20type%20tests.md)
- [Compile annotated static patterns](tasks/Compile%20annotated%20static%20patterns.md)
- [Treat signed zeros consistently in pattern coverage](tasks/Treat%20signed%20zeros%20consistently%20in%20pattern%20coverage.md)
- [Improve native composite key hashing](tasks/Improve%20native%20composite%20key%20hashing.md)
- [Remove elements through produced pool references](tasks/Remove%20elements%20through%20produced%20pool%20references.md)

### Test harness and performance

- [Stabilize InlineArray slow task warnings](tasks/Stabilize%20InlineArray%20slow%20task%20warnings.md)
- [Reduce division boundary corpus build time](tasks/Reduce%20division%20boundary%20corpus%20build%20time.md)
- [Widen arithmetic at compile time](tasks/Widen%20arithmetic%20at%20compile%20time.md)
- [Validate boolean fill CPU controls](tasks/Validate%20boolean%20fill%20CPU%20controls.md)
- [Repeat map probe and scalar CPU controls](tasks/Repeat%20map%20probe%20and%20scalar%20CPU%20controls.md)
- [Publish recursion facts across units](tasks/Publish%20recursion%20facts%20across%20units.md)
- [Restore cleanup metadata for growing heaps](tasks/Restore%20cleanup%20metadata%20for%20growing%20heaps.md)
- [Avoid partial reads in test watch mode](tasks/Avoid%20partial%20reads%20in%20test%20watch%20mode.md)
- [Compare optional wide integers on JavaScript](tasks/Compare%20optional%20wide%20integers%20on%20JavaScript.md)
- [Prove map borrow initializer safety](tasks/Prove%20map%20borrow%20initializer%20safety.md)
- [Automate read-only table hash parity](tasks/Automate%20read-only%20table%20hash%20parity.md)

### Closures and references across modules

- [Lower captured iterators in native local functions](tasks/Lower%20captured%20iterators%20in%20native%20local%20functions.md) · 24
- [Generate a callback flow test matrix](tasks/Generate%20a%20callback%20flow%20test%20matrix.md)
- [Describe anonymous type methods correctly](tasks/Describe%20anonymous%20type%20methods%20correctly.md)
- [Track reactive sources after variadic spreads](tasks/Track%20reactive%20sources%20after%20variadic%20spreads.md)
- [Notify writes through exported mutating aliases](tasks/Notify%20writes%20through%20exported%20mutating%20aliases.md)
- [Refine unique reads in derived values](tasks/Refine%20unique%20reads%20in%20derived%20values.md)
- [Evaluate local state at compile time](tasks/Evaluate%20local%20state%20at%20compile%20time.md)
- [Refresh generic unique captures in JavaScript watches](tasks/Refresh%20generic%20unique%20captures%20in%20JavaScript%20watches.md)
- [Resolve requirements in watch callbacks](tasks/Resolve%20requirements%20in%20watch%20callbacks.md)
- [Treat stored state captures as snapshots on JavaScript](tasks/Treat%20stored%20state%20captures%20as%20snapshots%20on%20JavaScript.md)
- [Correct REF023 advice for name aliases](tasks/Correct%20REF023%20advice%20for%20name%20aliases.md)
- [Track external references in derived values](tasks/Track%20external%20references%20in%20derived%20values.md)

### Detached calls and argument lifetime

- [Align awaited statement completion on JavaScript](tasks/Align%20awaited%20statement%20completion%20on%20JavaScript.md)
- [Destroy detached method field receivers on JavaScript](tasks/Destroy%20detached%20method%20field%20receivers%20on%20JavaScript.md)
- [Release imported async function arguments on time](tasks/Release%20imported%20async%20function%20arguments%20on%20time.md)
- [Unwind thrown detached arguments in evaluation order](tasks/Unwind%20thrown%20detached%20arguments%20in%20evaluation%20order.md)
- [Release earlier detached arguments on control flow exits](tasks/Release%20earlier%20detached%20arguments%20on%20control%20flow%20exits.md)
- [Drop generic union members on JavaScript](tasks/Drop%20generic%20union%20members%20on%20JavaScript.md)
- [Convert generic task arguments on native](tasks/Convert%20generic%20task%20arguments%20on%20native.md)
- [Align temporary holder destruction across await](tasks/Align%20temporary%20holder%20destruction%20across%20await.md)
- [Release temporary resources after argument conversion](tasks/Release%20temporary%20resources%20after%20argument%20conversion.md)
- [Release sibling resources of temporary call arguments](tasks/Release%20sibling%20resources%20of%20temporary%20call%20arguments.md)
- [Resolve default object field names in FN020](tasks/Resolve%20default%20object%20field%20names%20in%20FN020.md)
- [Separate factory inputs from captured module values](tasks/Separate%20factory%20inputs%20from%20captured%20module%20values.md)

### Writable views and variadics

- [Keep nested union boxes alive across suspension](tasks/Keep%20nested%20union%20boxes%20alive%20across%20suspension.md)
- [Convert recursive resource fields in wider unions](tasks/Convert%20recursive%20resource%20fields%20in%20wider%20unions.md)
- [Test recursive members of wider native unions](tasks/Test%20recursive%20members%20of%20wider%20native%20unions.md)
- [Borrow recursive resources through narrower native records](tasks/Borrow%20recursive%20resources%20through%20narrower%20native%20records.md)
- [Agree on recursive destruction order](tasks/Agree%20on%20recursive%20destruction%20order.md)
- [Lend conditional records with different owner layouts](tasks/Lend%20conditional%20records%20with%20different%20owner%20layouts.md)
- [Combine nested resource projection with sibling moves](tasks/Combine%20nested%20resource%20projection%20with%20sibling%20moves.md)
- [Lower writable native views of errors](tasks/Lower%20writable%20native%20views%20of%20errors.md)
- [Exclude uncalled function fields from unknown effects](tasks/Exclude%20uncalled%20function%20fields%20from%20unknown%20effects.md)
- [Scope mutable bindings inside module loops and blocks](tasks/Scope%20mutable%20bindings%20inside%20module%20loops%20and%20blocks.md)
- [Borrow variadic results at compile time](tasks/Borrow%20variadic%20results%20at%20compile%20time.md)
- [Check writable fields at function conversion](tasks/Check%20writable%20fields%20at%20function%20conversion.md)
- [Convert variadic spread items consistently](tasks/Convert%20variadic%20spread%20items%20consistently.md)

### Calls, callbacks and generic lifetimes

- [Avoid cascading errors when copying task unions](tasks/Avoid%20cascading%20errors%20when%20copying%20task%20unions.md)
- [Release moved arguments when later evaluation throws](tasks/Release%20moved%20arguments%20when%20later%20evaluation%20throws.md)
- [Simplify JavaScript drop flags for unconditional moves](tasks/Simplify%20JavaScript%20drop%20flags%20for%20unconditional%20moves.md)
- [Infer borrows from typed lambda parameters](tasks/Infer%20borrows%20from%20typed%20lambda%20parameters.md)
- [Expand nested function type aliases](tasks/Expand%20nested%20function%20type%20aliases.md)
- [Refine local callback reads after argument moves](tasks/Refine%20local%20callback%20reads%20after%20argument%20moves.md)
- [Destroy omitted fields in JavaScript callback results](tasks/Destroy%20omitted%20fields%20in%20JavaScript%20callback%20results.md)
- [Compute copying local function reach once](tasks/Compute%20copying%20local%20function%20reach%20once.md)
- [Evaluate copying local aliases at compile time](tasks/Evaluate%20copying%20local%20aliases%20at%20compile%20time.md)
- [Avoid copying names in reach analysis](tasks/Avoid%20copying%20names%20in%20reach%20analysis.md)
- [Prove direct uses of aliased closures](tasks/Prove%20direct%20uses%20of%20aliased%20closures.md)
- [Print CArray tuples on JavaScript](tasks/Print%20CArray%20tuples%20on%20JavaScript.md)
- [Correct the FFI009 diagnostic summary](tasks/Correct%20the%20FFI009%20diagnostic%20summary.md)

### Escaping functions and stored tasks

- [Keep local type methods out of JavaScript exports](tasks/Keep%20local%20type%20methods%20out%20of%20JavaScript%20exports.md)
- [Lower renamed native functions over derived values](tasks/Lower%20renamed%20native%20functions%20over%20derived%20values.md)
- [Accept copied closure arguments in CONC018](tasks/Accept%20copied%20closure%20arguments%20in%20CONC018.md)
- [Preserve pattern captures in returned closures](tasks/Preserve%20pattern%20captures%20in%20returned%20closures.md)
- [Review closure origins after escape analysis](tasks/Review%20closure%20origins%20after%20escape%20analysis.md)
- [Choose diagnostics for detached unique captures](tasks/Choose%20diagnostics%20for%20detached%20unique%20captures.md)
- [Support escaping native function environments](tasks/Support%20escaping%20native%20function%20environments.md)
- [Run generic resource finalizers once per instance](tasks/Run%20generic%20resource%20finalizers%20once%20per%20instance.md) · O14
- [Lower aliased local callbacks on native](tasks/Lower%20aliased%20local%20callbacks%20on%20native.md)
- [Reduce deep copies in started closure environments](tasks/Reduce%20deep%20copies%20in%20started%20closure%20environments.md)
- [Check computed temporaries passed to mutating parameters](tasks/Check%20computed%20temporaries%20passed%20to%20mutating%20parameters.md)
- [Notify state changes through function values](tasks/Notify%20state%20changes%20through%20function%20values.md)
- [Export generic function entries in split async builds](tasks/Export%20generic%20function%20entries%20in%20split%20async%20builds.md)
- [Split native builds with generic function coercions](tasks/Split%20native%20builds%20with%20generic%20function%20coercions.md)
- [Lower recursive started blocks in native local functions](tasks/Lower%20recursive%20started%20blocks%20in%20native%20local%20functions.md)

### References held across operations

- [Protect set element fields through reference parameters](tasks/Protect%20set%20element%20fields%20through%20reference%20parameters.md)
- [Deduplicate captured writes in immediate lambdas](tasks/Deduplicate%20captured%20writes%20in%20immediate%20lambdas.md)
- [Allow find through named map chains](tasks/Allow%20find%20through%20named%20map%20chains.md)
- [Initialize native held watches only once](tasks/Initialize%20native%20held%20watches%20only%20once.md)
- [Allow module watches in split native builds](tasks/Allow%20module%20watches%20in%20split%20native%20builds.md)
- [Review namespace state rejection](tasks/Review%20namespace%20state%20rejection.md)
- [Isolate module watches between Bun tests](tasks/Isolate%20module%20watches%20between%20Bun%20tests.md)
- [Support optional native subscriptions](tasks/Support%20optional%20native%20subscriptions.md)
- [Enforce single use of captured iterators](tasks/Enforce%20single%20use%20of%20captured%20iterators.md)
- [Ignore writes in unevaluated type operands](tasks/Ignore%20writes%20in%20unevaluated%20type%20operands.md)
- [Stop rechecking copied references in escaping functions](tasks/Stop%20rechecking%20copied%20references%20in%20escaping%20functions.md)
- [Emit local dependencies of escaping JavaScript functions](tasks/Emit%20local%20dependencies%20of%20escaping%20JavaScript%20functions.md)
- [Specialize JavaScript local functions for integer instances](tasks/Specialize%20JavaScript%20local%20functions%20for%20integer%20instances.md)
- [Decide write semantics for when bindings](tasks/Decide%20write%20semantics%20for%20when%20bindings.md)
- [Describe assignment effects in signatures](tasks/Describe%20assignment%20effects%20in%20signatures.md)
- [Retain native equality operands across deletion](tasks/Retain%20native%20equality%20operands%20across%20deletion.md)
- [Retain native function operands across evaluation](tasks/Retain%20native%20function%20operands%20across%20evaluation.md)
- [Load indexed optional elements on native](tasks/Load%20indexed%20optional%20elements%20on%20native.md)
- [Classify copies by actual storage](tasks/Classify%20copies%20by%20actual%20storage.md)
- [Cover composition and partial application in held operands](tasks/Cover%20composition%20and%20partial%20application%20in%20held%20operands.md)
- [Recheck held operands with sanitizers](tasks/Recheck%20held%20operands%20with%20sanitizers.md)
- [Pinpoint chained receivers in REF013](tasks/Pinpoint%20chained%20receivers%20in%20REF013.md)

### Moves, destruction and temporary values

- [Transfer known unique tuple positions](tasks/Transfer%20known%20unique%20tuple%20positions.md)
- [Move fields out of narrowed optionals on native](tasks/Move%20fields%20out%20of%20narrowed%20optionals%20on%20native.md)
- [Destroy moved locals after statement failure on Bun](tasks/Destroy%20moved%20locals%20after%20statement%20failure%20on%20Bun.md)
- [Destroy destructured module values in Bun tests](tasks/Destroy%20destructured%20module%20values%20in%20Bun%20tests.md)
- [Preserve borrowed optional lookup owners](tasks/Preserve%20borrowed%20optional%20lookup%20owners.md)
- [Lower repeated inline array lookups on native](tasks/Lower%20repeated%20inline%20array%20lookups%20on%20native.md)
- [Call methods after native optional lookups](tasks/Call%20methods%20after%20native%20optional%20lookups.md)
- [Release temporary JavaScript expression values](tasks/Release%20temporary%20JavaScript%20expression%20values.md)
- [Release JavaScript condition and catch temporaries](tasks/Release%20JavaScript%20condition%20and%20catch%20temporaries.md)
- [Release resources after temporary access on Bun](tasks/Release%20resources%20after%20temporary%20access%20on%20Bun.md)
- [Track ownership of conditional block results](tasks/Track%20ownership%20of%20conditional%20block%20results.md)
- [Release mapped iterator values on JavaScript](tasks/Release%20mapped%20iterator%20values%20on%20JavaScript.md)
- [Drop temporary spread resources on Bun](tasks/Drop%20temporary%20spread%20resources%20on%20Bun.md)
- [Handle variadic spreads of data projections](tasks/Handle%20variadic%20spreads%20of%20data%20projections.md)

### Compiler costs and remaining ownership cases

- [Reduce checker memory on large packages](tasks/Reduce%20checker%20memory%20on%20large%20packages.md) · 42
- [Refactor long compiler functions after review](tasks/Refactor%20long%20compiler%20functions%20after%20review.md)
- [Refresh stale compressed link comments](tasks/Refresh%20stale%20compressed%20link%20comments.md)
- [Review task borrow exits and closure capture graphs](tasks/Review%20task%20borrow%20exits%20and%20closure%20capture%20graphs.md)
- [Always evaluate optional call receivers](tasks/Always%20evaluate%20optional%20call%20receivers.md)
- [Suppress GN015 cascades with FFI009](tasks/Suppress%20GN015%20cascades%20with%20FFI009.md)
- [Allow writes to unrelated fields during derived loops](tasks/Allow%20writes%20to%20unrelated%20fields%20during%20derived%20loops.md)
- [Separate module reads from callback arguments](tasks/Separate%20module%20reads%20from%20callback%20arguments.md)
- [Separate captured state reads from callback arguments](tasks/Separate%20captured%20state%20reads%20from%20callback%20arguments.md)
- [Exclude fresh recursive state from local captures](tasks/Exclude%20fresh%20recursive%20state%20from%20local%20captures.md)
- [Refine top-level facts across reactive loops](tasks/Refine%20top-level%20facts%20across%20reactive%20loops.md)

## 2. Language semantics

### Flow checks and effect paths

- [Track module arguments per callback](tasks/Track%20module%20arguments%20per%20callback.md)
- [Scope copied conditional callback captures on JavaScript](tasks/Scope%20copied%20conditional%20callback%20captures%20on%20JavaScript.md)
- [Drop module facts once per await](tasks/Drop%20module%20facts%20once%20per%20await.md)
- [Represent reference roots in reactive analysis](tasks/Represent%20reference%20roots%20in%20reactive%20analysis.md) · R1
- [Pass hidden reactive sources on JavaScript](tasks/Pass%20hidden%20reactive%20sources%20on%20JavaScript.md) · R2
- [Pass hidden reactive sources on native](tasks/Pass%20hidden%20reactive%20sources%20on%20native.md) · R3
- [Return reactive sources with borrowed results](tasks/Return%20reactive%20sources%20with%20borrowed%20results.md) · R5
- [Clean up reactive reference sources](tasks/Clean%20up%20reactive%20reference%20sources.md) · R6
- [Infer type arguments from narrowed union members](tasks/Infer%20type%20arguments%20from%20narrowed%20union%20members.md)
- [Compile aliases of collection lengths](tasks/Compile%20aliases%20of%20collection%20lengths.md)
- [Resolve effect paths through union member fields](tasks/Resolve%20effect%20paths%20through%20union%20member%20fields.md)
- [Preserve field aliases below narrowed optionals](tasks/Preserve%20field%20aliases%20below%20narrowed%20optionals.md)
- [Check cross-file watches at flush points](tasks/Check%20cross-file%20watches%20at%20flush%20points.md)
- [Lower native references through optional chains](tasks/Lower%20native%20references%20through%20optional%20chains.md)
- [Apply invalidation effects of imported methods](tasks/Apply%20invalidation%20effects%20of%20imported%20methods.md)
- [Correct STR005 advice for generic callees](tasks/Correct%20STR005%20advice%20for%20generic%20callees.md)
- [Preserve mutations of flat records in native borrowed lambdas](tasks/Preserve%20mutations%20of%20flat%20records%20in%20native%20borrowed%20lambdas.md)
- [Distinguish recursive calls from function value uses in EFF021](tasks/Distinguish%20recursive%20calls%20from%20function%20value%20uses%20in%20EFF021.md)
- [Check mutually recursive generics independently of order](tasks/Check%20mutually%20recursive%20generics%20independently%20of%20order.md)
- [Reuse module value analysis across cycles](tasks/Reuse%20module%20value%20analysis%20across%20cycles.md)
- [Avoid stack overflow in long analysis chains](tasks/Avoid%20stack%20overflow%20in%20long%20analysis%20chains.md)
- [Carry ownership through built-in method values](tasks/Carry%20ownership%20through%20built-in%20method%20values.md)
- [Remap receiver effects for method values](tasks/Remap%20receiver%20effects%20for%20method%20values.md)
- [Support module and receiver paths in function types](tasks/Support%20module%20and%20receiver%20paths%20in%20function%20types.md)

### External text and bytes

- [Expose exact CString bytes](tasks/Expose%20exact%20CString%20bytes.md)

### Ownership, explicit copies, Set and with

- [Move tasks out of fresh loop records](tasks/Move%20tasks%20out%20of%20fresh%20loop%20records.md)
- [Release borrows of forwarded tasks](tasks/Release%20borrows%20of%20forwarded%20tasks.md)
- [Allow immediate combinator awaits over temporaries](tasks/Allow%20immediate%20combinator%20awaits%20over%20temporaries.md)
- [Allow sum on awaited Task.all results](tasks/Allow%20sum%20on%20awaited%20Task.all%20results.md)
- [End synchronous module writes after task storage](tasks/End%20synchronous%20module%20writes%20after%20task%20storage.md)
- [Accept per-item task callback captures](tasks/Accept%20per-item%20task%20callback%20captures.md)
- [Narrow pending task origins for pattern and catch bindings](tasks/Narrow%20pending%20task%20origins%20for%20pattern%20and%20catch%20bindings.md)
- [Refresh recursive function value effects](tasks/Refresh%20recursive%20function%20value%20effects.md)
- [Validate declared effects after recursive inference](tasks/Validate%20declared%20effects%20after%20recursive%20inference.md)
- [Propagate rotated parameter effects to convergence](tasks/Propagate%20rotated%20parameter%20effects%20to%20convergence.md)
- [Separate factory writes from task effects](tasks/Separate%20factory%20writes%20from%20task%20effects.md)
- [Resolve outer names in shadowed parameter defaults](tasks/Resolve%20outer%20names%20in%20shadowed%20parameter%20defaults.md)
- [Track task facts through function values](tasks/Track%20task%20facts%20through%20function%20values.md) · E3l
- [Track tasks inside returned holders](tasks/Track%20tasks%20inside%20returned%20holders.md) · E3l
- [Track tasks borrowing captured locals](tasks/Track%20tasks%20borrowing%20captured%20locals.md) · E3l

#### Explicit copy enforcement

**Enforcement sequence.** Follow the [ownership plan](reviews/ownership-branch-verdict-2026-11-25.md#5-the-plan-i-recommend). Introduce `MEM004` as a hint for whole bindings and test overlapping CLI fixes (M8). Migrate fixtures (M9–M11), then make it an error (M12). Decide the next steps separately for borrowed sources (`invalidates <parameter>`), path liveness and partial moves, escaping captures, generic conditions and built-in constructions. Port individual changes from `refs/archive/feature/ownership`.

- [Introduce MEM004 as a hint for whole bindings](tasks/Introduce%20MEM004%20as%20a%20hint%20for%20whole%20bindings.md) · M8, WP6
- [Migrate analyzer fixtures to explicit copies](tasks/Migrate%20analyzer%20fixtures%20to%20explicit%20copies.md) · M9, WP6
- [Migrate CLI and JavaScript fixtures to explicit copies](tasks/Migrate%20CLI%20and%20JavaScript%20fixtures%20to%20explicit%20copies.md) · M10, WP6
- [Migrate LLVM fixtures and benchmarks to explicit copies](tasks/Migrate%20LLVM%20fixtures%20and%20benchmarks%20to%20explicit%20copies.md) · M11, WP6
- [Enforce MEM004 as an error](tasks/Enforce%20MEM004%20as%20an%20error.md) · M12, WP6
- [Decide copy enforcement for borrowed sources and invalidation](tasks/Decide%20copy%20enforcement%20for%20borrowed%20sources%20and%20invalidation.md) · WP6
- [Decide copy enforcement for path liveness and partial moves](tasks/Decide%20copy%20enforcement%20for%20path%20liveness%20and%20partial%20moves.md) · WP6
- [Decide copy enforcement for escaping captures](tasks/Decide%20copy%20enforcement%20for%20escaping%20captures.md) · WP6
- [Decide copy enforcement for generic copy conditions](tasks/Decide%20copy%20enforcement%20for%20generic%20copy%20conditions.md) · WP6
- [Decide copy enforcement for built-in constructions](tasks/Decide%20copy%20enforcement%20for%20built-in%20constructions.md) · WP6

#### Further ownership cases

- [Move unique values through conditional targets](tasks/Move%20unique%20values%20through%20conditional%20targets.md)
- [Track boolean facts and literal subjects in flow](tasks/Track%20boolean%20facts%20and%20literal%20subjects%20in%20flow.md)
- [Allow moves after subscription stop](tasks/Allow%20moves%20after%20subscription%20stop.md)
- [Track module reads of top-level started blocks](tasks/Track%20module%20reads%20of%20top-level%20started%20blocks.md)
- [Move resources from defaulted native parameters](tasks/Move%20resources%20from%20defaulted%20native%20parameters.md)
- [Lower consumed array parameter patterns](tasks/Lower%20consumed%20array%20parameter%20patterns.md)
- [Avoid copying recursive list tails on replacement](tasks/Avoid%20copying%20recursive%20list%20tails%20on%20replacement.md)
- [Recognize returned owned locals as moves](tasks/Recognize%20returned%20owned%20locals%20as%20moves.md)
- [Measure liveness buffer reuse](tasks/Measure%20liveness%20buffer%20reuse.md) · 35, M3
- [Migrate value semantics tests to explicit copies](tasks/Migrate%20value%20semantics%20tests%20to%20explicit%20copies.md) · M2
- [Measure ownership category memoization](tasks/Measure%20ownership%20category%20memoization.md)
- [Call native pointer methods through fields](tasks/Call%20native%20pointer%20methods%20through%20fields.md)
- [Refresh generic union payloads after declaration changes](tasks/Refresh%20generic%20union%20payloads%20after%20declaration%20changes.md) · 22
- [Check MEM005 through generic instantiation](tasks/Check%20MEM005%20through%20generic%20instantiation.md)
- [Keep diagnostic registry summaries complete](tasks/Keep%20diagnostic%20registry%20summaries%20complete.md)
- [Unify owned data traversal](tasks/Unify%20owned%20data%20traversal.md)
- [Verify MEM004 for implicit collection copies](tasks/Verify%20MEM004%20for%20implicit%20collection%20copies.md) · M8, F7

### Ownership and callable implementation work

One item per ordered slice of [the WIP assessment §3.4](reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices). Its dependency graph and acceptance criteria are authoritative; the ten questions are resolved by "Lead decisions (2026-11-15)". Specification and reserved `copy` syntax (O1/O4) are on `main`; the former `feature/ownership` is archived under `refs/archive/feature/ownership`, not an active integration branch. Remaining enforcement is listed below and in the [M8–M12 plan](#Ownership,%20explicit%20copies,%20Set%20and%20with). Canonical pages: [memory management](../documentation/advanced/memory-management.md), [generics](../documentation/types/generics.md), [functions](../documentation/functions/defining-functions.md), [concurrency](../documentation/advanced/concurrency.md), [sets](../documentation/collections/sets.md), [unions](../documentation/types/unions.md). Generic values remain restricted by GN030. O35 is measured only after the semantic work stabilizes.

**Sources (branch triage, wave J, 2026-12-06).** The letters name the six WIP snapshots, kept as references under `refs/archive/` (no longer branches): P = `refs/archive/wip/analyzer-partial`, F = `refs/archive/wip/analyzer-pass-fusion`, R = `refs/archive/wip/analyzer-rules`, W = `refs/archive/wip/analyzer-with` (its O3 landed 2026-12-06), H = `refs/archive/wip/shared-handles`, G = `refs/archive/wip/generic-pointers`; read a file with `git show refs/archive/wip/<name>:<path>`. Each has a triage report checked against `main` on 2026-12-03 (`/home/castor/fa-lead/reports/triage-wip-<name>.md`: what landed since, the probes, the slices cut to one or two hours): read it before cutting an item below into a task. None is merged wholesale.

- [Remap global Sync payloads](tasks/Remap%20global%20Sync%20payloads.md) · O2
- [Publish portable callable facts](tasks/Publish%20portable%20callable%20facts.md) · O6
- [Track generic and higher-order copy summaries](tasks/Track%20generic%20and%20higher-order%20copy%20summaries.md) · O9
- [Count JavaScript function environments](tasks/Count%20JavaScript%20function%20environments.md) · O10
- [Count native function environments](tasks/Count%20native%20function%20environments.md) · O11
- [Implement unique JavaScript resource and task ownership](tasks/Implement%20unique%20JavaScript%20resource%20and%20task%20ownership.md) · O12
- [Handle native resource ownership through projections](tasks/Handle%20native%20resource%20ownership%20through%20projections.md) · O13
- [Run generic resource finalizers once per instance](tasks/Run%20generic%20resource%20finalizers%20once%20per%20instance.md) · O14
- [Define unique guard and subscription lifetimes](tasks/Define%20unique%20guard%20and%20subscription%20lifetimes.md) · O15
- [Implement owned Mutex stores](tasks/Implement%20owned%20Mutex%20stores.md) · O16, O16b
- [Recognize generic worker exports](tasks/Recognize%20generic%20worker%20exports.md)
- [Reject freestanding WorkerPool programs](tasks/Reject%20freestanding%20WorkerPool%20programs.md)
- [Unify Bun pointer capabilities](tasks/Unify%20Bun%20pointer%20capabilities.md) · O19
- [Forward generic owner and callback capabilities](tasks/Forward%20generic%20owner%20and%20callback%20capabilities.md) · O20
- [Publish signatures and lower monomorphic with](tasks/Publish%20signatures%20and%20lower%20monomorphic%20with.md) · O21, WP5
- [Generate monomorphic with on JavaScript](tasks/Generate%20monomorphic%20with%20on%20JavaScript.md) · O22, WP5
- [Lower monomorphic with entries and defaults on native](tasks/Lower%20monomorphic%20with%20entries%20and%20defaults%20on%20native.md) · O23, WP5
- [Support async with and static generic specialization](tasks/Support%20async%20with%20and%20static%20generic%20specialization.md) · O24, WP5
- [Implement concrete function coercions](tasks/Implement%20concrete%20function%20coercions.md) · O25
- [Resolve hoisted and qualified function aliases](tasks/Resolve%20hoisted%20and%20qualified%20function%20aliases.md) · O26
- [Support compile-time instances and factory constants](tasks/Support%20compile-time%20instances%20and%20factory%20constants.md) · O27
- [Apply inline named union payload defaults](tasks/Apply%20inline%20named%20union%20payload%20defaults.md) · O28
- [Resolve qualified worker constructors](tasks/Resolve%20qualified%20worker%20constructors.md) · O29
- [Infer and publish NeedsCodec](tasks/Infer%20and%20publish%20NeedsCodec.md) · O30
- [Generate ahead-of-time data codecs](tasks/Generate%20ahead-of-time%20data%20codecs.md) · O31
- [Manage shared transport arena lifetimes](tasks/Manage%20shared%20transport%20arena%20lifetimes.md) · O32a
- [Transport binary Mutex and Channel payloads](tasks/Transport%20binary%20Mutex%20and%20Channel%20payloads.md) · O32b
- [Transfer worker and pool arguments and results](tasks/Transfer%20worker%20and%20pool%20arguments%20and%20results.md) · O32c
- [Complete deferred key loop effects and copies](tasks/Complete%20deferred%20key%20loop%20effects%20and%20copies.md) · O33
- [Publish origin alternatives in analyzer interfaces](tasks/Publish%20origin%20alternatives%20in%20analyzer%20interfaces.md) · O34a
- [Dispatch and destroy origin unions in both backends](tasks/Dispatch%20and%20destroy%20origin%20unions%20in%20both%20backends.md) · O34b

<a id="o34c-static-type-field-enumeration"></a>

- [Complete static type field enumeration](tasks/Complete%20static%20type%20field%20enumeration.md) · O34c
- [Measure analyzer pass reduction](tasks/Measure%20analyzer%20pass%20reduction.md) · O35
- [Share analyzer scan parent tables](tasks/Share%20analyzer%20scan%20parent%20tables.md) · O35
- [Compute analyzer region facts lazily](tasks/Compute%20analyzer%20region%20facts%20lazily.md) · O35
- [Derive reference roots from evaluated facts](tasks/Derive%20reference%20roots%20from%20evaluated%20facts.md) · O35
- [Reuse read indexes for escape analysis](tasks/Reuse%20read%20indexes%20for%20escape%20analysis.md) · O35
- [Support lexical throw inside do catch](tasks/Support%20lexical%20throw%20inside%20do%20catch.md) · O36
- [Enforce worker affinity for tasks and guards](tasks/Enforce%20worker%20affinity%20for%20tasks%20and%20guards.md) · O37
- [Report implicit native string copies](tasks/Report%20implicit%20native%20string%20copies.md)
- [Make native recursive operations stack safe](tasks/Make%20native%20recursive%20operations%20stack%20safe.md)

### Generic follow-ups

- [Move fresh when bindings at last use](tasks/Move%20fresh%20when%20bindings%20at%20last%20use.md) · E3g
- [Use a worklist for generic copy constraints](tasks/Use%20a%20worklist%20for%20generic%20copy%20constraints.md) · E3g
- [Apply copy decisions in the interpreter](tasks/Apply%20copy%20decisions%20in%20the%20interpreter.md)
- [Enforce GN030 on generic function values](tasks/Enforce%20GN030%20on%20generic%20function%20values.md) · WP10
- [Preserve written callback argument types across instantiation](tasks/Preserve%20written%20callback%20argument%20types%20across%20instantiation.md) · WP10
- [Accept bare generic union members against instances](tasks/Accept%20bare%20generic%20union%20members%20against%20instances.md) · WP10
- [Construct native generic unions in generic code](tasks/Construct%20native%20generic%20unions%20in%20generic%20code.md) · WP10
- [Replace native type name heuristics](tasks/Replace%20native%20type%20name%20heuristics.md) · WP10
- [Improve E-DECL-6 generic syntax advice](tasks/Improve%20E-DECL-6%20generic%20syntax%20advice.md) · WP10
- [Diagnose misplaced async in generic signatures](tasks/Diagnose%20misplaced%20async%20in%20generic%20signatures.md) · WP10
- [Format long generic lists](tasks/Format%20long%20generic%20lists.md) · WP10
- [Recover from unclosed generic lists](tasks/Recover%20from%20unclosed%20generic%20lists.md) · WP10
- [Convert the polymorphic recursion guard to an invariant](tasks/Convert%20the%20polymorphic%20recursion%20guard%20to%20an%20invariant.md) · WP10

## 3. Completeness

Work packages follow [the dated inventory §4](reviews/inventory-2026-11-15.md#4-proposed-work-packages-native-first-then-js), with completed portions removed. Cross-references to semantics above describe the same work, not a second assignment. The historical `design/archive/spec-review.md` entries are supporting evidence.

**WP6 — Ownership semantics.** The remaining M8–M12 and O slices in [§2](#2.%20Language%20semantics) own explicit Copy, unique Resource/Task, borrowed ABI, shared handles, written origins and transport. Specification first; MEM003/MEM004 and positive execution on every supported target.

**WP10 — Generics.** The remaining GN030, messages, async ordering, formatter and recovery work is in [Generic follow-ups](#Generic%20follow-ups). The merge settled tuple-ending block lambdas as WFN001 and E-DECL-6 already emits once; neither is a missing feature.

- [Allow reuse between optional slots and required lookups](tasks/Allow%20reuse%20between%20optional%20slots%20and%20required%20lookups.md)
- [Make formatting expression bodies idempotent](tasks/Make%20formatting%20expression%20bodies%20idempotent.md)
- [Lower native method calls after optional chains](tasks/Lower%20native%20method%20calls%20after%20optional%20chains.md)
- [Allow optional reference reuse after narrowing](tasks/Allow%20optional%20reference%20reuse%20after%20narrowing.md)
- [Lower static union key tables on native](tasks/Lower%20static%20union%20key%20tables%20on%20native.md) · 17
- [Handle mutable namespace collections](tasks/Handle%20mutable%20namespace%20collections.md)
- [Publish cross-file reference invalidation facts](tasks/Publish%20cross-file%20reference%20invalidation%20facts.md) · 25
- [Track native derived reads inside map callbacks](tasks/Track%20native%20derived%20reads%20inside%20map%20callbacks.md)
- [Track reactive relations through found elements and owner fields](tasks/Track%20reactive%20relations%20through%20found%20elements%20and%20owner%20fields.md) · 19, R4
- [Preserve compile-time writes through Bytes iteration](tasks/Preserve%20compile-time%20writes%20through%20Bytes%20iteration.md) · E6
- [Preserve native rest object field order](tasks/Preserve%20native%20rest%20object%20field%20order.md)
- [Use Fa names and target limits in native diagnostics](tasks/Use%20Fa%20names%20and%20target%20limits%20in%20native%20diagnostics.md) · WP1
- [Explain comparisons between generic values](tasks/Explain%20comparisons%20between%20generic%20values.md)
- [Correct optional assignment suggestions](tasks/Correct%20optional%20assignment%20suggestions.md)
- [Reject imprecise pinned enumerations on JavaScript](tasks/Reject%20imprecise%20pinned%20enumerations%20on%20JavaScript.md)
- [Close native CheckedPow and float constant skips](tasks/Close%20native%20CheckedPow%20and%20float%20constant%20skips.md) · WP1
- [Run deep recursive fixtures on LLVM targets](tasks/Run%20deep%20recursive%20fixtures%20on%20LLVM%20targets.md) · WP1
- [Support common union fields in frontends](tasks/Support%20common%20union%20fields%20in%20frontends.md)
- [Convert enumeration values to wide integers on JavaScript](tasks/Convert%20enumeration%20values%20to%20wide%20integers%20on%20JavaScript.md)
- [Implement enumeration parsing](tasks/Implement%20enumeration%20parsing.md)
- [Lower named Schema members](tasks/Lower%20named%20Schema%20members.md) · WP2
- [Lower per-item @for at compile time](tasks/Lower%20per-item%20@for%20at%20compile%20time.md) · WP2
- [Preserve reflection metadata in generic functions](tasks/Preserve%20reflection%20metadata%20in%20generic%20functions.md) · WP2
- [Lower relation assignments on LLVM targets](tasks/Lower%20relation%20assignments%20on%20LLVM%20targets.md) · WP3
- [Support async lambdas and function value awaits](tasks/Support%20async%20lambdas%20and%20function%20value%20awaits.md) · WP3
- [Handle large parameter lists at O0](tasks/Handle%20large%20parameter%20lists%20at%20O0.md) · WP3
- [Check WebAssembly shadow stack overflow traps](tasks/Check%20WebAssembly%20shadow%20stack%20overflow%20traps.md) · WP3
- [Support link settings in native and WebAssembly tests](tasks/Support%20link%20settings%20in%20native%20and%20WebAssembly%20tests.md) · WP4
- [Test per-unit packages on native and WebAssembly](tasks/Test%20per-unit%20packages%20on%20native%20and%20WebAssembly.md) · WP4
- [Evaluate JIT linking for shared libraries and archives](tasks/Evaluate%20JIT%20linking%20for%20shared%20libraries%20and%20archives.md) · WP4
- [Activate cross-target with fixtures](tasks/Activate%20cross-target%20with%20fixtures.md) · WP5
- [Implement destructured reference bindings](tasks/Implement%20destructured%20reference%20bindings.md) · WP7, T-DST-11
- [Track lengths of nested literals](tasks/Track%20lengths%20of%20nested%20literals.md) · WP7, T-DST-13
- [Check object errors in catch and when branches](tasks/Check%20object%20errors%20in%20catch%20and%20when%20branches.md) · WP7, E-OBJ-14
- [Lower none-only blocks on LLVM targets](tasks/Lower%20none-only%20blocks%20on%20LLVM%20targets.md)
- [Lower tuple bindings in when arms](tasks/Lower%20tuple%20bindings%20in%20when%20arms.md)
- [Recheck pending analyzer type and advanced cases](tasks/Recheck%20pending%20analyzer%20type%20and%20advanced%20cases.md) · WP8
- [Recheck pending reference and relation cases](tasks/Recheck%20pending%20reference%20and%20relation%20cases.md) · WP8
- [Recheck pending callable and type assignability cases](tasks/Recheck%20pending%20callable%20and%20type%20assignability%20cases.md) · WP8
- [Recheck pending configuration and dependency cases](tasks/Recheck%20pending%20configuration%20and%20dependency%20cases.md) · WP8
- [Support structured value-pool reference arguments on JavaScript](tasks/Support%20structured%20value-pool%20reference%20arguments%20on%20JavaScript.md) · WP11
- [Support arithmetic on Int64-constrained parameters on JavaScript](tasks/Support%20arithmetic%20on%20Int64-constrained%20parameters%20on%20JavaScript.md) · WP11
- [Support first-class builtins on JavaScript](tasks/Support%20first-class%20builtins%20on%20JavaScript.md) · WP11
- [Support recursive JSON parse schemas on JavaScript](tasks/Support%20recursive%20JSON%20parse%20schemas%20on%20JavaScript.md) · WP11
- [Support erased generic and key-set metadata on JavaScript](tasks/Support%20erased%20generic%20and%20key-set%20metadata%20on%20JavaScript.md) · WP11
- [Support generic pointers on JavaScript](tasks/Support%20generic%20pointers%20on%20JavaScript.md) · WP11
- [Support CStruct by-value ABI on JavaScript](tasks/Support%20CStruct%20by-value%20ABI%20on%20JavaScript.md) · WP11
- [Resolve constrained generic items in JSON schemas](tasks/Resolve%20constrained%20generic%20items%20in%20JSON%20schemas.md) · WP11
- [Accept explicit generic arguments on optional methods](tasks/Accept%20explicit%20generic%20arguments%20on%20optional%20methods.md) · WP11
- [Reject instance method values before code generation](tasks/Reject%20instance%20method%20values%20before%20code%20generation.md) · WP11, F7
- [Distinguish object rest from empty array patterns on JavaScript](tasks/Distinguish%20object%20rest%20from%20empty%20array%20patterns%20on%20JavaScript.md) · WP11
- [Implement per-test include and timeout configuration](tasks/Implement%20per-test%20include%20and%20timeout%20configuration.md) · WP13
- [Decide LCOV coverage support](tasks/Decide%20LCOV%20coverage%20support.md) · WP13
- [Resolve workspace package names on native and WebAssembly](tasks/Resolve%20workspace%20package%20names%20on%20native%20and%20WebAssembly.md) · WP13
- [Cover patterns and rest in the interpreter](tasks/Cover%20patterns%20and%20rest%20in%20the%20interpreter.md) · WP14
- [Cover when and then expressions in the interpreter](tasks/Cover%20when%20and%20then%20expressions%20in%20the%20interpreter.md) · WP14
- [Cover conversions in the interpreter](tasks/Cover%20conversions%20in%20the%20interpreter.md) · WP14
- [Cover members and receivers in the interpreter](tasks/Cover%20members%20and%20receivers%20in%20the%20interpreter.md) · WP14
- [Cover effect and type values in the interpreter](tasks/Cover%20effect%20and%20type%20values%20in%20the%20interpreter.md) · WP14
- [Cover assignments in the interpreter](tasks/Cover%20assignments%20in%20the%20interpreter.md) · WP14
- [Cover imported statics in the interpreter](tasks/Cover%20imported%20statics%20in%20the%20interpreter.md) · WP14
- [Cover compile-time parameters in the interpreter](tasks/Cover%20compile-time%20parameters%20in%20the%20interpreter.md) · WP14
- [Check freestanding float output without libc](tasks/Check%20freestanding%20float%20output%20without%20libc.md) · WP15
- [Check freestanding JSON](tasks/Check%20freestanding%20JSON.md) · WP15
- [Check freestanding stack overflow behavior](tasks/Check%20freestanding%20stack%20overflow%20behavior.md) · WP15

- [Reduce division boundary corpus build time](tasks/Reduce%20division%20boundary%20corpus%20build%20time.md)

### Standard library string follow-ups (lead, 2026-11-16)

- [Implement locale collation](tasks/Implement%20locale%20collation.md)
- [Coordinate TcpStream buffers](tasks/Coordinate%20TcpStream%20buffers.md)

### Exact Node/web ratchets and JavaScript follow-ups

- [Expose test module state on JavaScript](tasks/Expose%20test%20module%20state%20on%20JavaScript.md)
- [Extend multi-file analyzer cases to other engines](tasks/Extend%20multi-file%20analyzer%20cases%20to%20other%20engines.md)
- [Resolve Node TcpListener port behavior](tasks/Resolve%20Node%20TcpListener%20port%20behavior.md) · WP12
- [Keep web VM yields live](tasks/Keep%20web%20VM%20yields%20live.md)
- [Synchronize worker pool timeout fixtures](tasks/Synchronize%20worker%20pool%20timeout%20fixtures.md)
- [Verify worker cancellation timing](tasks/Verify%20worker%20cancellation%20timing.md)
- [Protect resources in deep helpers and transport](tasks/Protect%20resources%20in%20deep%20helpers%20and%20transport.md)
- [Lower present continuations in whole native programs](tasks/Lower%20present%20continuations%20in%20whole%20native%20programs.md) · WP11
- [Test CONC010 on per-unit WebAssembly](tasks/Test%20CONC010%20on%20per-unit%20WebAssembly.md)
- [Remove unused detached start temporaries](tasks/Remove%20unused%20detached%20start%20temporaries.md)
- [Support WebAssembly worker threads](tasks/Support%20WebAssembly%20worker%20threads.md)
- [Implement the provisional std.http surface](tasks/Implement%20the%20provisional%20std.http%20surface.md)
- [Verify full Unicode case conversion](tasks/Verify%20full%20Unicode%20case%20conversion.md)
- [Verify JSON output for lone surrogates](tasks/Verify%20JSON%20output%20for%20lone%20surrogates.md)
- [Add move-mutable-use-branch regression](tasks/Add%20move-mutable-use-branch%20regression.md)
- [Add callback-capture-overlap regression](tasks/Add%20callback-capture-overlap%20regression.md)
- [Test cross-unit function composition](tasks/Test%20cross-unit%20function%20composition.md)

- [Close escaped subscriptions at scope exit](tasks/Close%20escaped%20subscriptions%20at%20scope%20exit.md)

### Compiler distribution

Implement the [distribution decision](decisions.md#compiler-distribution) before the first public alpha. Start with a Linux x86-64 archive.

- [Resolve bundled tools relative to the installation](tasks/Resolve%20bundled%20tools%20relative%20to%20the%20installation.md)
- [Test relocated compiler archives on a clean host](tasks/Test%20relocated%20compiler%20archives%20on%20a%20clean%20host.md)
- [Document compiler installation](tasks/Document%20compiler%20installation.md)
- [Automate compiler packaging and installation](tasks/Automate%20compiler%20packaging%20and%20installation.md)

## Components (decided 2026-12-03, not started)

Follow the steps in order. See the [design](components.md), [specification](../documentation/advanced/components.md) and [component decisions](decisions.md#components-separate-elements-from-mounted-instances).

- [Specify application startup](tasks/Specify%20application%20startup.md)
- [Prototype component lowering in plain Fa](tasks/Prototype%20component%20lowering%20in%20plain%20Fa.md)
- [Parse component declarations and trees](tasks/Parse%20component%20declarations%20and%20trees.md)
- [Enable component documentation examples](tasks/Enable%20component%20documentation%20examples.md)
- [Highlight component keywords on the website](tasks/Highlight%20component%20keywords%20on%20the%20website.md)
- [Lower components and test rendered trees](tasks/Lower%20components%20and%20test%20rendered%20trees.md)
- [Implement dynamic component regions](tasks/Implement%20dynamic%20component%20regions.md)
- [Resolve platform files for primitives](tasks/Resolve%20platform%20files%20for%20primitives.md)
- [Build the first DOM renderer](tasks/Build%20the%20first%20DOM%20renderer.md)
- [Build component webview hosts](tasks/Build%20component%20webview%20hosts.md)
- [Build the drawn component renderer](tasks/Build%20the%20drawn%20component%20renderer.md)
- [Evaluate a component test driver](tasks/Evaluate%20a%20component%20test%20driver.md)
- [Evaluate compiling the first frame](tasks/Evaluate%20compiling%20the%20first%20frame.md)
- [Decide runtime renderer selection](tasks/Decide%20runtime%20renderer%20selection.md)

## Contained links (adopted, 2026-11-16)

Owner-path function references, reference defaults/structured results, dependent effect coverage, escaping local-reference capture rejection and reference-type rejection in every owned type position are implemented across checking, JavaScript, native/wasm and compile-time evaluation.

See [Pool links](pool-links.md#implementation-and-evidence). Acceptance programs are `references/links-acceptance-{model,tree,scene,chain-index-copy,containment-errors,target-errors}.fa` in the analyzer cases. InlineArray of owned items and its documentation are integrated.

- [Check link binding containment and effects](tasks/Check%20link%20binding%20containment%20and%20effects.md)
- [Implement dense paged native link storage and Index limits](tasks/Implement%20dense%20paged%20native%20link%20storage%20and%20Index%20limits.md)
- [Relink owned pools on copy and move](tasks/Relink%20owned%20pools%20on%20copy%20and%20move.md)
- [Implement direct object links on JavaScript](tasks/Implement%20direct%20object%20links%20on%20JavaScript.md)
- [Handle link boundaries in reflection JSON and workers](tasks/Handle%20link%20boundaries%20in%20reflection%20JSON%20and%20workers.md)
- [Extend native storage names for synchronization and FFI handles](tasks/Extend%20native%20storage%20names%20for%20synchronization%20and%20FFI%20handles.md)

<a id="performance"></a>

## 4. Performance

- [Reduce checker cost for moved resource locals](tasks/Reduce%20checker%20cost%20for%20moved%20resource%20locals.md)
- [Flatten nested resource cleanup blocks on Bun](tasks/Flatten%20nested%20resource%20cleanup%20blocks%20on%20Bun.md)
- [Free native watches at scope exit](tasks/Free%20native%20watches%20at%20scope%20exit.md)
- [Reduce native task lender overhead](tasks/Reduce%20native%20task%20lender%20overhead.md)
- [Validate string runtime optimizations](tasks/Validate%20string%20runtime%20optimizations.md)
- [Evaluate whole-module cache improvements](tasks/Evaluate%20whole-module%20cache%20improvements.md)
- [Reduce redundant union box helpers in small packages](tasks/Reduce%20redundant%20union%20box%20helpers%20in%20small%20packages.md)
- [Profile wide asynchronous aggregate compilation](tasks/Profile%20wide%20asynchronous%20aggregate%20compilation.md)

### Deferred Goose pool ports

**Deferred Goose pool ports (lead, 2026-11-16).** The
[sixteen-port audit](../benchmarks/audit/ports/README.md) records all structures,
passes and intended Rust rows. Scene/interp/sexp/calc/tree/binary-trees/graph
wait for implementation of the adopted one-way growing-pool links, compact widths and
bounded inline link lists ([decision](pool-links.md); `InlineArray` of owned items is implemented). Do not
use CArray integer-link approximations. Retain the current main rows until then; when replacing them, keep recursive
variants and change Rust pairings together. Sexp needs reverse sibling order
and its parser error path. The scene-children probe now rejects unsupported Array reference fields as REF010; convert it to explicit links when their storage is implemented.

- [Port scene to growing pool links](tasks/Port%20scene%20to%20growing%20pool%20links.md)
- [Port interp to growing pool links](tasks/Port%20interp%20to%20growing%20pool%20links.md)
- [Port sexp to growing pool links](tasks/Port%20sexp%20to%20growing%20pool%20links.md)
- [Port calc to growing pool links](tasks/Port%20calc%20to%20growing%20pool%20links.md)
- [Port tree to growing pool links](tasks/Port%20tree%20to%20growing%20pool%20links.md)
- [Port binary-trees to growing pool links](tasks/Port%20binary-trees%20to%20growing%20pool%20links.md)
- [Port graph to growing pool links](tasks/Port%20graph%20to%20growing%20pool%20links.md)

### Collection and string benchmarks

- [Store borrowed slice keys for explicit words](tasks/Store%20borrowed%20slice%20keys%20for%20explicit%20words.md)
- [Repeat collection port CPU controls](tasks/Repeat%20collection%20port%20CPU%20controls.md)
- [Repeat GrowingArray indexing and push controls](tasks/Repeat%20GrowingArray%20indexing%20and%20push%20controls.md)
- [Recheck string CPU performance after merge](tasks/Recheck%20string%20CPU%20performance%20after%20merge.md)

### Native compilation performance audit

On a checkout with the native [compiler benchmark](../benchmarks/README.md#compiler) suite, reproduce the 2026-12-13 run with `just bench-compiler --suite native --files 100 --lines 500 --seed 1` (50,781 Fa lines). Check the findings on representative applications before generalizing.

- [Evaluate full LTO in release builds](tasks/Evaluate%20full%20LTO%20in%20release%20builds.md)
- [Measure the effect of LLVM IR volume on build time](tasks/Measure%20the%20effect%20of%20LLVM%20IR%20volume%20on%20build%20time.md)
- [Default development builds to O0](tasks/Default%20development%20builds%20to%20O0.md) · WP4

### Benchmark follow-ups

Use the [recorded baseline](../benchmarks/README.md#trunk-baseline--2026-11-16) and [audit protocol](../benchmarks/audit/README.md). Preserve original samples. Report runtime, instructions, memory and sizes independently. For the original ranking, input sizes and outstanding controls see the [performance investigation](archive/2026-12-13/todo.md#4-performance).

- [Profile map initialization and short keys](tasks/Profile%20map%20initialization%20and%20short%20keys.md)
- [Recheck array extents across calls and mutations](tasks/Recheck%20array%20extents%20across%20calls%20and%20mutations.md)
- [Profile string construction and returns](tasks/Profile%20string%20construction%20and%20returns.md)
- [Isolate aggregate traversal costs](tasks/Isolate%20aggregate%20traversal%20costs.md)
- [Extend contiguous segment proofs for growing buffers](tasks/Extend%20contiguous%20segment%20proofs%20for%20growing%20buffers.md)
- [Verify small benchmark margins](tasks/Verify%20small%20benchmark%20margins.md)
- [Investigate Bun memory limit failures](tasks/Investigate%20Bun%20memory%20limit%20failures.md)
- [Check async storage per function](tasks/Check%20async%20storage%20per%20function.md)
- [Measure capture proofs and module verification](tasks/Measure%20capture%20proofs%20and%20module%20verification.md)
- [Measure peak memory on the large compiler benchmark](tasks/Measure%20peak%20memory%20on%20the%20large%20compiler%20benchmark.md)
- [Measure slow-literal-union-250](tasks/Measure%20slow-literal-union-250.md)
- [Optimize contiguous Bytes copy and fill loops](tasks/Optimize%20contiguous%20Bytes%20copy%20and%20fill%20loops.md)
- [Profile checker scaling for array length reads](tasks/Profile%20checker%20scaling%20for%20array%20length%20reads.md)
- [Reduce link and execution costs in warm LLVM tests](tasks/Reduce%20link%20and%20execution%20costs%20in%20warm%20LLVM%20tests.md)

## 5. fa check and the three project shapes

- [Preserve file and line information in backtraces](tasks/Preserve%20file%20and%20line%20information%20in%20backtraces.md) · D7

### Diagnostics audit

The [diagnostics audit](reviews/diagnostics-2026-11-17.md) covered 434 codes and 249 programs with one mistake each. It found 64 cascades, 6 incorrect programs that passed and over 40 ineffective fixes. The programs and outputs are in `/home/castor/fa-lead/reports/repros/diagnostics/`. Follow the [diagnostic style](decisions.md#diagnostics-give-one-actionable-fix-per-mistake) for each group.

- [Assert diagnostic text columns and notes](tasks/Assert%20diagnostic%20text%20columns%20and%20notes.md) · F20
- [Suppress warnings based on failed checks](tasks/Suppress%20warnings%20based%20on%20failed%20checks.md) · F8
- [Order diagnostics and cut parser cascades](tasks/Order%20diagnostics%20and%20cut%20parser%20cascades.md) · F11
- [Deduplicate diagnostics for one mistake](tasks/Deduplicate%20diagnostics%20for%20one%20mistake.md) · F18
- [Explain foreign declaration syntax](tasks/Explain%20foreign%20declaration%20syntax.md) · F1
- [Explain colons in object initializers](tasks/Explain%20colons%20in%20object%20initializers.md) · F2
- [Explain foreign function declarations](tasks/Explain%20foreign%20function%20declarations.md) · F3
- [Explain foreign operators](tasks/Explain%20foreign%20operators.md) · F10
- [Distinguish unknown APIs from compiler gaps](tasks/Distinguish%20unknown%20APIs%20from%20compiler%20gaps.md) · F14
- [Suggest corrections for unknown names](tasks/Suggest%20corrections%20for%20unknown%20names.md) · F6
- [Remove obsolete generic syntax from fixes](tasks/Remove%20obsolete%20generic%20syntax%20from%20fixes.md) · F4
- [Recommend the remainder operator](tasks/Recommend%20the%20remainder%20operator.md) · F5
- [Accept unused catch bindings without warning](tasks/Accept%20unused%20catch%20bindings%20without%20warning.md) · F9
- [Correct module diagnostic fixes](tasks/Correct%20module%20diagnostic%20fixes.md) · F12
- [Use actual names in suggested fixes](tasks/Use%20actual%20names%20in%20suggested%20fixes.md) · F16
- [Require the compile-time call marker](tasks/Require%20the%20compile-time%20call%20marker.md) · F7
- [Reject invalid module filenames](tasks/Reject%20invalid%20module%20filenames.md) · F7
- [Preserve related diagnostic locations in JSON](tasks/Preserve%20related%20diagnostic%20locations%20in%20JSON.md) · F13
- [Render types as written in diagnostics](tasks/Render%20types%20as%20written%20in%20diagnostics.md) · F15
- [Avoid spurious diagnostics inside strings](tasks/Avoid%20spurious%20diagnostics%20inside%20strings.md) · F17
- [Audit diagnostic registry coverage and codes](tasks/Audit%20diagnostic%20registry%20coverage%20and%20codes.md) · WP8
- [Audit nested call and stack limits](tasks/Audit%20nested%20call%20and%20stack%20limits.md)
- [Reproduce the W-ERR-1 slice report](tasks/Reproduce%20the%20W-ERR-1%20slice%20report.md)

### Checker performance

- [Rerun checker acceptance on a quiet machine](tasks/Rerun%20checker%20acceptance%20on%20a%20quiet%20machine.md) · 7
- [Reduce checker AST access costs](tasks/Reduce%20checker%20AST%20access%20costs.md)
- [Reduce checker scratch allocations and copies](tasks/Reduce%20checker%20scratch%20allocations%20and%20copies.md)
- [Eliminate duplicate checker parse and scan work](tasks/Eliminate%20duplicate%20checker%20parse%20and%20scan%20work.md)
- [Reuse checker provenance worklists](tasks/Reuse%20checker%20provenance%20worklists.md) · O35
- [Optimize checker type and interface queries](tasks/Optimize%20checker%20type%20and%20interface%20queries.md)

### Tooling audit

The [tooling audit](reviews/tooling-2026-11-17.md) reported 34 findings on Bun, Node and web, including 11 serious issues. Test projects live in `/home/castor/fa-lead/reports/repros/tooling/`. Cover each finding with a CLI test.

- [Report workspace configuration errors](tasks/Report%20workspace%20configuration%20errors.md) · W1
- [Discover standalone file tests](tasks/Discover%20standalone%20file%20tests.md) · S2, WP13
- [Reject empty library entry points](tasks/Reject%20empty%20library%20entry%20points.md) · P7
- [Resolve imports in standalone files](tasks/Resolve%20imports%20in%20standalone%20files.md) · S1
- [Update standalone lockfiles](tasks/Update%20standalone%20lockfiles.md) · S3
- [Preserve package context when running a file](tasks/Preserve%20package%20context%20when%20running%20a%20file.md) · P3
- [Run the current package without a path](tasks/Run%20the%20current%20package%20without%20a%20path.md) · P2
- [Separate script and application build outputs](tasks/Separate%20script%20and%20application%20build%20outputs.md) · P1
- [Isolate concurrent build staging folders](tasks/Isolate%20concurrent%20build%20staging%20folders.md) · W2
- [Remove stale modules from build output](tasks/Remove%20stale%20modules%20from%20build%20output.md) · W3
- [Exclude test files from application builds](tasks/Exclude%20test%20files%20from%20application%20builds.md) · L2
- [Batch Bun minification across modules](tasks/Batch%20Bun%20minification%20across%20modules.md) · L1
- [Report load errors in JSON output](tasks/Report%20load%20errors%20in%20JSON%20output.md) · C3
- [Support help for individual commands](tasks/Support%20help%20for%20individual%20commands.md) · C1
- [Suggest corrections for mistyped commands](tasks/Suggest%20corrections%20for%20mistyped%20commands.md) · C2
- [Handle broken output pipes](tasks/Handle%20broken%20output%20pipes.md) · C4
- [Report ignored command options](tasks/Report%20ignored%20command%20options.md) · C5
- [Guard against accidental nested projects](tasks/Guard%20against%20accidental%20nested%20projects.md) · C6
- [Format workspace packages by name](tasks/Format%20workspace%20packages%20by%20name.md) · C8
- [Resolve ambiguous folder and package names](tasks/Resolve%20ambiguous%20folder%20and%20package%20names.md) · C9
- [Skip mismatching dependency tags with a warning](tasks/Skip%20mismatching%20dependency%20tags%20with%20a%20warning.md) · D1
- [Isolate updates of a named dependency](tasks/Isolate%20updates%20of%20a%20named%20dependency.md) · D2
- [Reject package dependency cycles](tasks/Reject%20package%20dependency%20cycles.md) · W5
- [Clarify errors for missing sibling packages](tasks/Clarify%20errors%20for%20missing%20sibling%20packages.md) · W6
- [Check lockfile recovery and range changes](tasks/Check%20lockfile%20recovery%20and%20range%20changes.md) · L3
- [Report workspace dependency errors once](tasks/Report%20workspace%20dependency%20errors%20once.md) · W4
- [Report a busy development port](tasks/Report%20a%20busy%20development%20port.md) · C7
- [Stop the web preview server on exit](tasks/Stop%20the%20web%20preview%20server%20on%20exit.md) · P6
- [Verify documented command flags](tasks/Verify%20documented%20command%20flags.md) · P5, G1
- [Document the build output base directory](tasks/Document%20the%20build%20output%20base%20directory.md) · P8
- [Audit native and WebAssembly command combinations](tasks/Audit%20native%20and%20WebAssembly%20command%20combinations.md)

### Coverage and reviews

- [Decide retention of raw benchmark series](tasks/Decide%20retention%20of%20raw%20benchmark%20series.md)
- [Test the command and project shape matrix](tasks/Test%20the%20command%20and%20project%20shape%20matrix.md) · WP13
- [Add missing CLI diagnostic cases](tasks/Add%20missing%20CLI%20diagnostic%20cases.md) · WP13
- [Schedule the second analyzer review](tasks/Schedule%20the%20second%20analyzer%20review.md)
- [Schedule the tooling review](tasks/Schedule%20the%20tooling%20review.md)
- [Schedule final backend reviews](tasks/Schedule%20final%20backend%20reviews.md)

### Findings outside the links reference branch (second review)

- [Preserve places for destructured loop variables](tasks/Preserve%20places%20for%20destructured%20loop%20variables.md)
- [Resolve enclosing fields in nested type methods](tasks/Resolve%20enclosing%20fields%20in%20nested%20type%20methods.md)
