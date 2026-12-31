//! The diagnostic codes. `design/checker.md` lists where each one comes from.

/// A construct of a later level of the language.
pub const LATER_LEVEL: &str = "E-LEVEL-1";
/// `await` in code that cannot wait.
pub const AWAIT_CONTEXT: &str = "CONC014";
/// `await` of what never waits.
pub const AWAIT_OPERAND: &str = "CONC015";
/// An error of a task that nothing waits for.
pub const DETACHED_ERRORS: &str = "CONC016";
/// A task that nothing keeps would use a place of the code that starts it.
pub const DETACHED_LOAN: &str = "CONC017";
/// A task could last longer than a place that it uses.
pub const TASK_ESCAPE: &str = "CONC018";
/// A call without `await` that can wait, where the thread of the program cannot.
pub const BLOCKING_WAIT: &str = "CONC020";
/// A shared value would hold a value that has one owner.
pub const SHARED_RESOURCE: &str = "CONC021";
/// A parallel loop on a target without threads.
pub const NATIVE_ONLY: &str = "CONC010";
/// A round of a parallel loop would leave the loop or start a task.
pub const PARALLEL_ROUND: &str = "CONC022";
/// Two rounds of a parallel loop would use the same place, and one of them changes it.
pub const PARALLEL_CHANGE: &str = "CONC023";
/// A value that can't go to a worker, or from it.
pub const WORKER_BOUNDARY: &str = "CONC024";
/// An action that uses a module value that can change.
pub const WORKER_STATE: &str = "CONC025";
/// Workers that can wait for each other without an end.
pub const WORKER_CYCLE: &str = "CONC026";
/// An async function where a call must not wait.
pub const ASYNC_FUNCTION: &str = "FN063";
/// Code that nests deeper than `checked::MAXIMUM_DEPTH`.
pub const DEPTH_LIMIT: &str = "E-LIMIT-1";

/// Owned data, resources and their finalizers.
pub const FOREIGN_DESTRUCTOR: &str = "FFI003";
/// A function of C outside a foreign file.
pub const FOREIGN_DECLARATION: &str = "FFI001";
/// A type of C, or a value that shows one, outside a foreign file.
pub const FOREIGN_TYPE: &str = "FFI002";
/// The type of a function that C can't have.
pub const FOREIGN_SIGNATURE: &str = "FFI005";
/// A function that C can't call.
pub const FOREIGN_CALLBACK: &str = "FFI006";
/// A function of C in a program for a page.
pub const FOREIGN_TARGET: &str = "FFI008";
/// A type that C can't hold, or that it receives in another way.
pub const FOREIGN_LAYOUT: &str = "FFI009";
/// A resource inside the memory of C.
pub const STRUCTURE_DESTRUCTOR: &str = "FFI015";
pub const DESTRUCTOR_SIGNATURE: &str = "FFI011";
pub const INFINITE_TYPE: &str = "MEM001";
pub const MOVED_VALUE: &str = "MEM002";
pub const UNIQUE_COPY: &str = "MEM003";
pub const REQUIRED_COPY: &str = "MEM004";
pub const UNIQUE_ERROR: &str = "MEM005";

/// A local reference and the place it designates.
pub const INVALIDATED_REFERENCE: &str = "REF001";
pub const POSSIBLY_INVALIDATED_REFERENCE: &str = "REF002";
pub const REPEATED_REFERENCE: &str = "REF003";
pub const RETURN_OWNER: &str = "REF008";
pub const WRONG_OWNER: &str = "REF009";
pub const VARIADIC_WRITE: &str = "EFF016";
pub const STORED_REFERENCE: &str = "REF010";
pub const DEPENDENT_ARGUMENT: &str = "REF020";
pub const EXPECTED_PLACE: &str = "REF004";
pub const FIXED_REFERENCE: &str = "REF005";
pub const REFERENCE_TYPE: &str = "REF006";
pub const REPEATED_MUTABLE_REFERENCE: &str = "REF007";
pub const CAPTURED_MUTABLE_REFERENCE: &str = "REF011";
pub const READ_ONLY_ELEMENT: &str = "REF014";
pub const VIEW_WRITE: &str = "REF016";
pub const READ_ONLY_ALIAS: &str = "REF015";
pub const MODULE_REFERENCE: &str = "REF023";
pub const ABSENT_REFERENCE: &str = "REF022";

