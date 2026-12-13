//! The per-file results of the analysis: side tables indexed by node.
//!
//! Types, resolutions, flags, symbols and diagnostics are filled by the walk
//! (`check/`): dense tables indexed by node, then sparse tables for the
//! minority node classes (arithmetic, sinks with a conversion, functions).
//! The backend-facing part is `types`, `resolutions`, `flags`, `arith`,
//! `coercions` and `symbols` (design §2.6), read through the accessors.
//!
//! # What the backends read
//!
//! - [`Analysis::type_of`]: the type of every expression node. A node flagged
//!   [`NodeFlags::TYPE_EXPR`] is a type written in the source (an annotation,
//!   the callee of a conversion `Int8(x)`): its type is the type it denotes.
//! - [`Analysis::resolution`]: what a name refers to. A local symbol's
//!   declaration is `symbols.symbol(id).decl_node`; a parameter is a
//!   [`SymbolKind::Parameter`](crate::symbols::SymbolKind) whose `decl_node`
//!   is the parameter node; the name of a named argument (`speed` in
//!   `move(1, 2, speed = 3)`) resolves to the parameter it fills.
//! - [`Analysis::flags_of`]: the runtime checks to emit (overflow, sinks,
//!   divisors, conversions…).
//! - [`Analysis::arith`] (an [`ArithInfo`] by value) and
//!   [`Analysis::interval`]: the interval, compute type and root bit of an
//!   integer node. The tables store interned [`IntervalId`]s
//!   (`interval_values`); read them through these accessors.
//! - [`Analysis::function`]: per function declaration and per lambda, its
//!   signature, parameters and body ([`FnInfo`]).
//! - [`Analysis::call`]: per call, what it calls and which argument fills
//!   which parameter, defaults and variadic parts included ([`CallInfo`]):
//!   named arguments are already put in parameter order; the receiver of a
//!   method call is [`Argument::Receiver`].
//! - [`Analysis::type_decl`]: per `type` declaration, its fields in
//!   declaration order (the property order of its JavaScript objects) with
//!   their defaults, and its functions ([`TypeDecl`]).
//! - [`Analysis::object`]: per object literal, the type built and every
//!   field in declaration order: given, default or `none` ([`ObjectInfo`]).
//! - Named unions: a member's tag is its index in the nominal type
//!   (`TypeKind::Member(nominal, index)`), its data `TypeStore::payload`; a
//!   member built with its data is a call with `Callee::Member`.
//! - `coercions`: also the object member of an anonymous union a value is
//!   stored as.
//! - Generics: [`Analysis::instantiation`] gives, per call of a generic
//!   function (`FnInfo::generics` order), per generic application
//!   `sum(Float)`, per typed literal or member construction of a generic type
//!   (`TypeDecl::generics` order), and per generic function value given where
//!   a function type is expected (`names.map(identity)`, on the name node),
//!   the types its parameters are bound to. They may contain the
//!   `TypeKind::Param` of an enclosing generic declaration: a backend
//!   monomorphizing substitutes along the chain of calls. The signature of a
//!   generic function uses `TypeKind::Param`; `TypeStore::substitute` with
//!   `Bindings` gives an instance. A generic built-in method (`Array#map`)
//!   has its own parameters (owned by the `prelude` module).
//! - A function value given for a callback type may declare fewer parameters
//!   than the callback (`FnSig::ignorable`, the `index` of collection
//!   callbacks).
//! - Collections: `TypeKind::Collection(kind, item, key)`; for a map, `item`
//!   is the value type and `key` the key type (`NONE` otherwise). A list
//!   literal has the collection type the context expects (`Set`, `Map`,
//!   `GrowingArray`…); the items of a map literal are tuple nodes typed
//!   `Tuple(K, V)`. The members of sets and maps resolve to `Set#…` and
//!   `Map#…` built-ins (shared by `GrowingSet` / `GrowingMap`, told apart by
//!   the receiver's type); `Set.from` and `Map.from` calls are
//!   `Callee::Builtin` with arguments `(source, capacity)`, the type name
//!   before `.from` flagged `TYPE_EXPR` with the built collection type. A
//!   method type of a collection carries its effects (`FnSig::effects`, rooted
//!   at `PathRoot::SelfParam`, the first argument as `PathStep::IndexParam(0)`);
//!   `builtins::array::effects(kind, "[]=")` gives those of an element write.
//! - `map[key]` reads are flagged `INDEX_CHECK | CAN_FAIL` when the key is
//!   not proven present: the backend throws `KeyNotFound` (types brief D50).
//!   `map[key] = value` never fails and has no flag.
//! - `for (key, value) in map`: the loop's `TuplePattern` node and its
//!   names are typed `Tuple(K, V)`, `K` and `V`.
//! - Recursive types (types brief §3.6): inside the type of a declaration
//!   that names itself, the reference is a `TypeKind::Rec`; it always sits
//!   behind an indirection (a union member, an optional, a collection
//!   element: `TY060` otherwise), and it is the **boxed** edge of the native
//!   layout (a heap block owned by its parent; `none` is the null pointer).
//!   `TypeStore::rec_target` (or `unfold`) gives the type it stands for;
//!   `rec_info` its declaration and type arguments. Types on a cycle have the
//!   `RECURSIVE` flag: their copy and drop must be iterative. Two recursive
//!   declarations with the same unfolding are assignable both ways
//!   (coinductive), but keep distinct ids.
//! - Object literals with spreads (`{ ...defaults, port = 8080 }`): the
//!   fields copied from a spread are `FieldValue::Spread(value)` in
//!   `ObjectInfo::fields`; evaluate the spread values and the written values
//!   in source order. Type operations (`A - B`, spreads in types, `Pick`,
//!   `Omit`, `Partial`, `Required`, `KeyType`) are resolved: the types are
//!   plain object, union and masked named-union types. A spread in a `type`
//!   declaration copies the fields into its `TypeDecl::fields`, with the
//!   default value nodes of the spread type's declaration.
//! - Structural typing (advanced brief §10): a value copied into a place of
//!   another object type (a binding, a field, a collection element, a
//!   `push`/`add` argument, a return) has `coercions[value]` = the target
//!   type: copy only the target's fields (element by element for a
//!   collection, `copy_Destination`). An argument of a user function is a
//!   view: no coercion. A method call resolves to the function of the type
//!   **written** for the receiver (its annotation or the literal it was
//!   built with), so `human.describe()` and `animal.describe()` may call
//!   different functions on one shape: follow `resolution(member)`.
//! - `Type(parameter)` in a signature makes the parameter an implicit generic
//!   parameter (a `TypeKind::Param` named `Type(name)`, constrained by the
//!   written type) appended to `FnInfo::generics`; calls record its
//!   instantiation like any generic. `Type(value)` elsewhere is the value's
//!   type.
//! - A constraint may require a method (`Item: { describe: (self) => String
//!   }`): the field has `FieldFlags::METHOD` and the method's type without
//!   `self`. In the generic body, `item.describe()` resolves to that field
//!   (`Resolution::Field`); a backend monomorphizing calls the function of
//!   the actual type found by name (types brief §3.11.6).
//! - Compile-time value parameters (`rows: Integer`, `ParamInfo::value`):
//!   their binding in `instantiations` is the literal type of the value
//!   (`Matrix(Float, 2 + 2, 4)` binds `rows` to the type `4`); in the body,
//!   the parameter's name is a `SymbolKind::Static` of its declared type,
//!   whose value comes from the instantiation.
//! - The number API is `Resolution::Builtin` on the member node, recognized
//!   by its path (`builtins/numbers.rs`): methods `Integer#…` (every integer
//!   type: `toString`, `abs`, `clamp`, `bitAnd`/`bitOr`/`bitXor`/`bitNot`,
//!   `shiftLeft`/`shiftRight`, `wrapping…`/`saturating…`/`checked…`
//!   `Add`/`Sub`/`Mul`/`Pow`), `Float#…` (`Float` and `Float32`: `round`
//!   halves away from zero, `floor`, `ceil`, `truncate`, `sqrt`, `abs`,
//!   `clamp`, `isNaN`, `isFinite`, `toString`), `BigInt#…`, `Percentage#…`;
//!   their result has the receiver's type (its storage type for an integer).
//!   `x.abs()` on an integer is an arithmetic node (`arith`, overflow bits).
//!   Constants are values: `Int8.minValue`… have a literal type in their
//!   storage (the value is the type's), `Float.nan`, `Float.infinity`,
//!   `Float.maxValue`, `Float.epsilon` (and `Float32.…`) are `Float`s.
//!   `Integer.round(x)` / `floor` / `ceil` / `truncate` convert a float and
//!   throw `ArithmeticError` (NaN, infinite, out of range) unless the analyzer
//!   proved them (a literal that fits): `CONVERSION_CHECK` + `CAN_FAIL` when
//!   they can fail. A shift has `SHIFT_CHECK` + `CAN_FAIL` when its amount is
//!   not proven in `[0, width)`. `Math.max(a, b)` / `Math.min(a, b)` are calls
//!   with `Callee::Builtin`, two `Argument::Given`, the result has the shared
//!   kind (the base integer type, `interval` when narrower). `Float.parse`
//!   throws `ParseError`.
//! - `Array.from(source, capacity = n)` / `Array(T).from(…)`: a call with
//!   `Callee::Builtin` (`Array.from`) and the arguments `[source, capacity]`
//!   (`Argument::Default` without capacity); it copies the source's items
//!   into a new array of the call's type; `capacity` is a hint.
//! - Capacity (minimal representations, `design/decisions.md`): every
//!   collection's `from` is a call with the arguments `(source, capacity)`,
//!   `Argument::Default` without `capacity`; `String.from(text, capacity = n)` is `Callee::Builtin`
//!   with `[text, capacity]`. `capacity` is a property (`Array#capacity`,
//!   `Set#capacity`, `Map#capacity`, `Pool#capacity`, `Columnar#capacity`,
//!   `OrderedColumnar#capacity`, `String#capacity` in bytes; the growing
//!   collections share their counterpart's path) and `reserve(additional)`
//!   a method (`…#reserve`, `String#reserve`). `reserve` declares `mutates
//!   self` on an `Array`, a `Set`, an `OrderedColumnar` and a `String` (it
//!   may move the elements or the bytes), `mutates self.capacity`
//!   (`PathStep::Capacity`, `flow::Step::Capacity`) on the collections whose
//!   elements never move: it invalidates nothing there. JavaScript: `reserve`
//!   does nothing, `capacity` is the `length` (or `size`).
//! - Text: `characters(): Array<String>` segments graphemes; string indexing
//!   is a one-unit `String` (`STRING_CODE_UNIT`), iteration visits code points
//!   with UTF-16 positions. `CODE_POINT_COUNT` marks a direct
//!   `codePoints().length`; `UTF8_ITERATION` marks a direct `toUtf8()` call
//!   in a `for`. These operations need no intermediate string/collection.
//!   `Bytes` is a distinct fixed-length type (`TypeId::BYTES`), with the
//!   array rules for bounds, slices, references and item writes.
//! - [`Analysis::is_non_escaping`] (`non_escaping`): the `let` / `mutable`
//!   locals of blocks and functions whose value never outlives the frame of
//!   their function (never returned, thrown, stored, moved into a detached
//!   task or into a local that escapes; `check/locals.rs`): natively, a
//!   short string among them may live in a stack buffer.
//! - [`Analysis::module_constant`] (`module_constants`): the module-level
//!   `let` values whose value is a constant expression (literals, constant
//!   arithmetic, templates, lists, tuples and objects of constants, other
//!   constants and statics), with that value: fold their reads or store
//!   them once in read-only data. Their declarations and reads stay valid
//!   code (unlike [`Analysis::constant`]): the JavaScript backend keeps them.
//! - `WorkerPool(T) { count, state, maxQueueSize, timeout }` (`std.concurrency`,
//!   `TypeKind::Sync(SyncKind::WorkerPool, T)`, `T` a worker type): an
//!   [`ObjectInfo`] of those four fields, `FieldValue::None` when left out;
//!   a missing `state` (allowed when `T {}` is a value) means `T {}`, each
//!   worker starting from its own copy (and again after a `timeout`).
//!   `pool.submit(task)` (`WorkerPool#submit`): `task` is an `async`
//!   function receiving a free worker (`Sync(Worker, T)`), the call a
//!   `Task(R) throws E | WorkerTimeout`, `E` the errors of `task`; without
//!   `WorkerTimeout` when the pool is a local declared without `timeout`
//!   (`concurrency.rs`, `submit_without_timeout`); `pool.shutdown()`
//!   (`WorkerPool#shutdown`).
//!   On `native`, `bun`, `node` and `web` (`CONC010` elsewhere; `submit`
//!   is blocking only natively): see "Worker pools" below.
//! - Parameters are never copied (minimal representations): every parameter
//!   is a reference to the caller's place or temporary; the effects say
//!   which ones the callee changes (`FnSig::effects`), and a callee copies a
//!   parameter only where it stores it (a copy site, `MOVE` when it can
//!   move instead).
//! - Tuples: `TypeKind::Tuple`; a tuple value is `View::Tuple` (in a group);
//!   `t[0]` is an `Index` whose index is an integer literal (in range,
//!   checked), never `INDEX_CHECK`. Equality is element-wise.
//! - Ranges: `TypeId::RANGE` values (`a..b`, `..=`, open bounds); the fields
//!   are `Range#start`, `Range#end` (`Integer?`) and `Range#includesEnd`,
//!   readable and assignable on a `mutable` range. `for i in range` over a
//!   `Range` value (not a literal) iterates from `start` (a missing start
//!   stops the program) by one. `items[range]` / `text[range]` is a slice (an
//!   `Index` whose index has the type `Range`): the array type / `String`,
//!   `INDEX_CHECK` + `CAN_FAIL` (`IndexError`) unless proven; bounds go from
//!   `-length` to `length`, missing ones are the ends, an inverted range is
//!   empty. `x is in range` (a `Range` value) is a membership test.
//! - Destructuring ([`Analysis::pattern`]): per pattern node of a `let` /
//!   `mutable` declaration, a `for` variable or a destructured parameter.
//!   A destructured parameter is a `FnParam` whose node is the
//!   `DestructuredParameter` and whose symbol is anonymous (named by the
//!   pattern's text): bind its pattern from that parameter.
//! - Effects ([`crate::effects`]): `FnSig::effects` of a named function or
//!   method holds its `mutates` / `invalidates` paths, declared or inferred
//!   (`TypeStore::effects`, `effects::path_text`); a lambda's type carries
//!   only the effects written on it. Effects need no code: a path root
//!   `PathRoot::Param(i)` indexes `FnInfo::params` (`self` included,
//!   `PathRoot::SelfParam` for `self`). The LLVM backend may read them for
//!   attributes: a pointer parameter that is the root of no path is
//!   read-only during the call, and two parameters never alias (the alias
//!   rule, `REF013`).
//! - References: `use x = place` and `mutable use x = place` are
//!   `View::Use` nodes declaring a symbol of kind `Use` / `MutableUse` whose
//!   `decl_node` is that node; its value (flag `PLACE`, through a `try`) is
//!   the place the symbol designates. Reading or writing `x` reads or
//!   writes that place, evaluated once at the declaration (advanced brief
//!   §6.6: a JavaScript object is its own reference; a primitive place is a
//!   container and a key). `reuse x = place` (`View::Reuse`, its node
//!   resolves to the `mutable use` symbol) designates a new place from
//!   there on; `reuse x = none` an absent one.
//! - A `for` variable over a collection (`SymbolKind::LoopVariable { copy:
//!   false }`) designates the current item: an assignment to it (`slot =
//!   sum`, `score += 1`) or below it (`body.vx -= …`) writes the item in the
//!   collection (JavaScript: an index loop over a collection of primitives).
//!   The collection's length can't change during the loop (`REF012`).
//! - Requirements: `FnSig::requires` lists a function's requirements
//!   (declared, and inferred for a single-expression function), sorted by
//!   the stable hash of their key type (decision D11): one hidden
//!   parameter each, after the regular ones, in that order. Inside the
//!   body, a requirement is a symbol of kind `Requirement { index }`.
//!   [`Analysis::requirement_args`] gives, per call, what fills each one
//!   ([`RequirementArg`]): the value of a `provide` statement
//!   (`View::Provide`: an alias of a place, or a temporary evaluated once
//!   at the statement), or the caller's own requirement of that key.
//! - Closures: `FnInfo::captures` lists the locals of enclosing functions a
//!   lambda or a local `function` uses; [`Analysis::escapes`] the ones that
//!   escape (given to a method that stores them, assigned to a place,
//!   returned; not yet: a field of an object literal): those copy their
//!   captures when they are created; the others use the variables
//!   themselves (they run before their creator returns).
//! - [`crate::lower`] reads these tables for the backends: the decision
//!   list of a `when` and the names its arms bind, how an index is checked
//!   and normalized, when a stored value is copied (D15, `MOVE`), and the
//!   order in which the arguments of a call are evaluated.
//! - Iterators (types brief §5.0.6): `values()` of a collection (`Array#values`,
//!   `Set#values`, `Map#values`, `Map#keys`, `Pool#values`, `Columnar#values`,
//!   `OrderedColumnar#values`) gives a `TypeKind::Iterator(item, _)`; its
//!   methods are `Iterator#filter`, `#map`, `#find`, `#reduce`, `#every`,
//!   `#some`, `#firstValues` (`count`, default 1) and `#toArray`, lazy and
//!   element by element (callbacks receive the item only). `for x in
//!   c.values()` (no `map` in the chain) designates the elements of `c`: a
//!   write through `x` writes the element.
//! - Pools and columnars (types brief §5.5, §5.6): `Pool#…` (also for a
//!   `GrowingPool`), `Columnar#…` (also `GrowingColumnar`) and
//!   `OrderedColumnar#…`, told apart by the receiver's type. `add(value)`
//!   stores a copy (an object literal is built in place) and returns the
//!   element: a reference when bound by `use` (the `use` designates the new
//!   element); `delete(element)` / `take(element)` of a pool or a columnar
//!   take a reference into the receiver (`REF020`, alias `CL050`, otherwise); an
//!   `OrderedColumnar` is positional (`delete(index)`, `pop`, `c[i]`).
//!   Iteration order is the slot order. `==` compares as multisets (D63).
//! - Relations (advanced brief §8, `relations.md`): [`Analysis::relations`]
//!   lists the relations declared in the file, then those of the files it
//!   reads ([`Relation`]: kind, the object types and fields of both sides,
//!   the holder and target collections, of this file or another one);
//!   [`Analysis::relation_sides`] finds the sides of a value by its type
//!   (whichever file declared them), [`Analysis::relation_fields`] the sides
//!   declared by a type declaration of the file. A direct side `(T in c)?` and a reverse one-to-one
//!   or symmetric side are typed `T?`; a many-to-many direct side and the
//!   `Pool` reverse sides are `Collection(RelationPool(0), T)` (direct,
//!   writable: `RelationPool#add`/`#delete`/`#clear` link and unlink, `add`
//!   and `delete` return whether something changed) and
//!   `Collection(RelationPool(1), T)` (reverse, read-only). An object
//!   literal leaves relation fields out (`FieldValue::None`): a new element
//!   starts unlinked, and copies (`let`, `take`, another collection) have no
//!   links and empty relation fields (D18); equality and printing skip
//!   relation fields (D21). [`Analysis::relation_writes`] marks every write
//!   of a direct side (`x.f = t`, `x.f.add(t)`…): compile it into the
//!   two-sided update of §8.5 for the relation's kind. A literal given to
//!   `add` may set direct sides (and a many-to-many side with a list of
//!   references, D19): link them once the element is stored.
//!   [`Analysis::relation_unlinks`] marks every removal from a collection
//!   that relations hold or target (`delete`, `take`, `deleteWhere`,
//!   `clear`): unlink each removed element first (§8.5 `unlink`: the direct
//!   sides that pointed at it become `none` or lose it, it leaves the reverse
//!   sides of its targets, the owner fields into the collection become
//!   `none`); these writes are the implied effects of the removal (§8.6).
//!
//! # Compile-time values (advanced brief §12)
//!
//! The analysis runs compile-time code on the interpreter (`fa-interpreter`,
//! `comptime/`, `check/comptime.rs`) for the target it is parameterized by
//! (`Session::set_target`, D22). What the backends read:
//!
//! - [`Analysis::constant`] (`constants`): a node whose value is known at
//!   compile time, with that value (a [`fa_interpreter::Value`]): an `@`
//!   call (`@add(2, 4)`), the read of a `static` (and `settings.port` of
//!   one), `std.build.target`, `std.package.version`, `@readFile(…)`, `@parseJson(…)`,
//!   `@typeToString(…)`. **Check it before generating any expression
//!   node** and emit the value instead (`static foo = 12;
//!   console.log(foo)` is `console.log(12)`): the node's own code is never
//!   run (an `@` call's callee may not even be compiled). The node's type
//!   (`type_of`) says how to represent the value (an `Int64` is a bigint on
//!   JavaScript, an anonymous object keeps the value's field order). The
//!   values are plain data: `None`, `Boolean`, `Integer` (`I256`), `Float`,
//!   `Percentage`, `String`, `Array`, `Tuple`, `Object` (fields in
//!   declaration order), `Set`, `Map`, `Member` (a named union, enumeration
//!   or error member, by qualified name), `Range`; never a function. A
//!   value a backend can't write yet is its error, not a silent fallback.
//! - A `static` declaration (`View::Declaration { kind: Static }`) emits
//!   nothing: its value is in `static_values` (by symbol) and on its node.
//! - [`Analysis::comptime_branch`] (`comptime_branches`): per `@if`, the
//!   branch kept (`true`: the first, `false`: the `@else`). Only that branch
//!   is analyzed; the other has no types and must not be generated.
//! - `unrolled`: per `@for` whose items are known, the items: emit the body
//!   once per item with the loop variable (and the index) bound to it. An
//!   `@for` without an entry (a range bounded by a compile-time parameter of
//!   a generic function) is an ordinary loop.
//! - `@test` blocks ran during the analysis (`TEST003` on failure): they
//!   are not part of any output.
//! - `build_inputs`: the files and folders compile-time code read, relative
//!   to the root (a folder ends with `/`): what a build cache must hash.
//! - `reads_target`: the analysis read a static namespace of `std`, so it
//!   differs per target (`Session::depends_on_target`; `fa check` analyzes
//!   such programs for every configured target).
//!
//! # Async (`design/async.md` §2, `check/tasks.rs`)
//!
//! The analysis types `async`, `await`, `start`, `start do` and `Task`;
//! the backends generate them (steps N1 and W1: the LLVM backend,
//! `fa-codegen-llvm/src/lower/tasks.rs`; step J1: the JavaScript backend,
//! `fa-codegen-js/src/generate/tasks.rs`). A backend that doesn't yet
//! reports `CONC011` ("async code generation is coming") on `await` and
//! `start`; an `async` function that is only called blocking is a plain
//! function.
//!
//! - **Function types**: `FnSig::is_async`. An `async` function value
//!   carries both instances (`{sync, async, env}` natively, two properties
//!   on JavaScript); in synchronous mode only `{sync, env}`.
//! - [`Analysis::async_summaries`]: per function declaration and lambda
//!   (both keys for a declaration), per `start do` node, and for the top
//!   level (the `Module` node) and each test (the `test` node): its
//!   [`AsyncSummary`]: `suspends` (it may suspend when awaited, so it needs
//!   an async instance, A4), `starts` (a `start` is reachable from its
//!   body), `blocking` (the targets where its synchronous instance can
//!   exist). The summaries of a file's functions are also in its interface
//!   (`Interface::async_summaries`, by declaration node), and part of its
//!   hash. A function whose `suspends` is false has **one** instance:
//!   `await f()` of it is a plain call.
//! - [`Analysis::awaits`]: per `await` node, an [`AwaitInfo`]: what it
//!   awaits (a call, whose callee instance the backend chooses; a `Task`; a
//!   function value; a primitive), whether it may suspend, whether
//!   `Cancelled` was added to its errors (A11), and whether its operand is a
//!   task-returning expression awaited right away (`await start f()`,
//!   `await Task.all(…)`: call the async instance directly, A15).
//! - [`Analysis::starts`]: per `start` node, a [`StartInfo`]: detached or
//!   kept, the `do` block of a `start do`, the locals it captures, the
//!   values a detached task copies (moved at their last use, A12), and the
//!   scope that owns a kept task (its drop point: leaving it cancels the
//!   task and waits for it). The requirements of a started call are in
//!   `requirement_args` like any call's: a kept task borrows them.
//! - `Task(T) throws E` is `TypeKind::Task(T, E)`: move-only (`MOVE_ONLY`).
//!   `task.cancel()` is the built-in `Task#cancel`; `Task.all`, `Task.any`
//!   and `Task.settled` (calls with `Callee::Builtin` and one
//!   `Argument::Given`: the array of tasks, moved in) and `Task.yield()`
//!   are built-ins of the `Task` namespace. `Task.all` gives
//!   `Task(Array(T)) throws E`, `any` `Task(T) throws E`, `settled`
//!   `Task(Array(T | E))`. A `Task` value is the frame or the finished
//!   block of the task (`design/async.md` §3.2).
//! - **Instance selection** (mechanical, in the backend): a call node uses
//!   the async instance of its callee when all of these hold: it is
//!   awaited or started (`awaits` / `starts` on its parent), the enclosing
//!   instance is an async instance, the program is asynchronous
//!   (`Program::asynchronous`), and the callee's summary `suspends`.
//!   Otherwise it uses the synchronous instance. Instances are generated
//!   on demand from the entry, each one cached separately. A non-async
//!   function containing `start` checks the thread's blocking depth (`start`
//!   is eager in a blocking call); in synchronous mode the depth starts at 1.
//! - **Interleaving points** of an async instance: every suspending
//!   `await`, and every loop back-edge (the lead's amendment of A2: the
//!   backend decrements the thread's coop budget there, and re-queues the
//!   task when it is spent and the turn lasted more than 2 ms, like `await
//!   Task.yield()`). The analysis forgets what it knew about module-level
//!   `mutable` values at both. Synchronous instances never yield. The
//!   top level of a program and the tests (async contexts) yield at their
//!   back-edges too; the analysis forgets there only the module-level
//!   values other code may change (`check/tasks.rs`, `loop_back_edge`).
//!   A loop over a module-level value other tasks may change, and every
//!   loop inside it, keeps the thread: the analysis flags `YIELDS` only the
//!   loops whose back-edge is an interleaving point, and the backends spend
//!   the budget at those only.
//! - `Program::asynchronous`: the resolved mode (`build.asynchronous`, or
//!   the detection of A6: the entry's transitive summary `starts` or
//!   `suspends`); `Program::asynchronous_reason` says why (`fa build -v`).
//!
//! ## The I/O of the standard library (`design/async.md` §5, step S1)
//!
//! The built-ins below are calls with `Callee::Builtin` (registry paths in
//! `builtins/std_library.rs`). Those that wait are `async` primitives: a
//! call is blocking (the synchronous version, where it exists on the
//! target: `CONC010` elsewhere), or awaited (`AwaitKind::Primitive(name)`
//! with the name given here), or started (`start File.read(path)`: a task
//! of the primitive). Each backend implements both versions where the
//! table says so.
//!
//! | Path | Await name | Blocking on | Signature |
//! | --- | --- | --- | --- |
//! | `std.time.sleep` | `sleep` | native, bun, node | `(milliseconds: Integer)` |
//! | `std.time.monotonic` | (no wait) | every target | `(): Integer`, nanoseconds of a monotonic clock |
//! | `File.readText` | `File.readText` | all but web | `(path: String): String throws FileError` |
//! | `File.read` | `File.read` | all but web | `(path: String): Bytes throws FileError` |
//! | `File.writeText` | `File.writeText` | all but web | `(path: String, text: String) throws FileError` |
//! | `File.write` | `File.write` | all but web | `(path: String, bytes: Bytes) throws FileError` |
//! | `TcpListener#accept` | `TcpListener.accept` | native | `(): TcpStream throws NetError` |
//! | `TcpStream.connect` | `TcpStream.connect` | native | `(host: String, port: Integer): TcpStream throws NetError` |
//! | `TcpStream#read` | `TcpStream.read` | native | `(buffer: Array(Byte)): Integer throws NetError` |
//! | `TcpStream#write` | `TcpStream.write` | native | `(bytes: Array(Byte), count = bytes.length) throws NetError` |
//! | `TcpListener#close`, `TcpStream#close` | (no wait) | every target with sockets | `()`, consumes the socket |
//! | `TcpListener#port` | (a property) | | `Integer` |
//!
//! - **Sockets** are `TypeKind::Sync(SyncKind::TcpListener | TcpStream,
//!   NONE)`: move-only resources (`MOVE_ONLY`; `let other = stream` moves
//!   it, `close()` consumes it), closed when dropped. They don't exist on
//!   `web` and `wasm` (`AN004`, `std_library::missing_on`).
//! - **`TcpListener { host = "…", port }`** (an `objects` entry like the
//!   literals of `std.concurrency`; `host` may be omitted: `"127.0.0.1"`)
//!   listens when it is evaluated; a failure (a port taken, an unknown
//!   host) is thrown by its first `accept()`. `port = 0` takes a free
//!   port, which `listener.port` gives. Hosts are IPv4 addresses or
//!   `localhost`.
//! - **`stream.read(buffer)`** mutates its argument (an effect on the
//!   buffer's place, `EFF007` when it isn't writable; the backend passes
//!   the array itself): it fills the first elements and gives their count,
//!   0 once the other side closed the connection. **`write`** returns once
//!   every byte is written.
//! - **Errors**: `NetError { message }` (`"connect: Connection refused"`:
//!   the operation, then the system's text) and `FileError { path, message }`.
//!   The id of a built-in error is its position in `builtins::errors::ERRORS`
//!   plus one (`NetError` is the last one).
//! - Awaiting a call of these in a synchronous instance (a blocking call,
//!   or asynchronous mode off) is the blocking version.
//!
//! ## Worker pools (`design/decisions.md`)
//!
//! The pools of the minimal-representations section above, for the native
//! backend: a missing `state` is built from the `objects` entry of the
//! literal's type node (the `target` of its `TypedObject`), the object
//! `T {}` with the defaults of `T`'s fields (recorded when they are all
//! known). The task given to `submit` escapes (its captures are copies),
//! and `submit` starts a task (`starts`). It follows the rules of worker
//! code (`CONC008`: no module-level `mutable` value that isn't
//! thread-safe, through every function it calls: the program's check,
//! from `submitted_works`). Workers and pools also exist on Bun, Node and the web
//! (step J2: `worker_threads`, Web Workers), where a call of a worker is
//! awaited or started: blocking, it is `CONC010` off `native`.
//!
//! # Reactivity (advanced brief §11, `check/reactivity.rs`)
//!
//! Values stay plain: a reactive place has a side *source* (a version and
//! observers), and only the places listed here are instrumented. A file
//! without `state`, `derived` nor `watch` has empty tables.
//!
//! - Declarations: `View::Declaration { kind: Reactive }` is a `mutable`
//!   value with its own source (`ReactiveRoot::Value`);
//!   `View::Declaration { kind: Derived }` is a node computing its value
//!   lazily: every read of its symbol (a `SymbolKind::Derived`) reads the
//!   node, brought up to date (it tracks itself: derived reads are not in
//!   `reactive_reads`). Its value and the body of a `watch` are closures
//!   run later: they copy the non-reactive locals they use when declared
//!   (escaping closures, §5.11), except the values whose reactive fields
//!   they read.
//! - A `state` field: `FieldFlags::REACTIVE` on the field; its source
//!   belongs to its object (created on demand, never copied with it).
//! - [`Analysis::reactive_reads`]: per read node (the outermost place
//!   expression; for a built-in method reading its receiver as a whole, the
//!   callee), the [`ReactivePlace`] to track before the value is read. Only
//!   the reads that may run while a derived value or a `watch` block is
//!   computed are listed (function bodies always are).
//! - [`Analysis::reactive_writes`]: per assignment, compound assignment or
//!   call of a built-in method, the places to notify after the write. A
//!   flat value equal to the previous one changes nothing; a new map key
//!   also changes the size of its map.
//! - [`Analysis::reactive_args`] (D24): per call of a function of this file
//!   given a reactive place (a non-flat parameter receives the place), the
//!   place of each parameter's argument, and from a variadic parameter's
//!   index on, of each value given to it (a spread: its array's). The callee then needs an instance
//!   that receives the sources of its parameters
//!   ([`ReactiveRoot::Param`] places are instrumented in that instance
//!   only, and give no tracking in the plain one). The callee notifies the
//!   writes it makes through them: the call itself is not in
//!   `reactive_writes`. Only the places that can hold are listed: one
//!   rooted at a parameter of a function that doesn't receive is not.
//! - [`Analysis::reactive_passes`]: one edge per entry of `reactive_args`
//!   and place, from the function of the place's root parameter (`None`
//!   for a `state` value or field) to the callee (another file's too).
//! - [`Analysis::reactive_receivers`]: the functions of this file that
//!   receive sources: the least set the edges reach from `None` and from
//!   the functions other files may give sources (a `mutates` parameter, in
//!   a program with reactivity). The engines read these
//!   tables instead of deciding again: natively `receives`, in JavaScript
//!   `reactive_instance` (no instance for a variadic function yet).
//! - [`Analysis::watches`]: per `watch` node, its body, its cleanup (the
//!   lambda that is its last statement: returned by each run, it runs
//!   before the next one and when the block is destroyed) and whether it is
//!   a `Subscription` (`Subscription#stop` destroys it). A `watch` lives
//!   until the end of its block (the program, at the top level of the
//!   module), and runs once when declared.

