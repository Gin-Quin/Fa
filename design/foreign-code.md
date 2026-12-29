# Foreign code

How a program calls C functions. [The documentation](../documentation/advanced/foreign-code.md) gives the rules of the language. The lead decided this design on 29 December 2026. The [conformance programs](../conformance/level-7/foreign/) show each rule on Bun and native.

## A foreign function is a function without a body

The [IR](intermediate-representation.md) has one new type and one new kind of function. A `pointer` is an address. A function can be `foreign`: it has parameters and a result like any other, and a name instead of a body:

| Foreign | What the engine writes |
| --- | --- |
| `symbol sqlite3_open(…)` | a call of this C function |
| `read`, `write`, `offset`, `copy` | an access to the memory behind a pointer |
| `text` | a string from the bytes of a C string |

A call of such a function is an ordinary call. The lowering and the ownership pass have nothing to learn: a parameter that C writes through is a `mut` parameter, which already designates a place of the caller. A function of Fa tells the observers of this place what it changes, and C can't. So the [reactivity pass](lowering.md#reactivity-pass) tells it after the call, in the caller. Each engine writes one function with the usual convention, whose body crosses the boundary. LLVM inlines it.

The alternative was an operation of the IR for each access and each kind of call. Every pass would have had a case for each, to say what a parameter already says.

## How an argument crosses

A foreign function also says how each argument crosses:

| Passing | What C receives |
| --- | --- |
| `value` | a number, a Boolean or a pointer |
| `address` | the place of the value |
| `items` | the first item of an array |
| `text` | the bytes of a string, then a zero |
| `code f` | the address of the function `f`, which captures nothing |

`Pointer<Vertex>` accepts a pointer, a `Vertex` and an array of them. The [checker](../packages/checker/src/functions/foreign.rs) makes one foreign function of the same symbol for each way that the program uses. It chooses from the type of the argument alone, before the ordinary check of the call. So `code` takes no parameter, and the wrapper of each engine names the function that C receives.

A pointer to `Void` accepts any pointer, in an argument and in the type of a callback, because C converts them freely. No other pointer converts.

## Pointers

A pointer is a scalar. It has an equality, and prints as `<pointer>` inside another value only: an address changes at each run. A union can hold a pointer beside `none` only, which is the null address of C.

On native, `none` is the null address for every optional whose other alternative is never null: a pointer, a string, a `BigInt`, a function, a task, an observer or a recursive value. Such an optional has [no tag](native-code.md) and takes 8 bytes less. So `Pointer<T>?` and `CString?` have the layout of C without a rule of their own.

A structure that names itself through a pointer is not a [recursive type](intermediate-representation.md): nothing holds it.

## The memory of a value

On native, a record keeps its fields [in declared order](native-code.md), each with the size and the alignment of its type, as C does. So a `CStruct` is an ordinary object whose fields the checker restricts, and an array of them is a C array. It is an object of its declaration, like one with methods: the pointers to two structures with the same fields differ.

JavaScript has no such memory. On Bun, the [wrapper](../packages/codegen-js/src/foreign.rs) writes the value in a block before the call. When the parameter is `mut`, it reads the block after the call and stores each field in its place: the object can have others, which C doesn't know. A pointer is a number. `read` and `write` go through a `DataView` over the memory of the process.

A `GrowingArray` holds its items in several blocks on native, so C can't receive one.

## Output

A native program keeps its output in a buffer. It writes it before each call of a C function, which can write too, end the process or crash. This costs the test of a length.

## Finding the functions of C

On native, the linker receives `build.libraryPaths` and `build.link` of the package and of its dependencies. The program holds them beside its functions, and a function that nothing calls needs no library.

On Bun, `dlopen` opens the same libraries for the whole process, then `dlsym` finds each function at its first call, among them and those of Bun itself, such as the C library. `CFunction` of `bun:ffi` compiles the call. A library that can't be opened is not an error: its functions can be in another one, as those of `m`. The program stops at the first call of a function that no library has.

## Functions that C calls

A callback is a function with the convention of C around the one of the program. Bun has `JSCallback` for this. Each one lives until the end of the program, because C may keep its address.

Nothing in the code of the caller shows when C calls a callback. It could find a module value half changed, or change one that the caller believes constant. So its type can't have an effect, and the checker refuses it when it reaches a `mutable` value of a module, through any call. This needs the graph of the whole program: the files that give a callback to C are [checked at each build](incremental-compilation.md).

## What stays in a foreign file

The declaration of a C function, its calls, and the names `Pointer` and `CString` need a foreign file. Another file refuses an expression whose type shows a pointer: directly, in a public field, an item or the signature of a function. A private field hides it. A generic function of an ordinary file accepts a pointer behind its type parameter, since it can do nothing with it.

## Limits

- The interpreter has no C. It refuses the program, so foreign programs compare two engines instead of three, and the compiler can't run them.
- A structure crosses the boundary behind a pointer only. [By value](tasks/Pass%20C%20structures%20by%20value.md), each platform has its own registers for it.
- [Values of Fa behind a pointer](tasks/Keep%20Fa%20values%20behind%20a%20pointer.md), [`CArray`](tasks/Hold%20C%20arrays%20in%20a%20structure.md), [`fa bind`](tasks/Generate%20bindings%20from%20C%20headers.md) and [C libraries written in Fa](tasks/Expose%20a%20library%20to%20C.md) are separate tasks.