/// Invalid generic declarations or applications.
pub const GENERIC_KIND: &str = "GN006";
pub const GENERIC_ARITY: &str = "GN007";
pub const GENERIC_CONSTANT: &str = "GN008";
pub const GENERIC_BOUND: &str = "GN010";
pub const GENERIC_AMBIGUOUS: &str = "GN011";
pub const GENERIC_METHOD: &str = "GN013";
pub const GENERIC_CONFLICT: &str = "GN014";
pub const GENERIC_MISSING: &str = "GN015";
pub const GENERIC_OPERATION: &str = "GN016";
pub const GENERIC_CONSTRAINT_VALUE: &str = "GN019";
pub const GENERIC_STORAGE: &str = "GN030";
pub const GENERIC_CONSTRAINT: &str = "E-GEN-1";
pub const GENERIC_REQUIRED: &str = "E-GEN-2";

/// A type function recursively applies itself without reaching a result.
pub const TYPE_FUNCTION_DEPTH: &str = "TF001";
/// No type pattern accepts the argument of a type function.
pub const TYPE_FUNCTION_BRANCH: &str = "TF007";

/// A returned copy must still satisfy the actual argument's narrower fields.
pub const NARROWER_WRITE: &str = "EF004";

/// A receiver belongs at the start of a method signature.
pub const MISPLACED_SELF: &str = "FN040";
/// A receiver always has its enclosing type.
pub const TYPED_SELF: &str = "FN041";
/// Only a type declaration can introduce a method.
pub const ANONYMOUS_METHOD: &str = "FN042";
/// Calls within a type also require a receiver.
pub const UNQUALIFIED_METHOD: &str = "FN043";

/// The file name already designates its export.
pub const FILE_NAME_CONFLICT: &str = "MOD004";
/// A page has no files, and cannot be a server. Only a native program shares its memory between
/// threads.
pub const MISSING_ON_TARGET: &str = "MOD020";
/// A binding would hide the starting point of a module path.
pub const RESERVED_NAMESPACE: &str = "MOD019";
/// An inner declaration takes priority over a prelude name.
pub const SHADOWED_PRELUDE: &str = "W-DECL-1";
/// A namespace only exposes public members.
pub const PRIVATE_NAMESPACE_MEMBER: &str = "MOD009";
/// A value used as a type, or a type or namespace used as a value.
pub const TYPE_VALUE_CONTEXT: &str = "TY008";
/// A mutable namespace member can be written only from its file.
pub const PRIVATE_WRITE: &str = "EFF013";
/// The program cannot invoke its exported function.
pub const ENTRY_SIGNATURE: &str = "MOD015";
/// Initializers form a dependency cycle.
pub const INITIALIZER_CYCLE: &str = "MOD007";
/// A value initializer can fail without handling its error.
pub const INITIALIZER_ERROR: &str = "MOD008";
/// A module lacks an export or declares several.
pub const EXPORT_COUNT: &str = "MOD005";
/// A module contains an executable statement.
pub const MODULE_STATEMENT: &str = "MOD006";