use bitflags::bitflags;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::diagnostics::Diagnostic;
use crate::ids::{
	BuiltinId, DeclKey, FileId, IntervalId, ListId, ModuleId, NodeId, ParamId, ScopeId, SigId, Sym,
	SymbolId, TypeId,
};
use crate::intern::Interner;
use crate::symbols::{Resolution, Symbol, SymbolTable};
use crate::types::{ComputeType, FieldFlags, Interval};

bitflags! {
	/// Per-node facts for the backends (design §2.6).
	#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug, Default)]
	pub struct NodeFlags: u32 {
		/// The node may exceed the native compute type (values brief §6.7).
		const OVERFLOW_NATIVE = 1 << 0;
		/// A number-represented node may exceed ±(2^53 − 1).
		const OVERFLOW_JS = 1 << 1;
		/// The root value must be range-checked against its sink type.
		const SINK_CHECK = 1 << 2;
		/// The divisor is not proven non-zero: `DivisionByZero` path.
		const DIVISOR_CHECK = 1 << 3;
		/// The index or slice is not proven: `IndexError` path.
		const INDEX_CHECK = 1 << 4;
		/// The conversion is not proven to fit: `ArithmeticError` path.
		const CONVERSION_CHECK = 1 << 5;
		/// The exponent is not proven non-negative.
		const EXPONENT_CHECK = 1 << 6;
		/// The shift amount is not proven in `[0, width)`.
		const SHIFT_CHECK = 1 << 7;
		/// `INT_MIN // -1` and `INT_MIN %% -1` guards are needed (values brief D-49).
		const MIN_DIV_GUARD = 1 << 8;
		/// A payload access without re-testing the tag. A narrowed name in a
		/// place position (the receiver of a method, the root of a field or
		/// item place, a compound assignment, a `mutates` argument, a `use`)
		/// designates the payload inside the optional's or union's own slot,
		/// never a copy: writes through it change the original. A name
		/// assigned as a whole is not `NARROWED` (it has its declared type).
		const NARROWED = 1 << 9;
		/// Unreachable code.
		const UNREACHABLE = 1 << 10;
		/// A type expression: its type is the type it denotes.
		const TYPE_EXPR = 1 << 11;
		/// A constant folded by the analyzer.
		const CONST_FOLDED = 1 << 12;
		/// A place (assignment target, `use`, effect argument).
		const PLACE = 1 << 13;
		/// The read of a local (a name) is its last use, in a copy position
		/// (the value of a `let`/`mutable` or an assignment, a returned
		/// value, an item given to `push`/`add`): the value can be moved
		/// instead of copied (native: no copy and no drop of the source;
		/// JavaScript: no copy, D15). Only for values that a copy would
		/// duplicate (objects, collections, strings, unions holding them).
		#[deprecated(note = "raw contract: read through fa_analyzer::lower, design/resolved-forms.md")]
		const MOVE = 1 << 14;
		/// The expression can fail with an error.
		const CAN_FAIL = 1 << 15;
		/// The explicit generic arguments of a generic function, `sum(Float)`
		/// in `sum<Float>([1, 2])` (D18): an application, not a call. The
		/// applications of types are `TYPE_EXPR`.
		const GENERIC_APPLICATION = 1 << 16;
		/// A call of a function of the program given a callback that throws
		/// for a parameter the function only calls (decision "Callbacks that
		/// throw, in user functions"): the call throws the callback's errors.
		/// JavaScript: the exception goes through. Natively: an instance of
		/// the callee per error set (not implemented yet: unsupported).
		const PASSES_ERRORS = 1 << 17;
		/// A call of a parameter declared without `throws` that its function
		/// only calls. Additional errors supplied by its caller propagate past
		/// this function's catches (callbacks.rs).
		const CALLBACK_CALL = 1 << 18;
		/// A string index yields exactly one UTF-16 unit. Backends can compare
		/// it with a literal (including a `when` pattern) without building a string.
		const STRING_CODE_UNIT = 1 << 19;
		/// The `length` access of a direct `String#codePoints` call; count
		/// code points in its receiver without allocating the array.
		/// A flattened longer access carries the bit on its `length` member.
		const CODE_POINT_COUNT = 1 << 20;
		/// A direct `String#toUtf8` call used only as a `for` iterable;
		/// use the target's direct encoding loop (a native cursor, or one
		/// bulk encoding followed by indexed iteration on JavaScript).
		const UTF8_ITERATION = 1 << 21;
		/// An inline append needs its capacity guard.
		const CAPACITY_CHECK = 1 << 22;
		/// A copyable owned local whose own native storage is dead after this
		/// read (no borrowing later reader and no later control-flow read; an
		/// escaping `View::Lambda` that captured it already copied its own
		/// environment). Backends with independent per-binding storage (LLVM)
		/// may move it even when JavaScript shares the backing object.
		#[deprecated(note = "raw contract: read through fa_analyzer::lower, design/resolved-forms.md")]
		const STORAGE_MOVE = 1 << 23;
		/// A loop whose back-edge is an interleaving point: the engines spend
		/// the coop budget there (A2), and nowhere else.
		const YIELDS = 1 << 24;
		/// A `for` loop whose body may replace an element it iterates, by its
		/// index, through another reference or a call (`values[index] = …`):
		/// the loop variable reads the element itself, never a copy.
		const REPLACES_ELEMENTS = 1 << 25;
		/// A move-only result entering owning storage, including a fresh
		/// result without a place in `moved_reads`.
		const CONSUMED = 1 << 26;
		/// Copy only the selected data. The resource remains whole for destroy.
		const RESOURCE_PROJECTION = 1 << 27;
		/// The caller owns the selected record until the call returns.
		const ARGUMENT_OWNER = 1 << 28;
	}
}

