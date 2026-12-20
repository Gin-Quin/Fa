# Components and renderers

The design record of Fa's user interfaces: what a component is, how it reaches a screen, which renderers are planned, and what stays open. The specification is [`documentation/advanced/components.md`](../documentation/advanced/components.md); this file holds the reasons, the rejected alternatives and the plan. The decisions are dated in [`decisions.md`](decisions.md).

Nothing here is implemented. Written by the lead on 2026-12-03, from the discussion with the owner of 2026-12-02 and 2026-12-03, against the previous implementation: where a section names the analyzer or the backends, read it as an intention to restate when [level 6](compiler-architecture.md#language-levels) is designed.

## 1. What the owner asked for

- **A component is not tied to an environment.** Unlike a Svelte or a React component, it is an abstract element that a renderer displays: one program is compiled for the web with a web renderer, and natively with a native renderer.
- **A class-like declaration, not a function-like one**: a component is a state machine connected to a graphical element.
- **A flexible system.**
- **Nothing more in the language than components need.** No binding of JavaScript code: Fa does not reuse JavaScript libraries (they are rewritten in Fa). Code in the platform's language is needed for the standard library and for renderers only; custom JavaScript stays rare.

The starting point is the draft of the syntax article ([case 4](https://fa-lang.dev/articles/how-to-design-a-programming-language-the-syntax)), where a counter written as a Fa component is compared with React, Svelte 5, Flutter and Dioxus.

## 2. The syntax

```fa
component Counter = {
	property initial: Integer = 0

	state count = initial
	derived doubled = count * 2

	function increment = () => count += 1

	function reset = () => count = initial

	watch {
		console.log("Count changed: {count}")
	}

	mount {
		console.log("Mounted")
	}

	render {
		Column {
			gap = 8

			- Text { value = "Count: {count}" }
			- Text { value = "Doubled: {doubled}" }
			- Button { text = "+1", onClick = increment }
			- Button { text = "Reset", onClick = reset }
		}
	}
}
```

The only change to the article's draft is `mount { … }` in place of `function onMount = () => …` (§3.3).

What the draft gets right:

- **The declaration is class-like.** A function-like component (React, Solid, Dioxus) builds its instance and gives its tree in the same body, which is where the rules of hooks come from. The draft separates them, as Svelte does, without tags nor `$`.
- **The tree is already Fa.** `Text { value = "…" }` is an object literal. The only addition of `render` is the item `- child`.
- **Nothing reactive to invent.** `state`, `derived` and `watch` exist, with a lifetime bound to their scope.

## 3. The decisions

### 3.1 A component is an instantiable scope, not a `type`

The draft reads `count` without `self`, initializes `count` from `initial`, and gives `increment` as a value. A type forbids the three: `self` is written, a default can't read the other fields, and a method of an instance is not a value.

- **The body of a component follows the rules of the top of a module**: declarations in order, a later one reads an earlier one, functions are closures over the scope. An instance is a scope that lives as long as its element.
- **An instance is not a value**: it is never copied, moved nor compared, and it belongs to its parent in the tree. This is required: its `watch` blocks refer to its cells.

Rejected: a `type` with `self`, for the three reasons above.

**`self` stays written in a type.** The owner asked whether a type should read its fields without `self`, since a component does. Recommended by the lead on 2026-12-02 (the owner did not come back to it): no.

- A component has no hidden receiver: `count` is a declaration of the scope and `increment` a closure, which is ordinary lexical resolution. The fields of a type are not declarations of a scope: they are the shape of a value, and several values of that shape are in view at once (`foe.health -= strength` has one qualified `Character` and one bare).
- `self` is what tells a method from an associated function (`character.attack(foe)`, `Character.create()`): without it, a marker or an inference from the body is needed, and reading a field would change how a function is called.
- The effects name the receiver (`mutates self`, `mutates self.balance`).
- A parameter would hide a field (`function rename = (name: String) => name = name`), and adding a field could silently change what a name of a method designates.
- In a JavaScript class, `this.` is required and a bare name is an outer variable: Fa would do the opposite. Svelte makes the same split (bare names in a component's script, `this.` in a class).

The rule that remains: **a name is always resolved lexically, and `self` is a parameter like the others.** A type is a value (copied, moved, compared, in many copies); a component is one instance at one place of a tree.

### 3.2 `property` is an input, alive like a `derived` value

`value = "Count: {count}"` must stay up to date in the child, so a property is not a copy. The parent gives the expression, the component reads its current value; `state count = initial` copies it once, as every copy does. The analyzer knows whether the expression reads a reactive place: a constant property is a plain value.

A property the component can write is a `mutable property` (3.9).

### 3.3 `mount { … }` instead of `function onMount`

Creating an instance and mounting it are two moments as soon as a renderer runs at build time: it creates the instance, reads its tree and destroys it, without mounting it. `mount` is a block with the cleanup convention of `watch`: a last lambda runs at unmount, so no second hook is needed.

Rejected: a function with a magic name; a `watch` block that reads nothing (it runs at creation, so at build time too).

### 3.4 `- item` appends to the list being built

A bare name in a literal is already the field shorthand (`{ name }`), so a child needs a mark. `- item` means "append to the list being built", so it works inside the `if`, `for` and `when` of a tree. The items fill the `children` property, typed by the component (`children: Array<Tab>` is checked). What an element is and how received children are placed: 3.6 and 3.7.

- No slot concept: a slot with parameters is a property holding a function.
- `--` opens a comment, so a doubled dash drops a child silently: the compiler must warn.
- `-` is not a chainable token (`packages/parser/src/tokens.rs`): a line that starts with it does not continue the previous one.

### 3.5 Typed primitives, implemented in the platform's language

Three layers:

| Layer | What it is |
| --- | --- |
| The language | `component`, the lifecycle, the tree. It knows nothing of rendering. |
| A vocabulary | Primitives: components without `render` (`Text`, `Column`, `Button`). Their properties are their contract. |
| A renderer | The implementation of each primitive for one target, written in the language of the platform. |

```fa
-- Text.fa
component Text = {
	property value: String
}
```

```js
// Text.web.js
export const create = () => document.createTextNode("");
export const value = (node, value) => { node.data = value; };
```

- The compiler reads the names it expects from the contract: `create`, then one function per property; a container also has `insert` and `remove`. It emits static calls.
- An event is a property holding a function (`onClick`).
- Natively, the same contract gives typed C symbols, without a dynamic value.
- The node that `create` gives never leaves the generated code: no Fa value designates it, so the language needs no opaque type.
- A custom primitive (a JavaScript widget to wrap) is one `.fa` file and one platform file more.
- The implementation of a primitive is found next to it: `Text.<target>.js`, then `Text.js`. The renderer is chosen at build time, by the target.

How this was reached (the fifth decision changed between 2026-12-02 and 2026-12-03):

| Approach | Examples | For | Against |
| --- | --- | --- | --- |
| A tree of descriptions interpreted by the renderer | React, Flutter | complete decoupling | erased types, boxing, diffing |
| Components generic over the renderer | Sycamore (given up since, from memory) | static | the parameter spreads everywhere |
| Generic node operations (`create(kind)`, `set(node, name, value)`) | Solid universal, Vue | a renderer is six functions | see below |
| **Typed primitives given by the renderer** | React Native, SwiftUI | typed, only the code used is compiled | more work per renderer |

- **First decided (2026-12-02)**: typed primitives whose body is ordinary Fa, connected with `provide` where the tree is mounted. It needs a binding of JavaScript code and an opaque type for a node: more than the owner wants in the language (§4).
- **Then proposed and withdrawn (2026-12-03)**: generic node operations. `set(node, name, value)` receives a value of any type. In JavaScript it is free; natively and on wasm, the first targets, there is no dynamic value: a tagged union at the boundary and a comparison of names at each write, which is the boxing Fa refuses everywhere else.
- **Kept (2026-12-03)**: typed primitives, their body in the platform's language. For one program to run on a web and on a native renderer, the vocabulary has to be abstract (`Column`, `Text`, `Button`), not the HTML tags: a small set of chosen primitives, which is where typed primitives fit.

What it costs:

- A function per property of each primitive, instead of six functions in all: paid once by the author of a renderer.
- A vocabulary of every HTML tag would be a hundred files of the same shape: generate it, or don't offer it.
- The renderer is chosen at build time only. `provide` at the mount point, which allowed a choice at run time, has no use in the first version.
- No imperative call from Fa to the host: focusing or measuring an element goes through a property (`focused = …`) or an event (`onResize = …`).

### 3.6 An element is a value

Decided by the lead on 2026-12-03, as the four that follow: the owner asked for the open points of the page to be specified.

An element describes an instance (a component and the values of its properties) and creates one where it is placed. Its type is the name of its component (`Tab`), or `Element` for any element; a union of components is a union type.

- It is placed with `- item`, given to a property, bound with `let`, returned by a function. Placing it twice creates two instances.
- The properties of an element of a known component can be read, alive (`tab.title`): this is what makes `children: Array<Tab>` useful, and replaces the contexts that compound components need in React.
- It refers to the reactive values its properties read and copies the other locals, like a `derived` value. It can't be stored in a `mutable`, `state` or module-level value, nor compared: a rule by category, not a lifetime analysis.

| Alternative | Why not |
| --- | --- |
| An opaque fragment placed as a whole (Svelte's snippet, Solid's children) | No typed children, no reading of a child's properties: against the decision of 3.4. |
| An element placed at most once (a unique value) | More rules, for a guarantee nothing needs: an element is a description. |
| `Element<Tab>` as the type of a `Tab` element | Longer, and the name of a component is free in a type position. |

### 3.7 Children are placed with `- item` and `- ...list`

`children` is a property like the others: an `Array` of an element type, filled by the items only. A component places what it received with `- item` (any expression of an element type) and `- ...list`.

- `...` is already the spread of a list literal; in the braces of an element `...value` alone is the spread of fields, so the dash is required.
- Rejected: `- children` that would append one element or a list according to its type (the same line would mean two things); a `for` as the only way (three lines for the most common case).
- `children` is alive. The component that placed the list follows it **by element**: an element written at a place of a tree is the same element as long as its part of the tree exists (the branch of its `if`, the iteration of its `for`), so no tree is compared.

### 3.8 A `for` of a tree follows its collection's own identity

By position for an `Array` or a range, by key for a `Map`, by value for a `Set`, by item for a `Pool`. Rows that keep a state of their own and are removed or reordered go in a `Pool` or a `Map`.

- It is the rule of reactivity already: a read depends on the path it reads, and a pool's references are stable.
- Rejected for now: a key written in the loop (Exact's `key=t.id`, Svelte's `(item.id)`, React's `key`). It adds syntax for what the choice of the collection already says.
- **Validated by the owner on 2026-12-03, with an iterator of pairs for the rows of an `Array`** (the owner's idea): `for (id, todo) in todos.keyedBy((todo) => todo.id)`. `keyedBy` is a method of the collections that have positions; it gives `(key, value)` pairs, as the iteration of a `Map` does, so a `for` of a tree keeps its instances by key. Outside a tree it is an ordinary iterator of pairs: a method, not syntax. Decided by the lead: its name, and that two items with the same key stop the program.

### 3.9 `mutable property`: a property the component can write

It designates a mutable place of the parent, as `use` does; with a default it can be left out, and the instance owns the value.

| Alternative | Why not |
| --- | --- |
| A mark in the element (Svelte's `bind:value`) | A call of a function that `mutates` its argument has no mark in Fa: the declaration says it. One rule for both. |
| A value and a function only (React: `value` and `onChange`) | Still possible, and right for an event; for a field that edits a value it is two properties and a lambda at every use. |
| A `state property` | The place doesn't have to be reactive: being reactive is a property of the place. |

It is an accessor over the place written in the element (a read and a write, evaluated in the parent's scope), not a stored address: nothing dangles when a collection moves its items.

### 3.10 `render` holds one expression

One element, or an `if` or a `when` whose branches are elements. Validated by the owner on 2026-12-03 ("ça fait sens pour un component").

- An instance is always exactly one element of the platform: placing, moving or removing a component is one call. With several roots an instance is a range of elements of varying length, sometimes empty, and the generated code keeps track of nested ranges.
- A component stays one unit for its parent: in a `Column` with a `gap`, a component with two roots would count for two children.
- It can be relaxed later without breaking a program; the reverse can't.
- The cost: a component can't give two neighbouring cells to a grid. A function that returns an `Array<Element>`, placed with `- ...`, does (it has no state of its own).

### 3.11 The rest of a primitive's contract

- `create()` takes nothing; every property function is then called once, in the order of the declarations. One path for the first value and for a change. Rejected: `create(properties)`, which gives two paths to write and to test.
- A mutable property's function receives `set` as a third argument at each call.
- `insert(element, child, before)` also moves; `remove(element, child)`; a part of a tree is built bottom-up and inserted last, removed by its root and destroyed child first.
- `destroy` is optional. The compiler reads no JavaScript, so it is looked up when the program starts.
- The types that cross are a closed list (booleans, numbers, strings, unions of literals, enumerations, optionals, objects and tuples and arrays of these, functions over these). A function given to the platform is not `async` and declares no `throws` nor `requires`.
- `fa develop` checks what the platform gives; `fa build` trusts it.
- On `wasm` the same JavaScript files are used, and the loader converts the values (a table of elements, strings decoded from the memory): the conversion is derived from the contract, which is why the contract is declarative. On `native`, one C function per function of the contract (`Text_value`), called like an `@extern` function; a function crosses as a C function pointer and a context.

Known limits: on `native`, a property needs a C type, so no object but a `CStruct`, no array and no union of literals (an enumeration crosses as its `int32_t` position); two primitives of the same name in one program give the same C symbols. Both wait for the first native renderer.

## 4. No binding of JavaScript code in the language

Fa compiles to JavaScript, but nothing lets a program declare and call JavaScript that Fa did not produce: `@extern` names a C symbol, and is refused on `web` and `node`.

- **The standard library needs nothing.** `std` is not written in Fa: its names and types are built-ins of the analyzer (`packages/analyzer/src/check/std_library.rs`), and each backend brings its implementation (the `// @fa-helper` helpers of `packages/codegen-js/runtime`, the C runtime natively). A function is added to `std` as a built-in and its helper, as today.
- **Renderers need the platform files of §3.5 only**, read by the build, not by the language.
- **Custom JavaScript** in an interface (wrapping an existing widget) is a primitive of its own.

Two designs were studied and set aside. They are kept here in case a need outside interfaces appears:

- **Typed declarations of members** (ReScript, Kotlin/JS, Dart, TypeScript's `declare`): an `@javascript("name", module = "…")` built-in and a type constructor for a JavaScript object, in `.foreign.fa` files. Sized for reusing class-based libraries, which Fa does not do.
- **A contract and platform files** (the owner's earlier idea; Gleam, PureScript): a `.foreign.fa` file whose functions have no body, implemented by `Name.<target>.js` next to it (then `Name.js`), plus one opaque type for a host value. It adds less, but still a kind of declaration and a type.

## 5. Implementation direction

- **Lowered in the analyzer to the existing forms**: an instance scope, `state` cells, `derived` values, `watch` blocks. The interpreter and the two backends learn no concept.
- **Composite components disappear at compile time**: only primitives reach the renderer.
- **A dynamic region** (an `if`, a `for`, a `when` of a tree) is a `watch` block that creates and destroys instances.
- **No virtual DOM**, no code for the DOM generated by the compiler, no template language.
- **The platform files in a standalone `main.js`**: `fa build` writes one file that uses no other, and the compiler has no JavaScript parser. The names a file exports are known from the contract, so its text can be wrapped in a function that returns them. The runtime's `// @fa-helper <name> deps: <helpers>` convention (`collect_helpers`) does the same for the helpers; whether it can be reused was not checked in the code.
- **Before the lowering**: a write through a `use` alias of a `state` value notifies nothing on every engine (journal, 2026-12-02), which a bound property would meet.

## 6. Which renderers

| Family | Examples | Renderers to write | Verdict |
| --- | --- | --- | --- |
| The widgets of each system | React Native | five (AppKit, UIKit, WinUI, GTK, Android) | not first: Android goes through JNI, Windows through COM, and a common layout engine is still needed |
| Own drawing on a 2D engine | Flutter, Avalonia, Compose Multiplatform | one | the native renderer |
| The system's webview | Tauri | none more | first |

The order:

1. **The DOM renderer**, needed for the web in any case.
2. **Windows, macOS, Linux, iOS and Android through the system's webview**, with that same renderer: the interface is Fa compiled to wasm (still through LLVM) or to JavaScript, the core of the application is native Fa. Text, input and accessibility are solved there. It is the position of `documentation/README.md`. The known weak point is WebKitGTK on Linux. (From what the lead knows of Tauri 2, not checked again.)
3. **A drawn renderer**, when an application needs it (graphics performance, no webview). The components don't change: this is what the abstract vocabulary is for. A host of native widgets (UIKit, AppKit) stays possible later behind the same contract.

The stack for the drawn renderer, every part behind a C interface:

| Part | Choice | Why |
| --- | --- | --- |
| Window, input, virtual keyboard | SDL3 | its wiki lists Windows, Linux, macOS, iOS and Android |
| Drawing and text | Impeller | Flutter's engine, also shipped as a standalone library: one C header (`impeller.h`), text included, prebuilt per engine commit |
| Layout | Taffy | CSS semantics (flexbox, grid, block), so a component is laid out as in the DOM; Exact chose it over Yoga for that reason (§7). Rust, used through the C ABI. |
| Accessibility | AccessKit | C bindings (`accesskit-c`) |

Few primitives would be implemented in C (a box, a text, an image, a text field, a scrolling area); `Column` and `Button` would be ordinary Fa components over them.

The risks:

- Impeller's README gives no stability guarantee, and the list of platforms of its prebuilt SDKs was not confirmed: check Windows before committing. The fallback is Skia: mature everywhere, without an official C interface.
- AccessKit covers Windows, macOS and Linux; iOS is only planned, and the sources disagree on Android.
- Text input is ours: the cursor, the selection, and the composition of Asian keyboards, which SDL leaves the application to draw. It is the largest piece of work of a drawn renderer.
- No native look: scrolling, menus and controls are ours on each system.

Set aside: Vello (Rust, no C interface; its own page still files it under research); Yoga, first proposed for the layout, replaced by Taffy.

## 7. What Exact does (read on 2026-12-03)

[Exact](https://raw.githubusercontent.com/expo/exact/main/README.md) is Expo's framework, presented by Charlie Cheever in November 2026; its README calls it pre-1.0, changing daily. Read: the README only, not the code; the performance figures are theirs. Several secondary articles describe it as a Skia engine with Yoga: the README says otherwise.

- The interface is written in a declarative language, Contract (`component`, `state`, `derive`, `action`, `view`); views are pure, actions have no loop and no `await`. The logic is elsewhere, in TypeScript or Rust, behind a typed boundary.
- The compiler gives a plan (tables and bytecode), with the constant data already in it for the first frame.
- On the web, the plan is compiled to one ES module over a DOM runtime of about 20 KB. Natively, a virtual machine in Rust runs the plan; the layout is a patched Taffy with CSS semantics (Chrome as the reference), the text is measured by the host.
- One renderer per platform: the DOM; real UIKit and AppKit views; on Android, drawing on the system's accelerated canvas plus native text fields and dialogs; on Linux and Windows, its own painter (GPU or CPU).
- "Author, then platform, then default": what the author leaves unsaid (colors, sizes), each host draws with its native control.

What it says for Fa:

- **It confirms the contract**: an abstract vocabulary, one implementation per host, the DOM on the web, no webview. Its mix (native widgets here, drawing there) is what the platform files allow.
- **It shows the widgets of each system can be done**, as the heaviest of the three paths (five hosts, more than sixty packages). The order of §6 is kept.
- **Differences**: Exact interprets a plan in a virtual machine, Fa would compile components to native code; Exact splits the interface and the logic in two languages to keep views pure, Fa uses one language and the analyzer (the purity of `derived`, the effects).

To take:

1. **One test driver for every host**: about ten operations (tree, screenshot, tap, type…) and a clock that only the test moves, so interface tests are deterministic and never wait.
2. **"Author, then platform, then default"** for the look of the primitives.
3. **The first frame computed at compile time.** Fa has compile-time evaluation; whether it can run reactive code was not checked.

## 8. Open questions

| Question | Note |
| --- | --- |
| How an application starts | What displays the root of a tree, and what makes a tree "displayed" for its `mount` blocks: an entry point that is a component, or a function of the prelude. The next thing to specify: nothing runs without it. |
| A reference to an element | For what a property or an event can't say. |
| The choice of a renderer at run time | Left out of the first version. |
| The vocabulary itself | Which primitives, which properties; "author, then platform, then default". |
| The test renderer and the test driver | A renderer that gives a text tree, on every target; the operations of §7. |
| Prerendering at build time | Which target runs it; whether the compile-time interpreter can. |
| Hot reloading | The documentation says reactive state survives a reload; what happens to instances is not specified. |
| The native contract beyond C types | The limits of 3.11. |
| The effects of an instance's `watch` blocks | Creating an instance runs its blocks once, so the creating code has their effects ("A function has the effects of the `watch` blocks it declares", `design/decisions.md`); whether a component writes them or they are inferred is decided with components. |

## 9. Sources

- [How to design a programming language: the syntax](https://fa-lang.dev/articles/how-to-design-a-programming-language-the-syntax) (the draft, case 4)
- [Impeller's interop toolkit](https://flutter.googlesource.com/mirrors/engine/+/HEAD/impeller/toolkit/interop/), [`impeller.h`](https://api.flutter.dev/impeller/impeller_8h.html), [nimpeller](https://github.com/avaloniaui/nimpeller) (Avalonia's bindings)
- [AccessKit](https://github.com/AccessKit/accesskit), [accesskit-c](https://github.com/AccessKit/accesskit-c)
- [Vello](https://docs.rs/crate/vello/0.12.0)
- SDL3: [supported platforms](https://wiki.libsdl.org/SDL3/SupportedPlatforms/raw), [text input](https://wiki.libsdl.org/SDL3/Tutorials/TextInput), [new features](https://wiki.libsdl.org/SDL3/NewFeatures)
- Exact: [README](https://raw.githubusercontent.com/expo/exact/main/README.md), [an article on its announcement](https://dev.to/devrchancay/expo-exact-a-react-free-framework-is-react-native-dead-4d0a)