/// A key set refers to a missing field or has the wrong shape.
pub const INVALID_KEY_SET: &str = "TF010";
/// A type function received an incompatible subject.
pub const TYPE_FUNCTION_SUBJECT: &str = "TF021";
/// A required field must admit a value other than none.
pub const REQUIRED_NONE: &str = "TF024";
/// A string type function received a non-string member.
pub const STRING_TYPE_SUBJECT: &str = "TF028";
/// A reference of a schema names no schema around it.
pub const UNKNOWN_SCHEMA_REFERENCE: &str = "TF040";
/// Two members of a schema have the same name.
pub const DUPLICATE_SCHEMA_MEMBER: &str = "TF041";
/// A schema describes no type.
pub const INVALID_SCHEMA: &str = "TF042";
/// A schema describes a collection that does not exist.
pub const UNKNOWN_SCHEMA_COLLECTION: &str = "TF043";
/// A type has no schema.
pub const NO_SCHEMA: &str = "TF044";
/// A Parameters field requires a named parameter.
pub const UNNAMED_PARAMETER: &str = "TF026";
/// A map literal gives two values for the same literal key.
pub const DUPLICATE_KEY: &str = "CL006";
/// A table key cannot be projected to a narrower shape.
pub const INEXACT_KEY: &str = "CL010";
/// Every key must support structural equality.
pub const INCOMPARABLE_KEY: &str = "CL020";
/// A columnar stores objects only.
pub const ITEM_WITHOUT_FIELDS: &str = "CL021";
/// An empty list literal without an expected array type.
pub const EMPTY_ARRAY: &str = "CL001";
/// A list literal already has the type of the array expected here.
pub const NEEDLESS_FROM: &str = "WCL001";
/// An iterator is read where it is written.
pub const KEPT_ITERATOR: &str = "CL030";
/// A sum requires numeric items.
pub const NON_NUMERIC_SUM: &str = "CL024";
/// Sorting without a comparator requires ordered items.
pub const UNORDERED_ITEMS: &str = "CL025";
/// A literal could create a map or a set, and no array is expected.
pub const AMBIGUOUS_COLLECTION: &str = "CL026";
/// An operation removes or reorders the items of a growing collection.
pub const GROWING_CHANGE: &str = "CL040";
/// An index proven outside its array.
pub const ARRAY_INDEX_OUTSIDE: &str = "CL060";
/// An inline array needs a constant capacity in the range of UInt32.
pub const INLINE_CAPACITY: &str = "CL061";
/// A literal or a push certainly exceeds its inline array's capacity.
pub const INLINE_FULL: &str = "CL062";

/// A condition, or an operand of `not`, `and` or `or`, that is not a `Boolean`.
pub const NOT_BOOLEAN: &str = "E-BOOL-1";
/// `==`, `!=` or an ordering between values of different types.
pub const INCOMPATIBLE_COMPARISON: &str = "E-CMP-1";
/// An ordering on a type that has no order.
pub const NOT_ORDERED: &str = "E-CMP-2";
/// A chain of comparisons that mixes directions.
pub const MIXED_CHAIN: &str = "E-CMP-3";
/// A stored range used as a pattern.
pub const STORED_PATTERN: &str = "E-CMP-5";
/// The right operand of `is in` cannot be searched.
pub const NOT_A_COLLECTION: &str = "E-CMP-6";
/// A test that is never true, like `is none` on a value that is never `none`.
pub const NEVER_MATCHES: &str = "E-CMP-7";

/// A call that does not prove a precondition.
pub const UNPROVED_PRECONDITION: &str = "E-CONTRACT-1";
/// A construct outside the condition language of a contract.
pub const INVALID_CLAUSE: &str = "E-CONTRACT-2";
/// A return that does not prove a guarantee.
pub const UNPROVED_GUARANTEE: &str = "E-CONTRACT-3";
/// An operation in a predicate that may overflow.
pub const PREDICATE_OVERFLOW: &str = "E-CONTRACT-4";
/// A predicate that calls itself directly or through another predicate.
pub const RECURSIVE_PREDICATE: &str = "E-CONTRACT-5";

/// A name that is not declared.
pub const UNDECLARED: &str = "E-DECL-1";
/// A name declared twice in one scope.
pub const DECLARED_TWICE: &str = "E-DECL-2";
/// An assignment to a value that is not `mutable`.
pub const NOT_MUTABLE: &str = "E-DECL-3";
/// An assignment to a field of a value that is not `mutable`: immutability is deep.
pub const IMMUTABLE_FIELD: &str = "E-DECL-4";
/// A value of type `Void` given a name, or a value annotated `Void`.
pub const VOID_VALUE: &str = "E-DECL-9";
/// A declaration without a value.
pub const NO_INITIALIZER: &str = "E-DECL-10";
/// A declaration without a written type whose value gives no type, like `none`.
pub const NO_TYPE: &str = "E-DECL-11";
/// A `try` before an assignment whose target and operation cannot fail.
pub const TRY_ON_STORE: &str = "E-DECL-15";