impl NodeFlags {
	/// The flags a `-- no-check` annotation forbids: every runtime check.
	pub const CHECKS: NodeFlags = NodeFlags::OVERFLOW_NATIVE
		.union(NodeFlags::OVERFLOW_JS)
		.union(NodeFlags::SINK_CHECK)
		.union(NodeFlags::DIVISOR_CHECK)
		.union(NodeFlags::INDEX_CHECK)
		.union(NodeFlags::CONVERSION_CHECK)
		.union(NodeFlags::EXPONENT_CHECK)
		.union(NodeFlags::SHIFT_CHECK)
		.union(NodeFlags::CAPACITY_CHECK);
}

/// The analysis of one file.
#[derive(Clone)]
pub struct Analysis {
	/// The analyzed file.
	pub file: FileId,
	/// The type of every node (`UNSET` for nodes without one).
	pub types: Vec<TypeId>,
	/// What every name or member node refers to (`Unresolved` for other nodes).
	pub resolutions: Vec<Resolution>,
	/// The flags of every node.
	pub flags: Vec<NodeFlags>,
	/// The symbols and the scope arena of the file.
	pub symbols: SymbolTable,
	/// Parse diagnostics first, then the analysis' own, sorted by span.
	pub diagnostics: Vec<Diagnostic>,

	// ── sparse tables (design §2.6): only the nodes of a minority class ──
	/// Every integer arithmetic node (`+ - * // %% **`, unary `-`, compound
	/// assignment) and every range-checked sink: its interval (an id into
	/// `interval_values`) and compute type. Read it with [`Analysis::arith`].
	pub arith: FxHashMap<NodeId, ArithEntry>,
	/// The implicit conversion of a value at its sink, by value node: the
	/// target type of a union injection, `Integer` ↔ `Int64`, `Float32` →
	/// `Float`, and of a `SINK_CHECK` range check.
	pub coercions: FxHashMap<NodeId, TypeId>,
	/// The item of an anonymous union a value that isn't a union is stored
	/// as, by value node: the item it is, else the only item it fits.
	pub union_members: FxHashMap<NodeId, TypeId>,
	/// The nodes whose value is another node's, copied to their own type:
	/// `pick(value, { foo })`, `omit(value, { foo })` (the backends copy the
	/// value's fields that the node's type has).
	pub forwards: FxHashMap<NodeId, NodeId>,
	/// Reachable break values of each loop expression, targeting that loop.
	#[deprecated(note = "raw contract: read through fa_analyzer::lower, design/resolved-forms.md")]
	pub loop_results: FxHashMap<NodeId, Vec<NodeId>>,
	/// The module-level values of other files this file reads that may be
	/// assigned later (`export mutable`): places that may change.
	pub mutable_imports: FxHashSet<DeclKey>,
	pub reference_layouts: FxHashMap<NodeId, ReferenceLayout>,
	pub reference_origins: FxHashMap<NodeId, Vec<ReferenceOrigin>>,
	pub reference_sensitive: FxHashMap<NodeId, Vec<ParamId>>,
	/// The compositions (`f then g`, a slice of a known chain): their steps,
	/// in order, flat (a step is a node of this file evaluating to a
	/// function). A `function` declared with one is a known chain.
	pub compositions: FxHashMap<NodeId, Vec<NodeId>>,
	/// Integer nodes whose flow fact is narrower than their type (hover,
	/// proofs): an id into `interval_values`. Read it with [`Analysis::interval`].
	pub intervals: FxHashMap<NodeId, IntervalId>,
	/// The intervals of `arith` and `intervals`, interned (most nodes share
	/// a few intervals: 4 bytes per node instead of 64).
	pub interval_values: Interner<Interval>,
	/// The type arguments of a generic call, typed literal or generic function value (M2).
	pub instantiations: FxHashMap<NodeId, ListId>,
	/// The methods selected by a generic application: structural type ids
	/// alone cannot distinguish declarations with equal data fields.
	pub instantiated_methods: FxHashMap<NodeId, Vec<GenericMethod>>,
	/// Written type declarations bound to generic parameters, in the same
	/// positions as `instantiations` (also used for an inferred return type).
	pub instantiation_origins: FxHashMap<NodeId, Vec<(u16, WrittenType)>>,
	/// The declaration written for an expression, independent of its
	/// structural data type (ordinary method dispatch and generic inference).
	pub written_types: FxHashMap<NodeId, WrittenType>,
	/// Every function declaration and lambda node (both keys for a
	/// declaration whose value is a lambda).
	pub functions: FxHashMap<NodeId, FnInfo>,
	/// The function of each parameter (`self` included): read by
	/// [`Analysis::param_function`].
	pub param_functions: FxHashMap<SymbolId, NodeId>,
	/// Generic type owning a method/associated function, separate from its own binders.
	pub function_owners: FxHashMap<NodeId, NodeId>,
	/// Written owner applications at accesses of methods/associated functions.
	pub method_instantiations: FxHashMap<NodeId, WrittenType>,
	/// Every call node: its callee and its arguments in parameter order.
	pub calls: FxHashMap<NodeId, CallInfo>,
	/// Receiver types on the present path of an optional chain, keyed by member.
	pub optional_receivers: FxHashMap<NodeId, TypeId>,
	/// Present-path results before the chain adds absence (including nullable results).
	pub optional_results: FxHashMap<NodeId, TypeId>,
	/// Throwing callbacks given to a non-storing user function: each given
	/// argument node and the function parameter's type widened with its
	/// callback errors. Native instances use precisely these signatures.
	pub callback_types: FxHashMap<NodeId, Vec<(NodeId, TypeId)>>,
	/// Per call of a function with requirements: what provides each one, in
	/// the order of the callee's `FnSig::requires` (sorted by the stable
	/// hash of their keys, decision D11): the hidden arguments, after the
	/// regular ones.
	pub requirement_args: FxHashMap<NodeId, Vec<RequirementArg>>,
	/// Result paths of a conditional object provider. Each branch lends a
	/// view and the providing block owns its original result.
	pub provider_views: FxHashMap<NodeId, Vec<NodeId>>,
	/// The closures that escape (lambda nodes; for a local `function`, its
	/// lambda): stored in a collection, returned. They copy the values they
	/// capture (`FnInfo::captures`) when created; the others see the
	/// captured variables themselves (advanced brief §5.11, D3).
	pub escapes: rustc_hash::FxHashSet<NodeId>,
	/// Per lambda without written effects: the effects it infers (its
	/// parameters' and module-level paths), which its type doesn't carry,
	/// and those its expected function type declares: a stored lambda's
	/// must cover them (`check/effects.rs`).
	pub lambda_effects: FxHashMap<NodeId, (crate::ids::EffectSetId, crate::ids::EffectSetId)>,
	/// The parameters of the file's functions the task a function returns
	/// borrows (`check/tasks/borrows.rs`; those other files call: also
	/// `Parameter::borrowed`). Only `Reads` and `Modifies` are recorded.
	pub result_borrows: FxHashMap<SymbolId, crate::modules::ResultBorrow>,
	/// The `let` and `mutable` locals of blocks and functions whose value
	/// never outlives the function's frame ([`Analysis::is_non_escaping`]).
	pub non_escaping: rustc_hash::FxHashSet<SymbolId>,
	/// Every `type` declaration node: its type, fields in declaration order,
	/// functions.
	pub type_decls: FxHashMap<NodeId, TypeDecl>,
	/// Every object literal node (typed or not, and named-union members built
	/// with braces): its type and its fields in declaration order.
	pub objects: FxHashMap<NodeId, ObjectInfo>,
	/// The default values of the fields of types declared in other files,
	/// which their files evaluated at compile time ([`FieldValue::Constant`]).
	pub field_constants: Vec<fa_interpreter::Value>,
	/// The default values of the fields of the object types `Json.parse`
	/// reads that are declared in other files: their constants
	/// ([`Analysis::field_constants`]), by type and field name.
	pub json_defaults: FxHashMap<(TypeId, crate::ids::Sym), u32>,
	/// The fields of the object types written as the data of a member of a
	/// named union of this file (`Circle = { radius: Float }`), in the
	/// order they are written, and of the types `Pick`/`Omit` build, in
	/// their subject's order: their declaration order (JSON, printing).
	pub inline_field_orders: FxHashMap<TypeId, Vec<crate::ids::Sym>>,
	/// The reads that move a move-only value out of its place (a local, a
	/// parameter, a field of one: `holder.task` returned or passed): the
	/// place gives the value up (a zero, which its drop skips).
	pub moved_reads: rustc_hash::FxHashSet<NodeId>,
	/// The local bindings whose JavaScript runtime object may be shared with
	/// another binding or closure (`Transfer::Share`, escaping closure
	/// capture, `when ... as`, or thrown value): never moved on JavaScript
	/// (`copies::is_shared`).
	pub shared_bindings: rustc_hash::FxHashSet<SymbolId>,
	/// Every destructuring pattern node (`ObjectPattern`, `ArrayPattern`,
	/// `TuplePattern`) of a declaration, a `for` or a parameter: what each
	/// element reads and binds ([`PatternInfo`]).
	pub patterns: FxHashMap<NodeId, PatternInfo>,
	/// The relations declared in the file (advanced brief §8), then the
	/// relations of the other files whose types it may see (declared by the
	/// files it reads, directly or not: relations across files), indexed by
	/// the `u32` of the tables below.
	pub relations: Vec<Relation>,
	/// The relation sides declared in the file: by (type declaration node,
	/// field name), the relation and the side.
	pub relation_fields: FxHashMap<(NodeId, Sym), (u32, RelationSide)>,
	/// Every relation side of [`Analysis::relations`]: by (object type,
	/// field name), the relation and the side. The backends find the sides
	/// of a value by its type, whichever file declared it.
	pub relation_sides: FxHashMap<(TypeId, Sym), (u32, RelationSide)>,
	/// Every write of a direct side (an assignment `x.f = t`, a call
	/// `x.f.add(t)` / `delete(t)` / `clear()` of a many-to-many side, a
	/// literal given to `add` that sets direct sides): the relation(s).
	pub relation_writes: FxHashMap<NodeId, Vec<u32>>,
	/// Every removal from a collection that relations hold or target (calls
	/// of `delete`, `take`, `deleteWhere`, `clear`): the relations whose
	/// links the removed elements leave.
	pub relation_unlinks: FxHashMap<NodeId, Vec<u32>>,

	// ── compile-time evaluation (advanced brief §12, `comptime/`) ──
	/// The nodes whose value is known at compile time, with that value: an
	/// `@` call, the read of a `static`, `std.build.target`, a `static` declaration.
	/// A backend emits the value instead of the node ([`Analysis::constant`]).
	pub constants: FxHashMap<NodeId, fa_interpreter::Value>,
	/// The value of each `static` of the file.
	pub static_values: FxHashMap<SymbolId, fa_interpreter::Value>,
	/// The module-level `let` values (and `export =` values) whose value is
	/// a constant expression, with that value ([`Analysis::module_constant`]).
	pub module_constants: FxHashMap<SymbolId, fa_interpreter::Value>,
	/// Per `@if` node, the branch kept: `true` for the first, `false` for
	/// the `@else` (absent when there is none). The other one is parsed but
	/// not analyzed (D22): its nodes have no type.
	pub comptime_branches: FxHashMap<NodeId, bool>,
	/// Per `@for` node whose items are known, the items: the body is
	/// emitted once per item, the loop variable bound to it.
	pub unrolled: FxHashMap<NodeId, Vec<fa_interpreter::Value>>,
	/// Per `@for` whose body reads its variable at compile time (an `@if`
	/// or an `@` call on it), analyzed once per item: the kept branches and
	/// the compile-time values of its body for each item, in item order.
	/// While emitting an item, a backend reads them before
	/// `comptime_branches` and `constants`.
	pub unrolled_items: FxHashMap<NodeId, Vec<ItemResults>>,
	/// While the walk analyzes an item of such an `@for`: the value of its
	/// variable, by the variable's declaration node (compile-time code reads it).
	pub comptime_locals: FxHashMap<NodeId, fa_interpreter::Value>,
	/// The files and folders compile-time code read (`@readFile`,
	/// `@readDirectory`), relative to the root: inputs of the build.
	pub build_inputs: Vec<String>,
	/// The analysis read a static namespace of `std`: it depends on the
	/// target (D22).
	pub reads_target: bool,
	/// The bodies of the work given to `WorkerPool.submit` (a lambda, or
	/// the name of a function): what they use is published for the
	/// program's worker rule (`CONC008`, `Interface::worker_work`).
	pub submitted_works: Vec<NodeId>,
	/// The calls of an operation of a parallel view
	/// (`numbers.parallel().map(f)`), with its name: `map`, `filter`,
	/// `reduce`, `some`, `every` or `sum` (native: `lower/parallel.rs`).
	pub parallel_operations: FxHashMap<NodeId, &'static str>,

	// ── key sets (`check/fields.rs`) ──
	/// The compile-time value parameters holding a key set (`keys:
	/// DeepKeys<Value>`), with the type parameter whose keys they hold. Their binding in `instantiations` is the tuple
	/// type of the key set's `Fields` type and the integer literal of its
	/// bits; their only use is the iterable of an `@for` (`key_loops`). In
	/// JavaScript, the hidden parameter is the array of the dotted paths of
	/// its keys.
	pub key_set_params: FxHashMap<ParamId, ParamId>,
	/// The `@for` loops over a key set (a `static` one, or a key-set value
	/// parameter): the variable is the dotted path of a key
	/// (`"nested.foo"`), a `String`.
	pub key_loops: rustc_hash::FxHashSet<NodeId>,
	/// The reads of the field at a key (`value[key]`, the variable of a key
	/// loop as the index): the target's field at the key's path.
	pub key_reads: rustc_hash::FxHashSet<NodeId>,
	/// Per key loop, its body analyzed once per key (the spec's unrolling):
	/// one entry for a `static` key set, one per application for a key-set
	/// parameter (in the order of `key_set_instances`). A backend lowers the
	/// body for key `k` with `analyses[k]` (the whole file's analysis with
	/// the body checked for that key) instead of this one.
	pub key_loop_bodies: FxHashMap<NodeId, Vec<KeyLoopInstance>>,
	/// Per key-set parameter, its applications in this file: the type
	/// argument of its subject and its binding (`Tuple(Fields type, bits)`).
	/// On JavaScript the hidden parameter is the index of the application.
	pub key_set_instances: FxHashMap<ParamId, Vec<(TypeId, TypeId)>>,
	/// This analysis includes key-loop applications from another file.
	/// An incremental edit can remove the last one, requiring a fresh body.
	pub(crate) foreign_key_sets: bool,
	/// The patterns of `when` arms that are values of a `Fields` subject
	/// (`Permissions { read }`, `Permissions.read`, `{}`): the arm matches
	/// a set equal to the pattern's bits (`Analysis::constants`).
	pub fields_patterns: rustc_hash::FxHashSet<NodeId>,
	/// The hidden generic parameters a generic function's signature or body
	/// derives from its own parameters: `Pick<Entity, keys>` and
	/// `pick(entity, keys)` over a type parameter and a key-set parameter
	/// (gn-22, gn-23). Each call binds it to the picked (or omitted) type of
	/// its arguments, like the other parameters of its instantiation.
	pub derived_params: FxHashMap<crate::ids::ParamId, DerivedParam>,

	// ── reactivity (advanced brief §11, `check/reactivity.rs`) ──
	/// Every read of a reactive place that may run while a `derived` value
	/// or a `watch` block is computed: the source to track, by the node of
	/// the read (the outermost place expression: `numbers.length`, not
	/// `numbers`).
	pub reactive_reads: FxHashMap<NodeId, ReactivePlace>,
	/// Every write of a reactive place: the sources to notify after it, by
	/// the assignment, compound assignment or call node.
	pub reactive_writes: FxHashMap<NodeId, Vec<ReactivePlace>>,
	/// Per call of a function of this file that may receive a reactive
	/// place: per parameter (`FnInfo::params` order, `self` included), the
	/// reactive place its argument designates, then one per value given to
	/// a variadic parameter (D24).
	pub reactive_args: FxHashMap<NodeId, Vec<Option<ReactivePlace>>>,
	/// Per reference to an element that roots a place of `reactive_writes`
	/// or `reactive_args` ([`ReactiveRoot::Element`]): the place of its
	/// collection (a loop variable's: the round's index is its key).
	pub reactive_elements: FxHashMap<SymbolId, ReactivePlace>,
	/// The edges of the calls of `reactive_args` (D24): per entry and
	/// place, the function of its root parameter (`None` for a `state`
	/// value or field), the callee's module and declaration.
	pub reactive_passes: Vec<(Option<NodeId>, ModuleId, NodeId)>,
	/// The functions of this file that receive sources (D24).
	pub reactive_receivers: FxHashSet<NodeId>,
	/// The relation writes and removals (`relation_writes`,
	/// `relation_unlinks`) whose sides are reactive (the elements are below
	/// a reactive place, or reached through a parameter): the two-sided
	/// update also notifies the sides it changes on the other elements
	/// (the previous and new targets, the holders that lose their target),
	/// each a source of its object like a `state` field.
	pub relation_notifies: rustc_hash::FxHashSet<NodeId>,
	/// Every `watch` node: its cleanup and whether its value is kept.
	pub watches: FxHashMap<NodeId, WatchInfo>,
	/// The `@extern` functions of the file (foreign code): the C symbol of
	/// each `function name: Type = @extern("symbol")` node.
	pub externs: FxHashMap<NodeId, String>,
	/// The calls of `@extern` functions (of this file or another): the
	/// declaration called. Its `CallInfo` has `Callee::Value` and positional
	/// arguments.
	pub extern_calls: FxHashMap<NodeId, ExternCall>,
	/// The arguments converted for C at a call (foreign code, advanced
	/// brief §13.3), by value node. An argument absent here is passed as is.
	pub foreign_args: FxHashMap<NodeId, ForeignArg>,