/// A binding pattern used on the wrong kind of value.
pub const PATTERN_MISMATCH: &str = "E-DST-2";
/// A field absent from the source of a binding.
pub const MISSING_PATTERN_FIELD: &str = "E-DST-3";
/// A pattern in a context that cannot supply a default.
pub const PATTERN_DEFAULT: &str = "E-DST-4";
/// A tuple pattern must name every item.
pub const PATTERN_ARITY: &str = "E-DST-5";
/// Two bindings with the same name within one pattern.
pub const DUPLICATE_BINDING: &str = "E-DST-7";

/// A `do` block without a value where a value is wanted.
pub const DO_WITHOUT_VALUE: &str = "E-DO-1";
/// `return` outside a function.
pub const RETURN_OUTSIDE_FUNCTION: &str = "E-DO-2";

/// `throw` of a value that is not an error.
pub const NOT_AN_ERROR: &str = "E-ERR-1";
/// `throw` of an error that the function does not declare.
pub const UNDECLARED_THROW: &str = "E-ERR-2";
/// An operation or a call that may fail with an error that nothing covers.
pub const UNHANDLED_ERROR: &str = "E-ERR-3";
/// `try` that propagates an error that the function does not declare.
pub const UNDECLARED_PROPAGATION: &str = "E-ERR-4";
/// A `try` whose errors would be caught in the same function.
pub const TRY_INSIDE_CATCH: &str = "E-ERR-6";
/// An error is a direct alternative of a written or inferred result.
pub const ERROR_IN_RESULT: &str = "E-ERR-7";
/// A declared error that never leaves the body.
pub const ERROR_NEVER_LEAVES: &str = "E-ERR-10";
/// A type after `throws` that is not an error.
pub const NOT_AN_ERROR_TYPE: &str = "EF020";
/// `try` on an expression that cannot fail.
pub const NEEDLESS_TRY: &str = "W-ERR-1";
/// `catch` on an expression that cannot fail.
pub const NEEDLESS_CATCH: &str = "W-ERR-2";
/// A value that can only be an error tested with `is Error`.
pub const ALWAYS_ERROR: &str = "W-ERR-4";

/// An `if` used as a value without `else`.
pub const IF_WITHOUT_ELSE: &str = "E-IF-1";
/// A branch without a value where the `if` gives one.
pub const BRANCH_WITHOUT_VALUE: &str = "E-IF-3";

/// A `for` source without elements.
pub const NOT_ITERABLE: &str = "E-LOOP-1";
/// An array pattern in a loop could fail.
pub const ARRAY_LOOP_PATTERN: &str = "E-LOOP-2";
/// A second binding on a range or unordered collection.
pub const RANGE_INDEX: &str = "E-LOOP-3";
/// A write that can invalidate iteration.
pub const ITERATION_WRITE: &str = "E-LOOP-4";
/// A loop waits over a collection that other tasks can change.
pub const ITERATION_WAIT: &str = "REF012";
/// A noninteger bound on a range value.
pub const RANGE_BOUND: &str = "E-RNG-2";
/// A range written in place is a pattern.
pub const LITERAL_MEMBERSHIP: &str = "W-RNG-1";
/// A range without a starting value in a `for`.
pub const MISSING_START: &str = "E-RNG-3";
/// A `for` or a `while` used as a value.
pub const LOOP_WITHOUT_VALUE: &str = "E-LOOP-6";
/// `break` with a value in a `for` or a `while`.
pub const BREAK_VALUE_OUTSIDE_LOOP_VALUE: &str = "E-LOOP-7";
/// A `while let` source that is not optional.
pub const WHILE_NOT_OPTIONAL: &str = "E-LOOP-10";
/// `break` without a value in a `loop` used as a value.
pub const BREAK_WITHOUT_VALUE: &str = "E-LOOP-11";
/// `break` or `continue` outside a loop.
pub const OUTSIDE_LOOP: &str = "E-LOOP-12";
/// `break` followed by a label.
pub const LABELED_BREAK: &str = "E-LOOP-14";