	// ── async (`design/async.md` §2.2, `check/tasks.rs`) ──
	/// Per function declaration, lambda, `start do`, test and top level
	/// (`Module` node): its summary.
	pub async_summaries: FxHashMap<NodeId, AsyncSummary>,
	/// Per `await` node: what it awaits.
	pub awaits: FxHashMap<NodeId, AwaitInfo>,
	/// Per `start` node: the task it creates.
	pub starts: FxHashMap<NodeId, StartInfo>,
}

bitflags! {
	/// A set of targets (`design/async.md` §2.1): where the synchronous
	/// instance of a function can exist.
	#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug, Default)]
	pub struct TargetSet: u8 {
		/// `web`
		const WEB = 1 << 0;
		/// `bun`
		const BUN = 1 << 1;
		/// `node`
		const NODE = 1 << 2;
		/// `native` (and `native-freestanding`)
		const NATIVE = 1 << 3;
		/// `wasm`
		const WASM = 1 << 4;
	}
}

impl TargetSet {
	/// The target named `name` (`"web"`, `"native"`…); empty for an unknown name.
	pub fn named(name: &str) -> TargetSet {
		match name {
			"web" => TargetSet::WEB,
			"bun" => TargetSet::BUN,
			"node" => TargetSet::NODE,
			"native" | "native-freestanding" => TargetSet::NATIVE,
			"wasm" => TargetSet::WASM,
			_ => TargetSet::empty(),
		}
	}

	/// The names of the targets of the set, in a fixed order.
	pub fn names(self) -> Vec<&'static str> {
		[
			(TargetSet::NATIVE, "native"),
			(TargetSet::WASM, "wasm"),
			(TargetSet::WEB, "web"),
			(TargetSet::BUN, "bun"),
			(TargetSet::NODE, "node"),
		]
		.into_iter()
		.filter(|(target, _)| self.contains(*target))
		.map(|(_, name)| name)
		.collect()
	}
}

/// A generic parameter derived from others (`Analysis::derived_params`):
/// `Pick<subject, keys>` (`pick` false: `Omit`).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct DerivedParam {
	/// The type parameter whose fields are picked.
	pub subject: crate::ids::ParamId,
	/// The key-set parameter listing them.
	pub keys: crate::ids::ParamId,
	/// `Pick` (else `Omit`).
	pub pick: bool,
	/// Where the keys are named, for messages.
	pub node: NodeId,
}

/// The async summary of a function (`design/async.md` §2.1): transitive
/// through its callees, recursive cycles settled at the end of the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AsyncSummary {
	/// It may suspend when awaited (A4): declared `async`, and it awaits
	/// something that may suspend. False for a function that isn't `async`.
	pub suspends: bool,
	/// A `start` (or `start do`) is reachable from its body.
	pub starts: bool,
	/// Hidden parameter positions a task in the result may still use.
	pub result_requirements: Box<[usize]>,
	/// The targets where its synchronous instance can exist.
	pub blocking: TargetSet,
	/// Methods actually called through generic constraints. Their blocking
	/// restrictions are substituted at each application, not at declaration.
	pub methods: Vec<AsyncMethod>,
	/// Why targets are missing from `blocking`: the targets removed, and
	/// the call chain down to the primitive (`load → lock (…)`). Not part
	/// of the interface hash.
	pub blocked_by: Vec<(TargetSet, String)>,
	/// Why `suspends` or `starts` holds (`awaits Mutex.lock`), for `fa
	/// build -v`. Not part of the interface hash.
	pub reason: Option<String>,
}

impl Default for AsyncSummary {
	fn default() -> Self {
		Self {
			suspends: false,
			starts: false,
			result_requirements: Box::default(),
			blocking: TargetSet::all(),
			methods: Vec::new(),
			blocked_by: Vec::new(),
			reason: None,
		}
	}
}

impl AsyncSummary {
	/// Merge the synchronous-entry requirements, retaining conditional methods.
	pub(crate) fn merge_blocking(&mut self, dep: &Self, name: &str) {
		for method in &dep.methods {
			if !self.methods.contains(method) {
				self.methods.push(*method);
			}
		}
		self.methods.sort_unstable();
		let removed = self.blocking - dep.blocking;
		if removed.is_empty() {
			return;
		}
		self.blocking -= removed;
		for (targets, chain) in &dep.blocked_by {
			let lost = *targets & removed;
			if !lost.is_empty() {
				self.blocked_by.push((lost, format!("{name} → {chain}")));
			}
		}
		let explained = dep
			.blocked_by
			.iter()
			.fold(TargetSet::empty(), |all, (targets, _)| all | *targets);
		let unexplained = removed - explained;
		if !unexplained.is_empty() {
			self.blocked_by.push((unexplained, name.to_string()));
		}
	}

	pub(crate) fn merged(&self, merger: &mut crate::types::merge::Merger<'_>) -> Self {
		Self {
			methods: self
				.methods
				.iter()
				.map(|method| AsyncMethod {
					owner: merger.decl_key(method.owner),
					parameter: method.parameter,
					name: merger.sym(method.name),
				})
				.collect(),
			..self.clone()
		}
	}

	/// The chain that makes a blocking call impossible on `target`.
	pub fn chain(&self, target: TargetSet) -> Option<&str> {
		self.blocked_by
			.iter()
			.find(|(targets, _)| targets.intersects(target))
			.map(|(_, chain)| chain.as_str())
	}
}

/// A method requirement uses declaration identity rather than a structural
/// type, so equal layouts and renamed generic parameters cannot mix owners.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct AsyncMethod {
	pub owner: crate::ids::DeclKey,
	pub parameter: u16,
	pub name: crate::ids::Sym,
}

impl AsyncMethod {
	pub(crate) fn new(
		types: &crate::types::TypeStore,
		param: ParamId,
		name: crate::ids::Sym,
	) -> Self {
		let info = types.param(param);
		Self {
			owner: info.owner,
			parameter: info.index,
			name,
		}
	}
}

/// What an `await` awaits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AwaitKind {
	/// A call of an `async` function declaration (the operand): the backend
	/// chooses the callee's instance (the selection rule).
	Call,
	/// A `Task` value (the operand), consumed by the `await`.
	Task,
	/// A call through a value of an `async` function type.
	FunctionValue,
	/// A call of a primitive that waits, by name: `Mutex#lock`,
	/// `Channel#send`, `Channel#receive`, `Task.yield`, `sleep`, `worker`
	/// (a method of a worker).
	Primitive(&'static str),
}

/// An `await` node (`design/async.md` §2.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AwaitInfo {
	/// What it awaits.
	pub kind: AwaitKind,
	/// Whether it may suspend (A4): false for a call of an `async`
	/// function that can't suspend (a plain call).
	pub suspends: bool,
	/// `Cancelled` was added to its errors (A11).
	pub cancelled: bool,
	/// The operand is a task-returning expression awaited right away
	/// (`await start f()`, `await Task.all(…)`): a direct call of the async
	/// instance, without a queue round-trip (A15).
	pub immediate_task: bool,
}

/// A `start` node (`design/async.md` §2.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartInfo {
	/// A `start` whose task is not kept (a statement): it runs to its end,
	/// and the program waits for it before exiting.
	pub detached: bool,
	/// The `do` block of a `start do`; `None` for a started call (the operand).
	pub block: Option<NodeId>,
	/// The locals a `start do` uses: copied when it is detached, borrowed
	/// until the task ends otherwise.
	pub captures: Vec<SymbolId>,
	/// For a detached task: the argument values and the captured locals it
	/// copies (a name node, or the capture's declaration node), each with
	/// whether it is moved instead (its last use, A12).
	pub copies: Vec<(NodeId, bool)>,
	/// The scope whose end drops a kept task (cancels it and waits for it).
	pub scope: Option<ScopeId>,
}

/// A call of an `@extern` function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternCall {
	/// The file of the declaration.
	pub file: FileId,
	/// The `function` node.
	pub decl: NodeId,
	/// The C symbol.
	pub symbol: String,
}

/// How a Fa value is given to a C parameter (advanced brief §13.3).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ForeignArg {
	/// An `Array(T)` for a `Pointer(T)`: a pointer to its first item, valid
	/// for the call. Written back when the parameter is `mutates`.
	Array { mutated: bool },
	/// A `T` for a `Pointer(T)`: its address. A `mutates` parameter receives
	/// the address of the `mutable` place itself; otherwise the address of
	/// a copy.
	Address { mutated: bool },
	/// A `String` for a `CString`: a zero-terminated copy, for the call.
	CString,
	/// A `function` known at compile time, capturing nothing, for a function
	/// pointer parameter: the C function pointer of its declaration.
	Callback,
}

/// A reactive place, as the backends instrument it (advanced brief §11.6):
/// the source of a root, and the path below it. A read tracks the source
/// at the end of the path (a child source created on demand), a write
/// notifies it (which changes the sources below it and the whole values
/// above it: the length is a child that only `Length`/`Size` steps reach).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReactivePlace {
	/// Where the source is.
	pub root: ReactiveRoot,
	/// The steps from the root's source, each with what computes it.
	pub steps: Vec<ReactiveStep>,
}

/// The root source of a [`ReactivePlace`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ReactiveRoot {
	/// A `state` value (local or module-level): its own source
	/// (`count$s` in JavaScript).
	Value(SymbolId),
	/// A parameter of a non-flat type (or `self`): reactive only in the
	/// instances of its function that receive a reactive place for it, with
	/// its source as a hidden argument (D24). The symbol is the parameter's.
	Param(SymbolId),
	/// A reference to an element (a `for` variable): its source, held
	/// beside it as a parameter's is, is the child of its collection's
	/// (`Analysis::reactive_elements`) at the round's index.
	Element(SymbolId),
	/// A `state` field: the field at index `member` of the members of the
	/// `Access` node `access`; the object is the access's target with the
	/// members before it (evaluate the target once). Its source belongs to
	/// the object (created on demand, never copied with it).
	Field {
		/// The `Access` node (for a method call, the callee).
		access: NodeId,
		/// The index of the reactive field in its members.
		member: u16,
	},
}

/// A step of a [`ReactivePlace`] below its root.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ReactiveStep {
	/// A field.
	Field(Sym),
	/// A map entry (or a character of a string): the key node (evaluate it
	/// once, for both the access and the source).
	Index(NodeId),
	/// An element of a collection with positions, as `Index`: a negative
	/// position designates the collection's end, which every element is.
	Position(NodeId),
	/// The entry of a key a `getOrInsert` may have created: notified only if
	/// something read it (the key node, evaluated as for `Index`).
	Item(NodeId),
	/// The element a `push` (an `add`) created: the last one after the call
	/// whose callee is the access `NodeId` (`names.push`).
	Last(NodeId),
	/// `.length` of an array or a string.
	Length,
	/// `.size` of a set, a map or a pool.
	Size,
}

/// A `watch` block (advanced brief §11.3).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct WatchInfo {
	/// The body (a `Block`).
	pub body: NodeId,
	/// The cleanup: the lambda that is the last statement of the body.
	pub cleanup: Option<NodeId>,
	/// The value is used (`let subscription = watch { … }`): a
	/// `Subscription` that `stop()` disposes. Otherwise the block lives to
	/// the end of its scope (the program, at the top level).
	pub subscription: bool,
}

/// The compile-time results of the body of an `@for` for one of its items
/// ([`Analysis::unrolled_items`]).
#[derive(Clone, Debug, Default)]
pub struct ItemResults {
	/// The branch kept by each `@if` of the body.
	pub branches: FxHashMap<NodeId, bool>,
	/// The value of each `@` call of the body.
	pub constants: FxHashMap<NodeId, fa_interpreter::Value>,
}

/// The body of an `@for` over a key set, analyzed for each key
/// ([`Analysis::key_loop_bodies`]).
#[derive(Clone)]
pub struct KeyLoopInstance {
	/// The type parameter whose keys the key set holds (`None` for a
	/// `static` key set).
	pub param: Option<ParamId>,
	/// The type argument of the key set's subject (`UNSET` for a `static`
	/// key set).
	pub subject: TypeId,
	/// The binding of the key-set parameter (`UNSET` for a `static` key set).
	pub key_set: TypeId,
	/// The keys, as dotted paths, in order.
	pub keys: Vec<String>,
	/// The analysis of the file with the body checked for each key.
	pub analyses: Vec<std::sync::Arc<Analysis>>,
}

/// A relation (advanced brief §8.2): a direct side `direct` on the elements
/// of the holder collection, pointing into the target collection, mirrored
/// by the reverse side `reverse` on the elements of the target collection.
#[derive(Clone, Debug, PartialEq)]
pub struct Relation {
	/// What a write does (§8.5).
	pub kind: RelationKind,
	/// The object type whose elements carry the direct side.
	pub holder_type: TypeId,
	/// The direct side (`bestFriend`, `friends`, `spouse`, an owner field).
	pub direct: Sym,
	/// The object type of the targets.
	pub target_type: TypeId,
	/// The reverse side, on the targets (`bestFriendOf`); the direct side
	/// itself for a symmetric relation; `None` for an owner field.
	pub reverse: Option<Sym>,
	/// The collection whose elements hold the direct side (for an owner
	/// field: the collection it points into, owned by `holder_type`).
	pub holder: CollectionRef,
	/// The collection of the targets.
	pub target: CollectionRef,
}

/// The kind of a relation (advanced brief §8.2).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RelationKind {
	/// `f: (T in c)?` with `r: Pool(H->f)`.
	OneToMany,
	/// `f: (T in c)?` with `r: (H->f)?`.
	OneToOne,
	/// `f: Pool(T in c)` with `r: Pool(in H->f)`.
	ManyToMany,
	/// `s: (c->s)?`: its own reverse side.
	Symmetric,
	/// `g: (T in c)?` on the type that owns `c`: no reverse side, cleared
	/// when its target is deleted (§8.7).
	OwnerField,
}

/// Which side of a relation a field is.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RelationSide {
	/// The written side (a symmetric field is direct).
	Direct,
	/// The mirrored, read-only side.
	Reverse,
	/// An owner field.
	Owner,
}

/// A collection named by a relation: a field of an owner type (`people` of
/// `Town`: instantiated with the owner value at each use) or a module-level
/// value, of this file or of another one (relations across files).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum CollectionRef {
	/// A field of the type declared by `owner` (in this file).
	Field { owner: NodeId, name: Sym },
	/// A module-level value of this file, by its declaration node.
	Module { declaration: NodeId },
	/// A module-level value of another file, by its key (what a
	/// [`Resolution::External`] names it by).
	External { key: DeclKey },
	/// A field of an object type declared in another file.
	ExternalField { owner: TypeId, name: Sym },
}

/// A destructuring pattern (values brief §16): `let { a, b as c } = o`,
/// `let [first, second] = items`, `let (x, y) = pair`, nested patterns,
/// `for (key, value) in …`, `({ x, y }: Point) => …`.
///
/// The value is evaluated once; the elements are read in order. An
/// `ArrayPattern` whose length isn't proven has `INDEX_CHECK` and `CAN_FAIL`
/// (`IndexError { index = items - 1, length }` after one length check).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatternInfo {
	/// The type of the destructured value.
	pub ty: TypeId,
	/// The elements, in source order: the fields of an object pattern, the
	/// items of an array or tuple pattern (their index is their position).
	pub elements: Vec<PatternElement>,
	/// `...rest`: its symbol (`decl_node`: the rest name node) and its type
	/// (an object type without the named fields, or an `Array` of the rest).
	pub rest: Option<(SymbolId, TypeId)>,
}

/// One element of a destructuring pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatternElement {
	/// The field read (object patterns), `None` for an item (by position).
	pub field: Option<Sym>,
	/// What the element binds.
	pub binding: PatternBinding,
	/// The type of the element as read from the value (the field type, the
	/// item type); `UNKNOWN` for a field absent from the value's type.
	pub ty: TypeId,
	/// The default value (`d = 4`): used when the field holds `none`, or always
	/// when the field is absent from the type (`absent`).
	pub default: Option<NodeId>,
	/// The field is not in the value's type: the binding is the default.
	pub absent: bool,
}

/// What an element of a pattern binds.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PatternBinding {
	/// A name: its symbol (for an object pattern field, `decl_node` is the
	/// pattern node; for an item, the name node).
	Symbol(SymbolId),
	/// A nested pattern node, itself in [`Analysis::patterns`].
	Nested(NodeId),
	/// Nothing (an invalid element, already reported).
	None,
}

/// A field of an object type, as declared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldDecl {
	/// The field node (`x: Integer = 0`, `readonly y: T`).
	pub node: NodeId,
	/// The name (`#secret` for a private field).
	pub name: Sym,
	/// The type.
	pub ty: TypeId,
	/// The default value, evaluated at each creation that omits the field.
	pub default: Option<NodeId>,
	/// The default value of a field of a type declared in another file,
	/// evaluated there at compile time: an index into
	/// [`Analysis::field_constants`].
	pub constant: Option<u32>,
	/// `readonly`, `#private`.
	pub flags: FieldFlags,
}

/// A `type` declaration (design §2.6): what the backends need to build and
/// print its values, and to call its functions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeDecl {
	/// Its symbol.
	pub symbol: SymbolId,
	/// The declared type: an object type, a named union, an enumeration, or
	/// the aliased type.
	pub ty: TypeId,
	/// The fields of an object type, in declaration order (the order of the
	/// properties of its JavaScript objects, `design/decisions.md`).
	pub fields: Vec<FieldDecl>,
	/// The functions declared in the type: methods (first parameter `self`)
	/// and associated functions, in declaration order.
	pub functions: Vec<SymbolId>,
	/// The scope of its functions, when it has a body.
	pub scope: Option<ScopeId>,
	/// Its generic parameters (`type Point(NumberType) = …`), in order: an
	/// application `Point(Float)` is the type substituted.
	pub generics: Vec<ParamId>,
}

/// Portable evaluated result provenance, expressed in the callee's formal roots.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct ReferenceOrigin {
	/// The final projection is a slice view, rather than one element.
	pub slice: bool,
	pub path: crate::ids::PathId,
	pub descendant: bool,
	pub readonly: bool,
}

/// A proven compression of the JavaScript primitive-reference result pair.
/// Function values always use the general convention, independently of this fact.
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq)]
pub enum ReferenceLayout {
	Owner,
	Field(Sym),
	Index(i64),
	Entry {
		key: crate::ids::ConstId,
		ty: TypeId,
	},
	#[default]
	General,
}
impl ReferenceLayout {
	pub fn joined(self, other: Self) -> Self {
		if self == other { self } else { Self::General }
	}
}

/// What fills a field of an object literal.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum FieldValue {
	/// The value written in the literal.
	Given(NodeId),
	/// Omitted: the default value of the field's declaration.
	Default(NodeId),
	/// Omitted, a field of a type of another file whose default value is
	/// known at compile time: [`Analysis::field_constants`] at this index,
	/// emitted like a compile-time value (a fresh value at each creation).
	Constant(u32),
	/// Omitted, optional without default: `none`.
	None,
	/// Copied from a spread `...value` of the literal (`value` is the spread's
	/// value node, evaluated once, in source order with the written fields).
	Spread(NodeId),
}

/// An object literal (design §2.6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectInfo {
	/// The object type built (for a named-union member, its data type).
	pub ty: TypeId,
	/// The declaration it is built from, when there is one.
	pub decl: Option<NodeId>,
	/// The member of a named union, when built as `Shape.Circle { … }`.
	pub member: Option<TypeId>,
	/// Every field, in declaration order (literal order for an anonymous type).
	pub fields: Vec<(Sym, FieldValue)>,
}

/// The stored form of [`ArithInfo`]: its interval is interned.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub struct ArithEntry {
	/// The values the node may take (`Analysis::interval_values`).
	pub interval: IntervalId,
	/// The type the tree is computed in.
	pub compute: ComputeType,
	/// The root of its arithmetic tree.
	pub root: bool,
}

/// The arithmetic facts of an integer node, for the backends (design §3.6),
/// as [`Analysis::arith`] gives them.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub struct ArithInfo {
	/// The values the node may take, from the stable loop round. Kept by
	/// value: the fact store of the walk doesn't outlive it.
	pub interval: Interval,
	/// The type the tree is computed in (values brief §6.7).
	pub compute: ComputeType,
	/// The root of its arithmetic tree: its parent is not an arithmetic node
	/// of the same tree.
	pub root: bool,
}

/// What the backends need of a function or a lambda node.
#[derive(Clone, Debug, PartialEq)]
pub struct FnInfo {
	/// The function type: declared, or inferred for a single-expression body;
	/// `UNKNOWN` when its signature couldn't be resolved.
	pub ty: TypeId,
	/// Its signature: parameter types, return type (declared, or inferred from
	/// a single-expression body, or `Void` for a block without return type),
	/// `throws` (`NEVER`: none), effects (empty in M1). `None` with `UNKNOWN`.
	pub sig: Option<SigId>,
	/// The symbol of a named function (`None` for a lambda).
	pub symbol: Option<SymbolId>,
	/// The `function name = …` node, `None` for a lambda.
	pub declaration: Option<NodeId>,
	/// The lambda node (`ArrowFunction`) holding the signature and the body.
	pub lambda: NodeId,
	/// The parameters, in order.
	pub params: Vec<FnParam>,
	/// The body: a `Block` node, or an expression.
	pub body: NodeId,
	/// Whether the body is a block (its value is its last expression, or `return`).
	pub block_body: bool,
	/// Whether the return type is written in the source.
	pub declared_return: bool,
	/// The scope of the parameters, shared with the top-level declarations of a block body.
	pub scope: ScopeId,
	/// The errors the body may throw: the declared ones, or the inferred ones
	/// for an entry function, a test or a lambda (`NEVER` for none).
	pub throws: TypeId,
	/// The local symbols of enclosing functions it reads or writes, in order
	/// of first use: by reference while it doesn't escape, copied at its
	/// creation when it does (`Analysis::escapes`). Module-level values are
	/// never captured.
	pub captures: Vec<SymbolId>,
	/// Its generic parameters (`function first(Item) = …`), in order: the
	/// `TypeKind::Param` its signature uses. A call records the types they
	/// are bound to in `instantiations`, in this order.
	pub generics: Vec<ParamId>,
}

/// A method required by one generic parameter, selected from the written
/// type of that parameter's argument rather than its structural layout.
#[derive(Clone, Eq, PartialEq, Hash, Debug)]
pub struct GenericMethod {
	/// Position in the called function's generic parameter list.
	pub parameter: u16,
	/// The method name as required by its constraint.
	pub name: crate::ids::Sym,
	/// The declaration implementing it.
	pub function: crate::ids::DeclKey,
	/// Arguments of the method's generic owner, including phantom ones.
	pub arguments: ListId,
	/// Methods required by the generic owner, selected from its written arguments.
	pub methods: std::sync::Arc<Vec<GenericMethod>>,
}

/// The written type supplying methods, independent of structural identity.
#[derive(Clone, Eq, PartialEq, Hash, Debug)]
pub struct WrittenType {
	/// The named type declaration.
	pub declaration: crate::ids::DeclKey,
	/// Its instantiated generic arguments, including arguments absent from its layout.
	pub arguments: ListId,
	/// Written origins of the arguments, independent of their structural ids.
	pub origins: std::sync::Arc<Vec<Option<WrittenType>>>,
	/// Constraint methods needed by the owner of this application.
	pub methods: std::sync::Arc<Vec<GenericMethod>>,
}

/// How a function's written return type is recovered at its call sites.
#[derive(Clone, Eq, PartialEq, Hash, Debug)]
pub enum WrittenReturn {
	/// A named return type, possibly applied to generic parameters.
	Named(WrittenType),
	/// A generic parameter: use the written origin bound to this position.
	Generic(u16),
}

impl WrittenType {
	/// Canonical identity for descriptors and destructor caches. Every type
	/// argument must first be substituted; JavaScript's generic descriptors
	/// combine the same declaration/method keys with their actual type keys.
	pub fn semantic_fingerprint(&self, types: &crate::types::TypeStore) -> u128 {
		self.canonicalized(types).stable_hash(types)
	}

	fn canonicalized(&self, types: &crate::types::TypeStore) -> Self {
		Self {
			origins: std::sync::Arc::new(
				self.origins
					.iter()
					.map(|origin| origin.as_ref().map(|origin| origin.canonicalized(types)))
					.collect(),
			),
			methods: canonical_methods(&self.methods, types),
			..self.clone()
		}
	}

	/// A name without generic arguments.
	pub fn named(declaration: crate::ids::DeclKey) -> Self {
		Self {
			declaration,
			arguments: ListId::EMPTY,
			origins: Default::default(),
			methods: Default::default(),
		}
	}

	/// Copies portable identities into a shared type store.
	pub fn merged(&self, merger: &mut crate::types::merge::Merger<'_>) -> Self {
		Self {
			declaration: merger.decl_key(self.declaration),
			arguments: merger.list(self.arguments),
			origins: std::sync::Arc::new(
				self.origins
					.iter()
					.map(|origin| origin.as_ref().map(|origin| origin.merged(merger)))
					.collect(),
			),
			methods: std::sync::Arc::new(
				self.methods
					.iter()
					.map(|method| method.merged(merger))
					.collect(),
			),
		}
	}

	/// Stable identity for interface and object-cache invalidation.
	pub fn stable_hash(&self, types: &crate::types::TypeStore) -> u128 {
		let mut hash = types.decl_hash(self.declaration);
		for &argument in types.list_items(self.arguments) {
			hash = hash.rotate_left(7) ^ types.stable_hash(argument);
		}
		for origin in self.origins.iter() {
			hash = hash.rotate_left(11)
				^ origin
					.as_ref()
					.map_or(0, |origin| origin.stable_hash(types));
		}
		for method in self.methods.iter() {
			hash = hash.rotate_left(13) ^ method.stable_hash(types);
		}
		hash
	}
}

impl GenericMethod {
	/// The same semantic method identity after canonicalizing nested selections.
	pub fn semantic_fingerprint(&self, types: &crate::types::TypeStore) -> u128 {
		let method = Self {
			methods: canonical_methods(&self.methods, types),
			..self.clone()
		};
		method.stable_hash(types)
	}

	/// Copies a selection and its dependencies into a shared type store.
	pub fn merged(&self, merger: &mut crate::types::merge::Merger<'_>) -> Self {
		Self {
			parameter: self.parameter,
			name: merger.sym(self.name),
			function: merger.decl_key(self.function),
			arguments: merger.list(self.arguments),
			methods: std::sync::Arc::new(
				self.methods
					.iter()
					.map(|method| method.merged(merger))
					.collect(),
			),
		}
	}

	/// Stable semantic identity, including phantom arguments and selected methods.
	pub fn stable_hash(&self, types: &crate::types::TypeStore) -> u128 {
		let mut hash = types.decl_hash(self.function) ^ u128::from(self.parameter);
		for byte in types.syms.resolve(self.name).bytes() {
			hash = hash.wrapping_mul(31).wrapping_add(u128::from(byte));
		}
		for &argument in types.list_items(self.arguments) {
			hash = hash.rotate_left(7) ^ types.stable_hash(argument);
		}
		for method in self.methods.iter() {
			hash = hash.rotate_left(13) ^ method.stable_hash(types);
		}
		hash
	}
}

fn canonical_methods(
	methods: &[GenericMethod],
	types: &crate::types::TypeStore,
) -> std::sync::Arc<Vec<GenericMethod>> {
	let mut methods: Vec<_> = methods
		.iter()
		.map(|method| GenericMethod {
			methods: canonical_methods(&method.methods, types),
			..method.clone()
		})
		.collect();
	methods.sort_by(|left, right| {
		left.parameter
			.cmp(&right.parameter)
			.then_with(|| {
				types
					.syms
					.resolve(left.name)
					.cmp(types.syms.resolve(right.name))
			})
			.then_with(|| left.stable_hash(types).cmp(&right.stable_hash(types)))
	});
	std::sync::Arc::new(methods)
}