/// An integer literal that does not fit the type expected.
pub const LITERAL_DOES_NOT_FIT: &str = "E-NUM-6";
/// An integer literal outside the bounds of `Integer`.
pub const LITERAL_TOO_LARGE: &str = "E-NUM-7";
/// A float literal that overflows, or an integer literal that loses precision.
pub const FLOAT_LITERAL_DOES_NOT_FIT: &str = "E-NUM-8";
/// A plain literal where a percentage is expected.
pub const MISSING_PERCENT: &str = "E-NUM-9";
/// An arithmetic result that is always outside the range of its type.
pub const CERTAIN_OVERFLOW: &str = "E-NUM-10";
/// An operation or comparison between numbers of different kinds.
pub const MIXED_NUMBERS: &str = "E-NUM-11";
/// A divisor known to be zero or an exponent known to be negative.
pub const INVALID_OPERAND: &str = "E-NUM-12";
/// A ranged integer type whose bounds are wrong.
pub const INVALID_RANGE: &str = "E-NUM-13";
/// A value that is not arithmetic, not proven to fit the integer type expected.
pub const MAY_NOT_FIT: &str = "E-NUM-14";
/// Arithmetic without an expected type on integer types of which none contains the others.
pub const MIXED_INTEGER_TYPES: &str = "E-NUM-15";
/// An arithmetic operator on a value that is not a number.
pub const NOT_NUMBER: &str = "E-NUM-18";
/// On JavaScript, an integer that is always outside ±(2^53 − 1).
pub const OUTSIDE_JAVASCRIPT_BOUNDS: &str = "E-NUM-19";
/// A shift amount proven outside the width of the receiver.
pub const INVALID_SHIFT: &str = "E-NUM-20";

/// `+` between a string and a value that is not a string.
pub const CONCATENATE_NOT_STRING: &str = "E-STR-7";
/// An interpolated expression without a value.
pub const INTERPOLATE_VOID: &str = "E-STR-11";
/// A printed expression without a value.
pub const PRINT_VOID: &str = "E-STR-12";

/// A value that may be `none` where `none` is not accepted, or that an operation reads.
pub const MAY_BE_NONE: &str = "E-OPT-1";
/// The literal `none` where `none` is not accepted.
pub const NONE_NOT_ACCEPTED: &str = "E-OPT-2";
/// `?.` after a value that is not an optional, `None` included.
pub const SAFE_ACCESS_NOT_OPTIONAL: &str = "E-OPT-3";
/// `??` after a value that is not an optional, `None` included.
pub const FALLBACK_NOT_OPTIONAL: &str = "E-OPT-6";
/// `Void?` or `Never?`: an optional of a type without values.
pub const OPTIONAL_WITHOUT_VALUES: &str = "E-OPT-9";

/// An empty group `()` used as a value, or a tuple type of fewer than two items: no tuple is
/// empty or holds one item.
pub const TOO_FEW_ITEMS: &str = "E-TUP-1";
/// An index of a tuple that is not a constant integer.
pub const COMPUTED_INDEX: &str = "E-TUP-2";
/// An index of a tuple that is negative or past its last item.
pub const INDEX_OUTSIDE: &str = "E-TUP-3";
/// Values separated by commas outside parentheses: `let pair = 1, 2`.
pub const TUPLE_WITHOUT_PARENTHESES: &str = "E-TUP-5";
/// A value whose type is not the expected one.
pub const TYPE_MISMATCH: &str = "E-TYPE-1";