/// A parameter of a function or lambda.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FnParam {
	/// The parameter node (`a: Integer = 1`, `...values: Integer`, `x`).
	pub node: NodeId,
	/// Its symbol (kind `Parameter`); its `ty` is the type seen by the body
	/// (`Array(T)` for a variadic parameter).
	pub symbol: SymbolId,
	/// The default value, evaluated in the callee at each call that omits the
	/// argument, after the previous parameters are bound (it can read them).
	pub default: Option<NodeId>,
	/// `...values: T`: collects the remaining positional arguments into an `Array(T)`.
	pub variadic: bool,
}

/// What a call calls.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum Callee {
	/// A function declaration of this file (a direct call): the `function` node.
	/// Named arguments and defaults only exist for these.
	Function(NodeId),
	/// A built-in function of the prelude (`console.log`).
	Builtin(BuiltinId),
	/// A conversion to a number type (`Int8(x)`, `Float(n)`): the target type.
	Conversion(TypeId),
	/// Any other value of a function type (positional arguments only).
	Value,
	/// A member of a named union built with its data, `Shape.Labelled("north")`:
	/// the member type; the one argument is the data.
	Member(TypeId),
}

/// What fills one parameter at a call.
#[derive(Clone, Eq, PartialEq, Debug)]
pub enum Argument {
	/// The value node of the argument (for a named argument, its value, not the
	/// `name = value` node).
	Given(NodeId),
	/// Not given: the callee evaluates the parameter's default value.
	Default,
	/// The positional arguments collected by a variadic parameter, in order: a
	/// `Spread` node (`...numbers`) spreads a collection.
	Variadic(Vec<NodeId>),
	/// Missing (already reported).
	Missing,
	/// The receiver of a method call `value.method(…)` (the `self`
	/// parameter): the callee `Access` node without its last member.
	Receiver(NodeId),
}

/// What provides a requirement at a call (advanced brief §9.3, §9.7).
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum RequirementArg {
	/// The value of this `provide` statement: an alias of its place when the
	/// value is a place (native: its address; JavaScript: the value), else
	/// the temporary it evaluated once, owned by its block.
	Provided(NodeId),
	/// The enclosing function's own requirement of this key: its hidden
	/// parameter at the key's position in its `FnSig::requires`.
	Own(TypeId),
	/// Not provided (reported, `REQ001`).
	Missing,
}

/// A call (design §2.6): its callee and its arguments in parameter order.
#[derive(Clone, Debug)]
pub struct CallInfo {
	/// What is called.
	pub callee: Callee,
	/// One entry per parameter of the callee, in parameter order.
	pub arguments: Vec<Argument>,
	/// Whether the callee owns each argument, one entry per argument: the
	/// parameter it fills owns it (`TypeStore::owns`), a built-in stores,
	/// returns or writes it (`builtins::effects::owns_argument`), a member
	/// holds its data; a receiver is lent.
	pub owned: smallvec::SmallVec<[bool; 4]>,
}

impl CallInfo {
	/// Whether the callee owns its argument at `position` (of `arguments`).
	pub fn owns(&self, position: usize) -> bool {
		self.owned.get(position).is_some_and(|&owned| owned)
	}

	/// The position of the argument whose value is `value` (a variadic's
	/// item too).
	pub fn position(&self, value: NodeId) -> Option<usize> {
		self.arguments.iter().position(|argument| match argument {
			Argument::Given(node) => *node == value,
			Argument::Variadic(values) => values.contains(&value),
			_ => false,
		})
	}
}