/// A function that calls itself without a declared result type.
pub const RECURSIVE_CALLBACK: &str = "EFF021";
pub const RECURSION_WITHOUT_TYPE: &str = "EFF020";
/// A function with a result type that can end without a value.
pub const MISSING_RESULT: &str = "FN011";
/// A function of type `Never` whose end, or a `return`, completes.
pub const NEVER_COMPLETES: &str = "FN012";
/// `return` with a value in a function without a result type.
pub const RETURN_WITHOUT_TYPE: &str = "FN013";
/// A default reads its own parameter or a later one.
pub const LATER_PARAMETER: &str = "FN020";
/// A positional argument follows a named one.
pub const POSITIONAL_AFTER_NAMED: &str = "FN021";
/// A call supplies the same parameter twice.
pub const ARGUMENT_GIVEN_TWICE: &str = "FN022";
/// A named argument has no corresponding parameter.
pub const UNKNOWN_ARGUMENT: &str = "FN023";
/// A call that leaves out an argument.
pub const MISSING_ARGUMENT: &str = "FN024";
/// A call with more arguments than parameters.
pub const TOO_MANY_ARGUMENTS: &str = "FN025";
/// A parameter without a type.
pub const UNTYPED_PARAMETER: &str = "FN061";
/// A call of something that is not a function.
pub const NOT_CALLABLE: &str = "FN064";
/// A field that the type of an object literal does not have.
pub const UNKNOWN_FIELD_GIVEN: &str = "E-OBJ-1";
/// An object literal without a field of its type.
pub const MISSING_FIELD: &str = "E-OBJ-2";
/// Only an object type can contribute fields to a type spread.
pub const TYPE_SPREAD: &str = "TY100";
/// A type spread would override a field with a different type.
pub const TYPE_SPREAD_CONFLICT: &str = "TY101";
pub const UNSPLITTABLE_TYPE: &str = "TY110";
pub const MISSING_ALTERNATIVE: &str = "TY111";
/// A private member can only be used by functions of its declaring type.
pub const PRIVATE_MEMBER: &str = "E-OBJ-4";
/// A field given twice in an object literal.
pub const FIELD_GIVEN_TWICE: &str = "E-OBJ-3";
/// A field that an object does not have, a member that `console` does not have, or a member that
/// a built-in type does not have.
pub const UNKNOWN_MEMBER: &str = "E-OBJ-5";
/// An object type called like a function: `Point(3, 4)`.
pub const CONSTRUCTOR_CALL: &str = "E-OBJ-6";
/// A field written before a spread that gives it again.
pub const WRITTEN_BEFORE_SPREAD: &str = "E-OBJ-8";
/// An assignment to or through a readonly field.
pub const READONLY_FIELD: &str = "E-OBJ-10";
/// A method or computed property cannot be replaced on an instance.
pub const COMPUTED_PROPERTY: &str = "E-OBJ-11";
/// A mutating method needs a mutable receiver.
pub const MUTABLE_RECEIVER: &str = "EFF007";
/// An argument is a place inside the collection that the call changes.
pub const ALIASED_ARGUMENT: &str = "EF030";
/// A later argument invalidates the receiver during a call.
pub const INVALIDATION_NOT_COVERED: &str = "EFF002";
pub const MUTATION_NOT_DECLARED: &str = "EFF003";
pub const MUTATION_NOT_COVERED: &str = "EFF004";
pub const FLAT_PARAMETER: &str = "EFF005";
pub const PARAMETER_ASSIGNMENT: &str = "EFF006";
pub const EFFECT_PATH: &str = "EFF008";
pub const INVALIDATE_OWNER: &str = "EFF009";
pub const UNUSED_EFFECT: &str = "EFF011";
pub const MISSING_REQUIREMENT: &str = "REQ001";
pub const ENTRY_REQUIREMENT: &str = "REQ002";
pub const IMMUTABLE_PROVIDER: &str = "REQ004";
pub const STORED_REQUIREMENT: &str = "REQ007";
pub const ARGUMENT_ALIAS: &str = "REF013";
pub const CONFLICTING_CHANGE: &str = "EFF001";

/// Observers: `watch` blocks and `derived` values.
pub const DERIVED_CYCLE: &str = "REA001";
pub const IMPURE_DERIVED: &str = "REA002";
pub const CHANGED_DEPENDENCY: &str = "REA003";
pub const OBSERVER_ERROR: &str = "REA004";
pub const SHARED_STATE: &str = "REA005";
/// An observer could last longer than a place that it reads.
pub const OBSERVER_ESCAPE: &str = "REA006";

/// What the body of a component can't hold.
pub const COMPONENT_STATEMENT: &str = "CMP001";
/// A value that can hold the places of a component is kept outside its code and its trees.
pub const LENT_VALUE_KEPT: &str = "CMP002";
/// The code of a property, or of a function that gives a value to a component, does more than
/// computing it.
pub const IMPURE_PROPERTY: &str = "CMP003";
/// A primitive without a file for a renderer of the program.
pub const MISSING_PRIMITIVE_FILE: &str = "CMP004";
/// The files of a renderer don't have the expected shape.
pub const RENDERER_SHAPE: &str = "CMP005";
/// A property that a primitive can't have.
pub const PRIMITIVE_PROPERTY: &str = "CMP006";
/// An application starts with a component that nothing displays.
pub const ROOT_RENDERER: &str = "CMP007";

/// A right side of `.=` that is not an object literal written in place: a spread.
pub const UPDATE_NOT_IN_PLACE: &str = "E-OBJ-13";
/// An object where a block is needed, or statements where fields are expected.
pub const BLOCK_OF_FIELDS: &str = "E-OBJ-14";
/// A type name that does not exist.
pub const UNKNOWN_TYPE: &str = "TY007";

/// A condition that is a literal `true` or `false`.
pub const CONSTANT_CONDITION: &str = "W-BOOL-1";
/// A test that is always true, like `is not none` on a value that is never `none`.
pub const ALWAYS_MATCHES: &str = "W-CMP-1";
/// A local value or a parameter that is never read.
pub const UNUSED_VALUE: &str = "W-DECL-2";
/// An object literal that writes its type where the type is already expected.
pub const TYPE_WRITTEN_TWICE: &str = "W-OBJ-1";
/// A value computed without effect, then dropped.
pub const DROPPED_VALUE: &str = "W-DO-1";
/// Code after a statement that never completes.
pub const NEVER_RUNS: &str = "W-DO-2";
/// `break` with a value in a `loop` used as a statement: the value is dropped.
pub const DROPPED_BREAK_VALUE: &str = "W-LOOP-1";

/// A `when` that leaves some values unhandled.
pub const INCOMPLETE_WHEN: &str = "E-WHEN-1";
/// A pattern that cannot match any value of the subject type.
pub const IMPOSSIBLE_PATTERN: &str = "E-WHEN-3";
/// A tuple used as a pattern.
pub const TUPLE_PATTERN: &str = "E-WHEN-5";
/// A branch after the `else` of a `when`.
pub const MISPLACED_ELSE: &str = "E-WHEN-8";
/// All the alternatives of a branch were handled earlier.
pub const COVERED_BRANCH: &str = "W-WHEN-1";
/// Earlier branches cover the whole type.
pub const REDUNDANT_ELSE: &str = "W-WHEN-2";
/// An operation needs a single alternative.
pub const NEEDS_NARROWING: &str = "E-NAR-1";
/// Two alternatives cannot be distinguished at run time.
pub const INDISTINGUISHABLE: &str = "TY040";
pub const AMBIGUOUS_OBJECT: &str = "TY041";
/// Two members of a named union accept the same literal.
pub const DUPLICATE_LITERAL: &str = "TY051";
/// A named union member constructed in the wrong form.
pub const NEEDS_BRACES: &str = "TY052";
pub const NEEDS_ARGUMENT: &str = "TY053";
pub const TAKES_NO_DATA: &str = "TY054";

/// Only some members have explicit values.
pub const PARTLY_PINNED: &str = "TY081";
/// Two members have the same value.
pub const DUPLICATE_MEMBER_VALUE: &str = "TY082";
/// A pinned value must be a non-negative integer literal.
pub const INVALID_MEMBER_VALUE: &str = "TY083";
/// A member cannot be resolved, or a pattern omits its qualifier.
pub const INVALID_MEMBER: &str = "TY084";
/// An enumeration has no order.
pub const UNORDERED_ENUMERATION: &str = "TY085";
/// A possible member does not fit the requested integer type.
pub const CONVERSION_TOO_NARROW: &str = "E-NUM-16";

/// Only a test file or a namespace of one can declare a test.
pub const MISPLACED_TEST: &str = "MOD014";
/// A test name must be literal.
pub const INVALID_TEST_NAME: &str = "TEST001";
/// A test that the compiler runs fails.
pub const COMPILED_TEST: &str = "TEST003";
/// Two tests have the same name in one namespace.
pub const DUPLICATE_TEST: &str = "TEST002";
/// A test file can only declare helpers and tests.
pub const TEST_FILE_STATEMENT: &str = "E-TEST-1";