impl Analysis {
	/// The field order of an object type: its declaration's, else the order
	/// an inline member's data is written in (`inline_field_orders`).
	pub fn field_order<'a>(
		&'a self,
		types: &'a crate::types::TypeStore,
		ty: TypeId,
	) -> Option<&'a [crate::ids::Sym]> {
		types
			.field_order(ty)
			.or_else(|| self.inline_field_orders.get(&ty).map(Vec::as_slice))
	}

	/// The static symbol read by a function's compile-time value parameter.
	pub fn value_parameter_symbol(
		&self,
		types: &crate::types::TypeStore,
		tree: &fa_parser::TypedSyntaxTree,
		function: NodeId,
		param: ParamId,
	) -> Option<SymbolId> {
		let name = types.param(param).name;
		// the declaration holds the generic parameters, not the lambda
		let declaration = self
			.function(function)
			.and_then(|info| info.declaration)
			.unwrap_or(function);
		let owner = self
			.function_owners
			.get(&function)
			.copied()
			.filter(|owner| {
				self.type_decls
					.get(owner)
					.is_some_and(|info| info.generics.contains(&param))
			})
			.unwrap_or(declaration);
		let span = tree.spans[owner.index()];
		self.symbols
			.symbols()
			.iter()
			.position(|symbol| {
				// a proxy of another file's name has no node in this tree
				let declared = tree.spans.get(symbol.decl_node.index());
				symbol.kind == crate::symbols::SymbolKind::Static
					&& symbol.name == name
					&& declared.is_some_and(|declared| {
						span.start <= declared.start && declared.end <= span.end
					})
			})
			.map(SymbolId::new)
	}

	/// An empty analysis of a file with `nodes` nodes.
	pub fn new(file: FileId, nodes: usize) -> Self {
		Self {
			file,
			types: vec![TypeId::UNSET; nodes],
			resolutions: vec![Resolution::Unresolved; nodes],
			flags: vec![NodeFlags::empty(); nodes],
			symbols: SymbolTable::new(),
			diagnostics: Vec::new(),
			arith: FxHashMap::default(),
			coercions: FxHashMap::default(),
			union_members: FxHashMap::default(),
			forwards: FxHashMap::default(),
			loop_results: FxHashMap::default(),
			mutable_imports: Default::default(),
			reference_layouts: FxHashMap::default(),
			reference_origins: FxHashMap::default(),
			reference_sensitive: FxHashMap::default(),
			compositions: FxHashMap::default(),
			intervals: FxHashMap::default(),
			interval_values: Interner::new(),
			instantiations: FxHashMap::default(),
			instantiated_methods: FxHashMap::default(),
			instantiation_origins: FxHashMap::default(),
			written_types: FxHashMap::default(),
			functions: FxHashMap::default(),
			param_functions: FxHashMap::default(),
			function_owners: FxHashMap::default(),
			method_instantiations: FxHashMap::default(),
			calls: FxHashMap::default(),
			optional_receivers: FxHashMap::default(),
			optional_results: FxHashMap::default(),
			callback_types: FxHashMap::default(),
			escapes: rustc_hash::FxHashSet::default(),
			non_escaping: rustc_hash::FxHashSet::default(),
			lambda_effects: FxHashMap::default(),
			result_borrows: FxHashMap::default(),
			requirement_args: FxHashMap::default(),
			provider_views: FxHashMap::default(),
			type_decls: FxHashMap::default(),
			objects: FxHashMap::default(),
			field_constants: Vec::new(),
			json_defaults: FxHashMap::default(),
			inline_field_orders: FxHashMap::default(),
			moved_reads: rustc_hash::FxHashSet::default(),
			shared_bindings: rustc_hash::FxHashSet::default(),
			patterns: FxHashMap::default(),
			relations: Vec::new(),
			relation_fields: FxHashMap::default(),
			relation_sides: FxHashMap::default(),
			relation_writes: FxHashMap::default(),
			relation_unlinks: FxHashMap::default(),
			constants: FxHashMap::default(),
			static_values: FxHashMap::default(),
			module_constants: FxHashMap::default(),
			comptime_branches: FxHashMap::default(),
			unrolled: FxHashMap::default(),
			unrolled_items: FxHashMap::default(),
			comptime_locals: FxHashMap::default(),
			build_inputs: Vec::new(),
			reads_target: false,
			submitted_works: Vec::new(),
			parallel_operations: FxHashMap::default(),
			key_set_params: FxHashMap::default(),
			key_loops: rustc_hash::FxHashSet::default(),
			key_reads: rustc_hash::FxHashSet::default(),
			key_loop_bodies: FxHashMap::default(),
			key_set_instances: FxHashMap::default(),
			foreign_key_sets: false,
			fields_patterns: rustc_hash::FxHashSet::default(),
			derived_params: FxHashMap::default(),
			reactive_reads: FxHashMap::default(),
			reactive_writes: FxHashMap::default(),
			reactive_args: FxHashMap::default(),
			reactive_elements: FxHashMap::default(),
			reactive_passes: Vec::new(),
			reactive_receivers: FxHashSet::default(),
			relation_notifies: rustc_hash::FxHashSet::default(),
			watches: FxHashMap::default(),
			externs: FxHashMap::default(),
			extern_calls: FxHashMap::default(),
			foreign_args: FxHashMap::default(),
			async_summaries: FxHashMap::default(),
			awaits: FxHashMap::default(),
			starts: FxHashMap::default(),
		}
	}

	/// The compile-time value of a node, to emit instead of the node.
	pub fn constant(&self, node: NodeId) -> Option<&fa_interpreter::Value> {
		self.constants.get(&node)
	}

	/// Whether the value of a local (a `let` or `mutable` of a block or a
	/// function) never outlives its function's frame: it is never returned,
	/// thrown, stored into a field, an element, a collection (`push`,
	/// `add`…) or a module-level value, moved into a detached task, nor
	/// moved into a local that escapes (`check/locals.rs`). A backend may
	/// keep it in the frame (natively: a string of up to 64 bytes in a stack
	/// buffer). Reads of it as an argument of a user function are fine:
	/// parameters are references, and a callee that keeps one copies it.
	pub fn is_non_escaping(&self, symbol: SymbolId) -> bool {
		self.non_escaping.contains(&symbol)
	}

	/// The value of a module-level `let` whose value is a constant
	/// expression (minimal representations): a backend may fold its reads
	/// or store it once in read-only data, and never reload it in a loop.
	/// Unlike [`Analysis::constant`], the declaration and its reads are still
	/// valid code: the JavaScript backend keeps `const name = value`.
	pub fn module_constant(&self, symbol: SymbolId) -> Option<&fa_interpreter::Value> {
		self.module_constants.get(&symbol)
	}

	/// The branch of an `@if` that is kept: `Some(true)` the first,
	/// `Some(false)` the `@else`, `None` when it was not decided.
	pub fn comptime_branch(&self, node: NodeId) -> Option<bool> {
		self.comptime_branches.get(&node).copied()
	}

	/// A destructuring pattern: what its elements read and bind.
	pub fn pattern(&self, node: NodeId) -> Option<&PatternInfo> {
		self.patterns.get(&node)
	}

	/// The type of a node.
	pub fn type_of(&self, node: NodeId) -> TypeId {
		self.types
			.get(node.index())
			.copied()
			.unwrap_or(TypeId::UNSET)
	}

	/// What a name or member node refers to.
	pub fn resolution(&self, node: NodeId) -> Resolution {
		self.resolutions
			.get(node.index())
			.copied()
			.unwrap_or_default()
	}

	/// The flags of a node.
	pub fn flags_of(&self, node: NodeId) -> NodeFlags {
		self.flags.get(node.index()).copied().unwrap_or_default()
	}

	/// Whether a node has all these flags.
	pub fn has_flags(&self, node: NodeId, flags: NodeFlags) -> bool {
		self.flags_of(node).contains(flags)
	}

	/// The symbols and scopes of the file.
	pub fn symbols(&self) -> &SymbolTable {
		&self.symbols
	}

	/// The local symbol a name refers to (`None` for the prelude, other
	/// modules, fields…).
	pub fn symbol_of(&self, node: NodeId) -> Option<&Symbol> {
		match self.resolution(node) {
			Resolution::Local(symbol) => Some(self.symbols.symbol(symbol)),
			_ => None,
		}
	}

	/// The symbol a declaration node declares (`let`, `function`, `type`…).
	pub fn declared_by(&self, node: NodeId) -> Option<&Symbol> {
		self.symbols
			.symbol_of_decl(node)
			.map(|symbol| self.symbols.symbol(symbol))
	}

	/// The arithmetic facts of an integer arithmetic node or range-checked sink.
	pub fn arith(&self, node: NodeId) -> Option<ArithInfo> {
		let entry = self.arith.get(&node)?;
		Some(ArithInfo {
			interval: self.interval_value(entry.interval),
			compute: entry.compute,
			root: entry.root,
		})
	}

	/// An interval of `interval_values`.
	pub fn interval_value(&self, id: IntervalId) -> Interval {
		*self.interval_values.resolve(id.0)
	}

	/// Interns an interval into `interval_values`.
	pub(crate) fn interval_id(&mut self, interval: Interval) -> IntervalId {
		IntervalId(self.interval_values.intern(interval))
	}

	/// Records the arithmetic facts of a node.
	pub(crate) fn set_arith(&mut self, node: NodeId, info: ArithInfo) {
		let interval = self.interval_id(info.interval);
		self.arith.insert(
			node,
			ArithEntry {
				interval,
				compute: info.compute,
				root: info.root,
			},
		);
	}

	/// Records the interval of an integer node.
	pub(crate) fn set_interval(&mut self, node: NodeId, interval: Interval) {
		let id = self.interval_id(interval);
		self.intervals.insert(node, id);
	}

	/// The implicit conversion of a value at its sink: the type it is converted to.
	pub fn coercion(&self, node: NodeId) -> Option<TypeId> {
		self.coercions.get(&node).copied()
	}

	/// The item of an anonymous union a value is stored as (`union_members`).
	pub fn union_member(&self, node: NodeId) -> Option<TypeId> {
		self.union_members.get(&node).copied()
	}

	/// The interval of an integer node, when narrower than its type.
	pub fn interval(&self, node: NodeId) -> Option<Interval> {
		self.intervals.get(&node).map(|&id| self.interval_value(id))
	}

	/// The type arguments of a generic call or literal (M2).
	pub fn instantiation(&self, node: NodeId) -> Option<ListId> {
		self.instantiations.get(&node).copied()
	}

	/// The explicit application carrying a call's inferred/written arguments.
	pub fn generic_application_site(
		&self,
		tree: &fa_parser::TypedSyntaxTree,
		call: NodeId,
	) -> NodeId {
		use crate::syntax::{self, View};
		if let View::Call { callee, .. } = syntax::view(tree, call) {
			let callee = Self::ungroup(tree, callee);
			if self.has_flags(callee, NodeFlags::GENERIC_APPLICATION) {
				return callee;
			}
		}
		call
	}

	/// A node without its parentheses.
	pub fn ungroup(tree: &fa_parser::TypedSyntaxTree, mut node: NodeId) -> NodeId {
		while let crate::syntax::View::Group(inner) = crate::syntax::view(tree, node) {
			node = inner;
		}
		node
	}

	/// The written owner supplying the hidden arguments of a method call.
	pub fn call_method_owner(
		&self,
		tree: &fa_parser::TypedSyntaxTree,
		call: NodeId,
	) -> Option<&WrittenType> {
		use crate::syntax::{self, View};
		let mut callee = match syntax::view(tree, call) {
			View::Call { callee, .. } => callee,
			View::Access { .. } | View::OptionalAccess { .. } => call,
			_ => return None,
		};
		loop {
			callee = Self::ungroup(tree, callee);
			match syntax::view(tree, callee) {
				View::Call { callee: inner, .. }
					if self.has_flags(callee, NodeFlags::GENERIC_APPLICATION) =>
				{
					callee = inner
				}
				View::Access { members, .. } | View::OptionalAccess { members, .. } => {
					return self.method_instantiations.get(&members.last()?);
				}
				_ => return None,
			}
		}
	}

	/// Runtime generic arguments and selected methods, owner parameters first.
	/// Shared by effect checking and backend dictionary emission.
	pub fn generic_call_bindings(
		&self,
		tree: &fa_parser::TypedSyntaxTree,
		types: &crate::types::TypeStore,
		call: NodeId,
		generic_count: usize,
	) -> (Vec<TypeId>, Vec<GenericMethod>) {
		let call = if self.instantiation(call).is_some() {
			call
		} else {
			self.generic_application_site(tree, call)
		};
		let mut bindings = self
			.instantiation(call)
			.map(|list| types.list_items(list).to_vec())
			.unwrap_or_default();
		let mut methods = self
			.instantiated_methods
			.get(&call)
			.cloned()
			.unwrap_or_default();
		if let Some(owner) = self.call_method_owner(tree, call) {
			let prefix = types.list_items(owner.arguments).to_vec();
			let own = generic_count.saturating_sub(prefix.len());
			if bindings.len() > own {
				bindings = bindings[bindings.len() - own..].to_vec();
			}
			for method in &mut methods {
				method.parameter += prefix.len() as u16;
			}
			methods.extend(owner.methods.iter().cloned());
			bindings.splice(0..0, prefix);
		}
		(bindings, methods)
	}

	/// The information of a function declaration or lambda node.
	pub fn function(&self, node: NodeId) -> Option<&FnInfo> {
		self.functions.get(&node)
	}

	/// The function a parameter (`self` included) belongs to: its
	/// declaration, the node [`Callee::Function`] names, or its lambda.
	pub fn param_function(&self, symbol: SymbolId) -> Option<NodeId> {
		self.param_functions.get(&symbol).copied()
	}

	/// The local functions `root` (a detached block, an escaping function's
	/// body) calls, through one another too, declared outside it (around it
	/// too, unless it is the innermost of `again`, those being declared
	/// again, that holds it), that don't escape and read its copies `copied`:
	/// declared again in it, they read the copies (JavaScript). Found when
	/// asked: only a copy's generator needs them, not every check.
	pub fn functions_reading(
		&self,
		tree: &fa_parser::TypedSyntaxTree,
		root: NodeId,
		copied: &[SymbolId],
		again: &[NodeId],
	) -> Vec<NodeId> {
		let escapes =
			|node| (self.function(node)).is_some_and(|info| self.escapes.contains(&info.lambda));
		let within = |inner: NodeId, outer: NodeId| {
			let (inner, outer) = (tree.span(inner.index()), tree.span(outer.index()));
			outer.start <= inner.start && inner.end <= outer.end
		};
		let (mut found, mut pending) = (Vec::new(), vec![root]);
		while let Some(node) = pending.pop() {
			// an escaping function nested in it declares again for its own copies
			if node == root || !escapes(node) {
				pending.extend(crate::syntax::children(tree, node));
			}
			let Resolution::Local(symbol) = self.resolution(node) else {
				continue;
			};
			let declaration = self.symbols.symbol(symbol).decl_node;
			// a name outside the block can't see the functions nested in one found
			if let Some(info) = self.function(declaration)
				&& !escapes(declaration)
				&& info.captures.iter().any(|capture| copied.contains(capture))
				&& !found.contains(&declaration)
				&& !within(declaration, root)
				&& (within(node, root) || !found.iter().any(|&outer| within(declaration, outer)))
				&& !(within(root, declaration)
					&& again
						.iter()
						.rev()
						.find(|&&outer| within(declaration, outer))
						== Some(&declaration))
			{
				found.push(declaration);
				pending.push(declaration);
			}
		}
		found
	}

	/// The `type` declaration at a node.
	pub fn type_decl(&self, node: NodeId) -> Option<&TypeDecl> {
		self.type_decls.get(&node)
	}

	/// The object literal at a node.
	pub fn object(&self, node: NodeId) -> Option<&ObjectInfo> {
		self.objects.get(&node)
	}

	/// The call at a node: its callee and its arguments in parameter order.
	pub fn call(&self, node: NodeId) -> Option<&CallInfo> {
		self.calls.get(&node)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn written_fingerprints_preserve_phantoms_and_canonicalize_methods() {
		let mut types = crate::types::TypeStore::new();
		let module = types.module("library");
		let declaration = types.decl_key(module, &["Wrapper"], 0);
		let destroy = types.decl_key(module, &["Wrapper", "destroy"], 0);
		let display = types.decl_key(module, &["Label", "describe"], 0);
		let first = GenericMethod {
			parameter: 0,
			name: types.syms.intern("destroy"),
			function: destroy,
			arguments: types.list(&[TypeId::INTEGER]),
			methods: Default::default(),
		};
		let second = GenericMethod {
			parameter: 1,
			name: types.syms.intern("describe"),
			function: display,
			arguments: ListId::EMPTY,
			methods: Default::default(),
		};
		let original = WrittenType {
			declaration,
			arguments: types.list(&[TypeId::INTEGER]),
			origins: Default::default(),
			methods: std::sync::Arc::new(vec![first.clone(), second.clone()]),
		};
		let permuted = WrittenType {
			methods: std::sync::Arc::new(vec![second, first.clone()]),
			..original.clone()
		};
		assert_eq!(
			original.semantic_fingerprint(&types),
			permuted.semantic_fingerprint(&types)
		);
		let phantom = WrittenType {
			arguments: types.list(&[TypeId::STRING]),
			..original.clone()
		};
		assert_ne!(
			original.semantic_fingerprint(&types),
			phantom.semantic_fingerprint(&types)
		);
		let other_method = GenericMethod {
			arguments: types.list(&[TypeId::STRING]),
			..first.clone()
		};
		assert_ne!(
			first.semantic_fingerprint(&types),
			other_method.semantic_fingerprint(&types)
		);
		let nested = WrittenType {
			origins: std::sync::Arc::new(vec![Some(phantom)]),
			..original.clone()
		};
		assert_ne!(
			original.semantic_fingerprint(&types),
			nested.semantic_fingerprint(&types)
		);
	}

	fn test_written_identity(types: &mut crate::types::TypeStore) -> WrittenType {
		let module = types.module("library");
		let declaration = types.decl_key(module, &["Wrapper"], 0);
		let destroy = types.decl_key(module, &["Wrapper", "destroy"], 0);
		let describe = types.decl_key(module, &["Wrapper", "describe"], 0);
		let argument = types.array(TypeId::INTEGER);
		let arguments = types.list(&[argument]);
		let first = GenericMethod {
			parameter: 0,
			name: types.syms.intern("destroy"),
			function: destroy,
			arguments,
			methods: Default::default(),
		};
		let second = GenericMethod {
			parameter: 0,
			name: types.syms.intern("describe"),
			function: describe,
			..first.clone()
		};
		let nested = GenericMethod {
			methods: std::sync::Arc::new(vec![first.clone(), second.clone()]),
			..first.clone()
		};
		WrittenType {
			declaration,
			arguments,
			origins: std::sync::Arc::new(vec![
				Some(WrittenType {
					methods: std::sync::Arc::new(vec![first, second.clone()]),
					..WrittenType::named(declaration)
				}),
				None,
			]),
			methods: std::sync::Arc::new(vec![nested, second]),
		}
	}

	#[test]
	fn written_fingerprints_canonicalize_recursive_selections() {
		let mut types = crate::types::TypeStore::new();
		let original = test_written_identity(&mut types);
		let mut permuted = original.clone();
		let methods = std::sync::Arc::make_mut(&mut permuted.methods);
		std::sync::Arc::make_mut(&mut methods[0].methods).reverse();
		assert_eq!(
			original.methods[0].semantic_fingerprint(&types),
			methods[0].semantic_fingerprint(&types)
		);
		methods.reverse();
		let origin = std::sync::Arc::make_mut(&mut permuted.origins)[0]
			.as_mut()
			.unwrap();
		std::sync::Arc::make_mut(&mut origin.methods).reverse();
		assert_ne!(original.stable_hash(&types), permuted.stable_hash(&types));
		assert_eq!(
			original.semantic_fingerprint(&types),
			permuted.semantic_fingerprint(&types)
		);
	}

	#[test]
	fn written_fingerprints_distinguish_destroy_and_origin_positions() {
		let mut types = crate::types::TypeStore::new();
		let original = test_written_identity(&mut types);
		let module = types.module("library");
		let other_destroy = types.decl_key(module, &["Other", "destroy"], 0);
		let mut changed = original.clone();
		std::sync::Arc::make_mut(&mut changed.methods)[0].function = other_destroy;
		assert_ne!(
			original.methods[0].semantic_fingerprint(&types),
			changed.methods[0].semantic_fingerprint(&types)
		);
		assert_ne!(
			original.semantic_fingerprint(&types),
			changed.semantic_fingerprint(&types)
		);
		let mut changed = original.clone();
		let origin = std::sync::Arc::make_mut(&mut changed.origins)[0]
			.as_mut()
			.unwrap();
		origin.declaration = types.decl_key(module, &["Other"], 0);
		assert_ne!(
			original.semantic_fingerprint(&types),
			changed.semantic_fingerprint(&types)
		);
		let mut changed = original.clone();
		std::sync::Arc::make_mut(&mut changed.origins).reverse();
		assert_ne!(
			original.semantic_fingerprint(&types),
			changed.semantic_fingerprint(&types)
		);
	}

	#[test]
	fn written_fingerprints_survive_merging_different_allocation_orders() {
		let global = crate::types::store::GlobalStore::new();
		let mut first_store = crate::types::TypeStore::view(&global);
		let mut second_store = crate::types::TypeStore::view(&global);
		let unrelated_module = second_store.module("unrelated");
		second_store.decl_key(unrelated_module, &["Unrelated"], 0);
		second_store.syms.intern("unrelated");
		let unrelated_type = second_store.array(TypeId::STRING);
		second_store.list(&[unrelated_type]);
		let first = test_written_identity(&mut first_store);
		let second = test_written_identity(&mut second_store);
		assert_ne!(first.declaration, second.declaration);
		assert_ne!(first.arguments, second.arguments);
		assert_ne!(first.methods[0].name, second.methods[0].name);
		let expected = first.semantic_fingerprint(&first_store);
		assert_eq!(expected, second.semantic_fingerprint(&second_store));
		let first = first.merged(&mut first_store.merger(None));
		let second = second.merged(&mut second_store.merger(None));
		let merged_store = crate::types::TypeStore::view(&global);
		assert_eq!(first, second);
		assert_eq!(expected, first.semantic_fingerprint(&merged_store));
		assert_eq!(expected, second.semantic_fingerprint(&merged_store));
	}

	#[test]
	fn flags_by_name() {
		assert_eq!(
			NodeFlags::from_name("SINK_CHECK"),
			Some(NodeFlags::SINK_CHECK)
		);
		assert_eq!(
			NodeFlags::from_name("OVERFLOW_NATIVE"),
			Some(NodeFlags::OVERFLOW_NATIVE)
		);
		assert_eq!(NodeFlags::from_name("NOPE"), None);
		assert!(NodeFlags::CHECKS.contains(NodeFlags::DIVISOR_CHECK));
		assert!(!NodeFlags::CHECKS.contains(NodeFlags::NARROWED));
	}

	#[test]
	fn out_of_range_nodes_have_no_type() {
		let analysis = Analysis::new(FileId(0), 2);
		assert_eq!(analysis.type_of(NodeId(5)), TypeId::UNSET);
		assert_eq!(analysis.flags_of(NodeId(1)), NodeFlags::empty());
		assert!(analysis.arith(NodeId(1)).is_none());
		assert!(analysis.coercion(NodeId(1)).is_none());
		assert!(analysis.function(NodeId(1)).is_none());
		assert!(analysis.symbol_of(NodeId(1)).is_none());
	}

	#[test]
	fn accessors_read_the_side_tables_of_a_walk() {
		let (session, file) = crate::analyze_source("let answer = 42\nconsole.log(answer)\n");
		let analysis = session.analysis(file);
		let tree = session.tree(file);
		let read = (0..tree.nodes.len())
			.rev()
			.find(|&node| tree.text(node) == "answer")
			.map(NodeId::new)
			.unwrap();
		let symbol = analysis.symbol_of(read).unwrap();
		assert_eq!(session.types().syms.resolve(symbol.name), "answer");
		assert!(analysis.declared_by(NodeId::new(tree.root)).is_none());
		let declared = (0..tree.nodes.len())
			.map(NodeId::new)
			.find(|&node| analysis.declared_by(node).is_some())
			.unwrap();
		assert_eq!(analysis.declared_by(declared).unwrap().ty, TypeId::INTEGER);
		assert_eq!(analysis.symbols().symbols().len(), 1);
		assert!(!analysis.has_flags(read, NodeFlags::TYPE_EXPR));
	}
}