/// Malformed flag declaration or key set.
pub const INVALID_FLAG: &str = "TY090";
/// A set has at most 128 flags, counting the leaves of each group.
pub const TOO_MANY_FLAGS: &str = "TY091";
/// Unknown flag or group in a field set.
pub const UNKNOWN_FLAG: &str = "TY092";

/// Only a declaration gives names and defaults to arguments.
pub const NAMED_INDIRECT_ARGUMENT: &str = "FN027";
pub const FUNCTION_TYPE_DEFAULT: &str = "FN030";
/// Inline fields can declare their types directly on the parameter.
pub const INLINE_PATTERN_TYPE: &str = "WFN002";
/// A declaration must use the function keyword to name a lambda.
pub const LAMBDA_DECLARATION: &str = "FN001";
pub const EXTRA_LAMBDA_PARAMETER: &str = "FN062";
pub const CAPTURE_WRITE: &str = "REF021";

pub const COMPOSITION_ARITY: &str = "FN090";
pub const COMPOSITION_TYPE: &str = "FN091";
pub const COMPOSITION_CHANGE: &str = "FN092";
pub const COMPOSITION_INDEX: &str = "FN093";
pub const UNKNOWN_CHAIN: &str = "FN095";
pub const DYNAMIC_FUNCTION: &str = "FN110";
pub const PARTIAL_NAME: &str = "FN100";
pub const BOUND_ARGUMENT: &str = "FN102";
pub const NAMED_VARIADIC: &str = "FN026";
pub const VARIADIC_POSITION: &str = "FN028";
pub const INVALID_SPREAD: &str = "FN029";

/// The value of a name is not known while compiling.
pub const UNKNOWN_VALUE: &str = "META001";
/// The compiler only runs pure code.
pub const IMPURE: &str = "META002";
/// An evaluation takes too many steps, or too much memory.
pub const EVALUATION_LIMIT: &str = "META003";
/// The code that the compiler runs threw an error.
pub const EVALUATION_ERROR: &str = "META005";
/// The condition of an `@if` is not a Boolean.
pub const STATIC_CONDITION: &str = "META006";
/// An `@for` needs items known while compiling.
pub const STATIC_ITEMS: &str = "META007";
/// `@` only marks the operations of the compiler.
pub const MISPLACED_MARK: &str = "META012";
/// The code that the compiler runs stopped.
pub const EVALUATION_STOP: &str = "META013";
/// A value needs itself.
pub const COMPILE_TIME_CYCLE: &str = "META014";
/// The compiler only keeps data.
pub const NOT_DATA: &str = "META015";
/// The compiler only runs the calls written with `@`.
pub const UNMARKED_CALL: &str = "META016";
/// Each item would declare the same name.
pub const REPEATED_DECLARATION: &str = "MOD018";
/// The direct side of a relation has no reverse side.
pub const NO_REVERSE: &str = "REL001";
/// Without a target, the direct side of a relation needs an absent value.
pub const REQUIRED_SIDE: &str = "REL002";
/// A relation links the elements of a pool, which never move.
pub const MOVING_ELEMENTS: &str = "REL003";
pub const SECOND_REVERSE: &str = "REL006";
/// The two sides of a relation don't match.
pub const RELATION_SHAPE: &str = "REL007";
/// A reverse side names a field that refers to nothing.
pub const UNKNOWN_DIRECT: &str = "REL008";
/// A reverse side changes through the direct side.
pub const REVERSE_WRITE: &str = "REL010";
/// A copy of an element has no links.
pub const COPY_LINK: &str = "REL011";
/// The two elements belong to different owners.
pub const OTHER_OWNER: &str = "REL012";
/// A side starts empty.
pub const SIDE_INITIALIZER: &str = "REL013";
/// A linked collection is changed through its owner.
pub const LONE_COLLECTION: &str = "REL016";
/// JSON has no form for the type.
pub const NOT_JSON: &str = "JSON001";
