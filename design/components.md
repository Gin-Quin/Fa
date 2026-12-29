# Components and renderers

The design record of Fa's user interfaces: what a component is, how it reaches a screen, which renderers are planned, and what stays open. The specification is [`documentation/advanced/components.md`](../documentation/advanced/components.md); this file holds the reasons, the rejected alternatives and the plan. The decisions are dated in [`decisions.md`](decisions.md).

Components are implemented, with a renderer for the page and the renderers written in Fa. The renderers of the other platforms are not. [Implement components](tasks/Implement%20components.md) says where it stands. Written by the lead on 2026-12-03, from the discussion with the owner of 2026-12-02 and 2026-12-03, against the previous implementation: where a section names the analyzer or the backends, read it as an intention to restate when that part is designed.

Revised on 2026-12-29 with the owner: children are [an ordinary list](#34-children-are-an-ordinary-list), an application [starts with a component](#312-an-application-starts-with-a-component), a target can have [several renderers](#313-a-renderer-is-chosen-for-each-target), the code can [render a component to a value](#314-a-component-can-be-rendered-to-a-value), and the base components are [in `std.ui`](#315-the-base-components-are-a-package-in-fa).

## 1. What the owner asked for

- **A component is not tied to an environment.** Unlike a Svelte or a React component, it is an abstract element that a renderer displays: one program is compiled for the web with a web renderer, and natively with a native renderer.
- **A class-like declaration, not a function-like one**: a component is a state machine connected to a graphical element.
- **A flexible system.**
- **One syntax that makes sense with the rest of the language** (2026-12-29): objects with properties and children, readable, without magic.
- **Components used from the code too** (2026-12-29), for example for the emails of a server.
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
		Column { gap = 8, children = [
			Text { value = "Count: {count}" }
			Text { value = "Doubled: {doubled}" }
			Button { text = "+1", onClick = increment }
			Button { text = "Reset", onClick = reset }
		] }
	}
}
```

The article's draft has two differences: `function onMount = () => …` instead of `mount { … }` (§3.3), and children written `- Text { … }` in the braces of their parent (§3.4).

What the draft gets right:

- **The declaration is class-like.** A function-like component (React, Solid, Dioxus) builds its instance and gives its tree in the same body, which is where the rules of hooks come from. The draft separates them, as Svelte does, without tags nor `$`.
- **The tree is already Fa.** `Text { value = "…" }` is an object literal.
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

### 3.4 Children are an ordinary list

Decided by the owner on 2026-12-29. It replaces `- item`, decided on 2026-12-02.

An element is written like an object, and its children like a list, in a property named `children`. The language gains one thing, which has nothing to do with components: [`if` and `for` in every list literal](../documentation/collections/arrays.md#items-chosen-with-if-and-for).

```fa planned
Column { gap = 8, children = [
	Text { value = title }
	if showDetails { Text { value = details } }
	for item in items { ItemRow { item = item } }
] }
```

**No syntax is perfect here, and more search would not find one.** A node of a tree has named fields and one privileged list. Either the list has a name, which is longer to write, or it has none, and a mark must be learned. Every other candidate was a form of the second choice:

| Syntax | For | Against |
| --- | --- | --- |
| **`Column { gap = 8, children = [ … ] }`** (Flutter) | No rule to learn. The same code builds a tree, a menu or a table. Several lists in one element, each with its name. | The word `children` in each container |
| `Column { gap = 8` then `- Text { … }` on a line (the first decision) | One level of indentation, short | A mark for trees only. `--` opens a comment, so a doubled dash drops a child in silence. `children` follows rules of its own. |
| `Column(gap = 8) [ … ]` | Short, and close to SwiftUI and Compose | `rows(gap = 5) [index]` is already a call followed by an index. The arguments of a call are read once, a property is alive. |
| `Column { gap = 8 } [ … ]` | Short, and no conflict: it is always an error today | One more rule, and `} [` in the middle when the properties take several lines |
| A separator between the properties and the children | One pair of braces | `---` opens a block comment. Another sign is still needed in a container without properties: in `Row { title }`, nothing says whether `title` is a property or a child. |
| Tags, as in HTML | The best for text mixed with elements. A closing tag says what it closes. | `<Text>` at the start of an expression opens a generic list, and a line that starts with `<` continues a comparison. A second language inside the first one, for trees only. |

These conflicts were tried on the compiler of 2026-12-29.

What decided it:

- **It is the version with the least magic.** `children` has a type, a default and a name like any property, so `header`, `actions` and `children` follow one rule.
- **It costs little to write.** Most components will be written by an AI, which knows objects and lists already. A person reads them more than they write them, and the name says what the list is.
- **It closes no door.** `Column { … } [ … ]` can be added later without breaking a program. Removing `- item` later would have broken them all.

The indentation needs no syntax: `Row { children = [` … `] }` is an ordinary literal. **The formatter keeps one level** when the last field of a named literal is a list over several lines and the other fields fit on the first line. The rule holds for every type, not for the name `children`.

**`if` and `for` belong to every list**, and not to trees only (asked by the owner on 2026-12-29): a rule for components alone would be a special case.

- They take no dash. In a list, `- 2` on its own line is the number −2 today. Everything between brackets is an item already, so a mark would say nothing.
- Nothing changed meaning. An `if` without an `else` and a `for` were errors in a list, and an `if` with an `else` keeps its value.
- A list literal builds an `Array`, a `Set` or a `Map`, so all of them gain it at once.
- Dart did the same in 2019, for the trees of Flutter: `if (canSave) SaveButton()` and `for (var file in recent) Text(file.name)` in a list. Fa keeps the braces of its blocks, so a block can hold a `let` before its value.
- The cost: `[for file in files { file.name }]` says the same as `files.map((file) => file.name)`. The documentation keeps `map` for a whole collection and `for` for a mixed list.
- Decided by the lead: a block can end with `...list`, and `break` and `continue` can't target such a `for`.

**Text with several styles is a `Paragraph` of `Text` elements** (decided by the owner on 2026-12-29): a bold word is `Text { value = "shipped", fontWeight = "bold" }`. This is the one thing that tags write better, and it needs no rule either. Set aside: strings among the elements, `children: Array<String | Element>`, which would give two ways to write a text and a second kind of child to each renderer.

**`children = todos.map(…)` is a `for` by position.** An element carries the place in the source that wrote it, and equal places are told apart by their order. So the rows of a `map` keep their instances as those of a `for` over the array do, without a rule of their own nor a warning. The first version of this design destroyed them all at each change.

### 3.5 Typed primitives, implemented in the platform's language

Three layers:

| Layer | What it is |
| --- | --- |
| The language | `component`, the lifecycle, the tree. It knows nothing of rendering. |
| A vocabulary | Primitives: components without `render` (`Text`, `Column`, `Button`). Their properties are their contract. |
| A renderer | The implementation of each primitive. To display, it is written in the language of the platform. |

```fa planned
-- Text.fa
export component = {
	property value: String
}
```

```js
// Text.dom.js
export const create = () => document.createElement("span");
export const value = (span, value) => { span.textContent = value; };
```

- The compiler reads the names it expects from the contract: `create`, then one function per property; a container also has `insert` and `remove`. It emits static calls.
- An event is a property holding a function (`onClick`).
- Natively, the same contract gives typed C symbols, without a dynamic value.
- The node that `create` gives never leaves the generated code: no Fa value designates it, so the language needs no opaque type.
- A custom primitive (a JavaScript widget to wrap) is one `.fa` file and one platform file more.
- The implementation of a primitive has the name of its renderer: `Text.dom.js`. The renderer that displays is chosen at build time (§3.13).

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
- The renderer that displays is chosen at build time only. `provide` at the mount point, which allowed a choice at run time, has no use in the first version.
- No imperative call from Fa to the host: focusing or measuring an element goes through a property (`focused = …`) or an event (`onResize = …`).

### 3.6 An element is a value

Decided by the lead on 2026-12-03, as 3.8 to 3.11: the owner asked for the open points of the page to be specified.

An element describes an instance (a component and the values of its properties) and creates one where it is placed. Its type is the name of its component (`Tab`), or `Element` for any element; a union of components is a union type.

- It is an item of a list, given to a property, bound with `let`, returned by a function. Placing it twice creates two instances.
- The properties of an element of a known component can be read, alive (`tab.title`): this is what makes `children: Array<Tab>` useful, and replaces the contexts that compound components need in React.
- It refers to the reactive values its properties read and copies the other locals, like a `derived` value. It can't be stored in a `mutable`, `state` or module-level value, nor compared: a rule by category, not a lifetime analysis.

| Alternative | Why not |
| --- | --- |
| An opaque fragment placed as a whole (Svelte's snippet, Solid's children) | No typed children, no reading of a child's properties: against the decision of 3.4. |
| An element placed at most once (a unique value) | More rules, for a guarantee nothing needs: an element is a description. |
| `Element<Tab>` as the type of a `Tab` element | Longer, and the name of a component is free in a type position. |

### 3.7 A component places the children it received

`children` is a property like the others: an `Array` of an element type, with a default when it can be left out. A component places what it received in its own tree, with the name of the element or with `...children`, as in any list.

- `children` is alive. The component that placed the list follows it **by element**: an element written at a place of a tree is the same element as long as its part of the tree exists (the branch of its `if`, the iteration of its `for`), so no tree is compared.
- A component can declare other lists of elements, and place them where it wants. There is no slot.
- A primitive has only `children`: the platform receives children through `insert` and `remove`.

### 3.8 A `for` in a list of elements follows its collection's own identity

By position for an `Array` or a range, by key for a `Map`, by value for a `Set`, by item for a `Pool`. Rows that keep a state of their own and are removed or reordered go in a `Pool` or a `Map`.

- A nested loop, a function that gives an element and a spread need nothing more: each round adds what identifies it to the places of the elements that it makes.
- It is the rule of reactivity already: a read depends on the path it reads, and a pool's references are stable.
- Rejected for now: a key written in the loop (Exact's `key=t.id`, Svelte's `(item.id)`, React's `key`). It adds syntax for what the choice of the collection already says.
- **Validated by the owner on 2026-12-03, with an iterator of pairs for the rows of an `Array`** (the owner's idea): `for (id, todo) in todos.keyedBy((todo) => todo.id)`. `keyedBy` is a method of arrays, not syntax. Decided by the lead: its name, that two items with the same key stop the program, and that it gives a `Map` instead of an iterator. A `for` of a tree already follows a `Map` by key, so nothing had to recognize the method.

### 3.9 `mutable property`: a property the component can write

It designates a mutable place of the parent, as `use` does; with a default it can be left out, and the instance owns the value.

| Alternative | Why not |
| --- | --- |
| A mark in the element (Svelte's `bind:value`) | A call of a function that `mutates` its argument has no mark in Fa: the declaration says it. One rule for both. |
| A value and a function only (React: `value` and `onChange`) | Still possible, and right for an event; for a field that edits a value it is two properties and a lambda at every use. |
| A `state property` | The place doesn't have to be reactive: being reactive is a property of the place. |

It is an accessor over the place written in the element (a read and a write, evaluated in the parent's scope), not a stored address: nothing dangles when a collection moves its items.

**An element of a collection is not a place here**, decided by the lead on 2026-12-29. An event can remove `rows[2]` while the component that edits it is still on the display, and the write would then stop the program or reach another row. The same holds for the item of a loop, which the element copies. A component that edits a row receives the value and a function. [Accepting the items of a collection by key](tasks/Give%20a%20row%20of%20a%20collection%20to%20a%20mutable%20property.md) is possible later without breaking a program.

### 3.10 `render` holds one expression

One element, or an `if` or a `when` whose branches are elements. Validated by the owner on 2026-12-03 ("ça fait sens pour un component").

- An instance is always exactly one element of the platform: placing, moving or removing a component is one call. With several roots an instance is a range of elements of varying length, sometimes empty, and the generated code keeps track of nested ranges.
- A component stays one unit for its parent: in a `Column` with a `gap`, a component with two roots would count for two children.
- It can be relaxed later without breaking a program; the reverse can't.
- The cost: a component can't give two neighbouring cells to a grid. A function that returns an `Array<Element>`, placed with `...`, does (it has no state of its own).

### 3.11 The rest of a primitive's contract

- `create()` takes nothing; every property function is then called once, in the order of the declarations. One path for the first value and for a change. Rejected: `create(properties)`, which gives two paths to write and to test.
- A mutable property's function receives `set` as a third argument at each call.
- `insert(element, child, before)` also moves; `remove(element, child)`; a part of a tree is built bottom-up and inserted last, removed by its root and destroyed child first.
- `destroy` is optional.
- The types that cross are a closed list (booleans, numbers, strings, unions of literals, enumerations, optionals, objects and tuples and arrays of these, functions over these). A function is a whole property: the compiler gives the platform another one in its place, which it could not do inside an object nor for the argument of a call. A function given to the platform is not `async` and declares no `throws` nor `requires`.
- `fa develop` checks what the platform gives; `fa build` trusts it.
- On `wasm` the same JavaScript files are used, and the loader converts the values (a table of elements, strings decoded from the memory): the conversion is derived from the contract, which is why the contract is declarative. On `native`, one C function per function of the contract (`Text_value`), called like an `@extern` function; a function crosses as a C function pointer and a context.

Known limits: on `native`, a property needs a C type, so no object but a `CStruct` and no array (an enumeration crosses as its `int32_t` position, a union of literals as its literal, since `fontWeight` needs it); two primitives of the same name in one program give the same C symbols. Both wait for the first native renderer.

### 3.12 An application starts with a component

Decided with the owner on 2026-12-29. The entry of an application exports a function (a command, a server) or a component (a user interface):

```fa planned
-- application/main.fa
export component = {
	render {
		Text { value = "Hello, World!" }
	}
}
```

| Alternative | Why not |
| --- | --- |
| A function that calls `display(App {})` | Free, with code before and several roots, but it has the wrong shape for iOS: there the system starts the application and keeps control. |
| A `root` field in `package.fa` | It says the same as `entry`. |

- The root is known when the program is built, and nothing is added to the language.
- The start belongs to the renderer: `start(open, close)` starts the platform and calls `open` when the display is ready, `display(element)` puts the root on it. So the same program starts in a page, in a window or on a phone.
- The root can declare `property arguments: Array<String>`, as an entry function takes `arguments`.
- The limit: one root. Several windows come later.

### 3.13 A renderer is chosen for each target

Asked by the owner on 2026-12-29: what a component becomes depends on the target, and one target can have several renderers. Before, the target alone chose, and the file of a primitive had the name of the target (`Text.web.js`), which left room for one renderer only.

- The `renderer` field of `package.fa` names the renderer, and `overrides` changes it for one target. Each target with a display has a default.
- The file of a primitive has the name of the **renderer**: `Text.dom.js`.
- The vocabulary (`Text`, `Column`) is declared once, [in `std.ui`](#315-the-base-components-are-a-package-in-fa), so any package can provide a renderer for it.
- **A renderer implements the whole vocabulary** (decided by the owner on 2026-12-29), and finds the closest equivalent when it has no exact one: a button of an email does nothing. So a component written with the vocabulary works everywhere, and no renderer documents what it lacks.
- A primitive declared by a package can still lack a file for a renderer that the program uses. It is an error when the program is built, on the primitive: an element typed `Element` hides nothing, since the compiler knows every primitive that the program uses. Decided by the lead.

**On iOS, the default is UIKit**, and SwiftUI can come as a second choice. Both are libraries of Apple and show the same controls. UIKit is a tree of objects that the program creates and changes (`label.text = "…"`), as the DOM is, so the functions of a primitive translate directly. SwiftUI describes the interface from a state and finds what changed, which is what a Fa component does already: each element would need an object that SwiftUI observes, and two systems would follow the same changes. SwiftUI keeps an advantage for what requires it, like the widgets of the home screen.

`ios` is not a target of the compiler yet.

### 3.14 A component can be rendered to a value

Asked by the owner on 2026-12-29, first for the emails of a server. An element is already a value: only a function that turns it into text is missing. `html.render(mail)` creates the instance, reads its tree and destroys it, as §3.3 already said for a page produced at build time.

So there are two kinds of renderers:

| | It displays | It gives a value |
| --- | --- | --- |
| Examples | DOM, UIKit | HTML, plain text |
| Chosen | in `package.fa` | by the call |
| A primitive is | functions that create and update | one function of the element and of its rendered children |
| Written in | the language of the platform | Fa |

- **Written in Fa**, a renderer that gives a value works on Bun and in native programs alike, with one implementation. The rule "platform code for renderers only" keeps its reason: there is no platform here.
- One component gives the HTML and the plain text of an email, and can also be shown in a page for a preview.
- Nothing is added to the language: a function of `std` and a convention of file name (`Text.html.fa`). React and Svelte have the same function for their servers.
- **It comes first in the plan**: it tests components on every engine before any browser, and before updates exist.

Set aside: `- item` in every object, to build any data the way Swift's result builders do. It would give a meaning to a field for its name, `children`. A list with `if` and `for` covers the need with any name.

### 3.15 The base components are a package in Fa

Proposed by the lead and accepted by the owner on 2026-12-29.

```
packages/std/library/
	ui/         Text.fa      Column.fa          Paragraph.fa
	html/       render.fa    Text.html.fa       Column.html.fa
	plainText/  render.fa    Text.plainText.fa  Column.plainText.fa
	dom/        render.js    Text.dom.js        Column.dom.js
```

- **`std` becomes a package like the others**, held by the `fa` binary. Its files are parsed and checked as those of a dependency, and only when a program names them. What needs the platform, like `std.time.sleep`, stays given by the compiler. A name is given by one of the two, never by both.
- **A renderer is a namespace with a `render` function**: `std.html.render(mail)` and `deps.pdf.render(mail)` have the same shape. This is why `html` is not inside `std.ui`.
- **Nothing is added to the prelude.** Most applications have a `Button` of their own, and shadowing a name of the prelude is a warning. The cost is one `use` line in each file of components. A file that has its own `Button` writes `ui.Button { … }`, which already works with an ordinary folder.

Details decided by the lead:

- `Element` is in `std.ui`, with the components that it stands for.
- The files of a renderer are in its own folder, since a package can't write beside `Text.fa`. Those of a primitive declared by a package are beside it. The compiler looks beside the primitive first.
- What makes a folder a renderer is `render.fa`, or `render.js` when it is written for a page. One name for both replaces `dom.js`, whose name depended on the folder.
- The name in `Text.pdf.fa` is the name of the package, not the key that a program gives it in `dependencies.fa`.
- `std.html.escape` is exported: the `Chart.html.fa` of a package needs it.

## 4. No binding of JavaScript code in the language

Fa compiles to JavaScript, but nothing lets a program declare and call JavaScript that Fa did not produce: `@extern` names a C symbol, and is refused on `web` and `node`.

- **The standard library needs nothing.** What needs the platform, like `std.time.sleep`, is known by the checker, and each engine brings its implementation. The rest can be [files in Fa](#315-the-base-components-are-a-package-in-fa).
- **Renderers that display need the platform files of §3.5 only**, read by the build, not by the language.
- **Custom JavaScript** in an interface (wrapping an existing widget) is a primitive of its own.

Two designs were studied and set aside. They are kept here in case a need outside interfaces appears:

- **Typed declarations of members** (ReScript, Kotlin/JS, Dart, TypeScript's `declare`): an `@javascript("name", module = "…")` built-in and a type constructor for a JavaScript object, in `.foreign.fa` files. Sized for reusing class-based libraries, which Fa does not do.
- **A contract and platform files** (the owner's earlier idea; Gleam, PureScript): a `.foreign.fa` file whose functions have no body, implemented by `Name.<target>.js` next to it (then `Name.js`), plus one opaque type for a host value. It adds less, but still a kind of declaration and a type.

## 5. Implementation

The [checker](checker.md#components) turns a component into functions and objects. To render to a value, the IR and the engines learned nothing. To display, tasks gained two operations: one begins at once, and one waits for ever. Decided by the lead on 2026-12-29, unless a line says otherwise.

- **An instance is a call.** Its locals are the cells and the observers, so it owns them together, and an observer [never outlives what it reads](decisions.md#an-observer-reads-places-so-it-cannot-outlive-them). Rendering to a value ends the call at once. To display, the same body is a task that never ends by itself: removing the instance cancels it, and the cancellation runs the cleanups in their usual order.
- **An element is an object with a function for each property**, written where the element is. A property is alive because the component calls this function again.
- **`Element` has one function for each renderer.** The renderers of a program are known, so nothing is chosen while it runs. A component used by two renderers is compiled once for each.
- **Composite components disappear**: only the primitives reach the renderer.
- **`@render(element)`** is what `render.fa` can write and an ordinary function can't: the renderer is the file, so the compiler knows which files implement the primitives. An ordinary function given for each primitive would need a type for "any element", with a test on every node.
- **A renderer is a folder with `render.fa`**, or a package, which names it. The compiler looks for `Text.html.fa` beside the primitive, then beside `render.fa`. A file like this one that is beside neither is `MOD001`.
- **A primitive takes plain values** (§3.11): numbers, texts, enumerations, objects, arrays, functions of these. Every primitive follows the rule, so that a renderer that displays can always be added.

**On a display.**

- **An instance has a number**, and a primitive uses it as the name of its element. [`Element.display.fa`](../packages/std/library/ui/Element.display.fa) holds the tasks, the children and the order of the elements in ordinary maps. It is written in Fa, so the three engines run the same file.
- **A list of elements is computed again as a whole** when what it reads changes, then compared by key with the previous one. An observer for each `if` and each `for` would run less code after a change, but needs ranges of elements that grow and shrink inside each other. An element costs one small object, and the instances below are not touched.
- **The elements that move are as few as possible**: the longest run that kept its order stays in place. In a page, moving an element loses its focus and its scrolling.
- **A renderer that displays can be written in Fa** (`@display`). It was added for the tests, where a renderer prints each operation and shows a useless one. It is the only way to run the same display on the interpreter, on Bun and in native code. A program has at most one, since it decides what an instance is.
- **A function is given once to a primitive.** The one that the platform holds looks up the present function, so a row that moves or changes attaches no listener again. After the end of the element, this function does nothing. One that has to give a value stops the program, since no value would be right. For the same reason, an optional function gives nothing.
- **An element belongs to the place that puts it in the list**: its literal, the call of the function that gives it, or its name. Two calls in the two branches of an `if` are two instances.
- **Only the files of the renderer receive functions to keep.** They hear about the end of an element, and other code does not. So the functions of a renderer that take a function or an element can't be called from outside its folder, `render.fa` apart.
- **A `watch` block that calls a received function follows whether it is `none`**, and not the function: a new one comes each time the parent computes its elements, and calling it only reports an event.
- **`mount` blocks run at the next turn**, once the whole change is on the display.

Rejected: a tree of instances as values, held by the parent. An instance owns observers that refer to its own places, so it can't be moved, and the ownership rules would need an exception. A task already has a place of its own and an end.

**What a component gives to another one.** Three rules keep it small, and none needs a mark in the source:

1. The code of a property only computes. The component reads it when it wants, or never.
2. A function property that gives nothing reports an event. A component can't know what its parent does with it, so a call can change every module value and every place that a component declares. The same effect belongs to the creation of an instance. It answers how the `watch` blocks of an instance show in the code that creates it: a block that runs then can already report an event.
3. A function received by a component is not kept outside it. It holds places of the parent, which ends after the child.

Rejected for 2: writing `mutates` in the type of the property. A `Button` would have to name the places of every program that uses it.

**Known limits.** Two functions of a component can't call each other, as in a block of a function. A literal of an element takes no spread. A block that reads and writes the place of a mutable property is an error (`REA003`) only when the compiler knows this place; otherwise its own change [does not run it again](../documentation/advanced/reactivity.md#when-watch-blocks-run). An object given to a property counts as changed each time its list is computed, [even when it is equal](tasks/Keep%20an%20element%20whose%20values%20did%20not%20change.md). A change of one part of a mutable property writes the whole value, since the element has one function that writes. A page has one root: `std.dom` does not say yet where a second display goes.

**In a page.**

- **No virtual DOM**, no code for the DOM generated by the compiler, no template language.
- **A renderer in JavaScript is a renderer in Fa whose functions have no body.** The same maps, the same keys and the same order serve both. The IR holds the text of each file, and [the JavaScript generator](javascript-output.md#39-a-page) puts it in the script.
- **One script, without an import.** The compiler has no JavaScript parser, so a file of the platform declares each exported function at the start of a line. This makes a missing function an error of the build, and not of the page.
- **The platform starts first**, then the module values are initialized: a system can take control before the program exists.
- **The element shows what the place holds.** The function of a mutable property can write another value than the one of the platform, or none. After each `set`, the library gives the value of the place to the primitive again, [even when it did not change](../conformance/modules/level-6/values-written-by-the-platform/main.fa), so a field never keeps a text that the program refused.
- **The program ends with its page.** Closing it cancels the entry, runs the cleanup functions and leaves the detached tasks where they are: nobody could see what they do.
- **A property of a primitive has a name that JavaScript accepts**, since its function carries it: `class` or `default` is `CMP006` on every target, so one primitive can have a file for each renderer.
- **`fa build` writes the smallest page**: a title, the script and an empty body. The renderer adds the root to it.
- **The base components have no style of their own**, but the direction and the gap of `Row` and `Column`: those of the browser apply. Styles belong to the [vocabulary](#8-open-questions), which is not settled.
- **Checked against a model**: random trees, changed by random events, show in Chromium the tree computed from the documentation.

**The tasks of a component.** Decided on 2026-12-29: the owner approved the rule, the lead chose the rest.

- **A `start` that nothing keeps belongs to the instance**, without a word for it. Everywhere else, such a task runs to its end. In a component, this would leave it with places that are gone, so every program would need the same mark. [The tasks project](../conformance/modules/level-6/tasks-of-components/main.fa) shows the rules on the three engines.
- **The library keeps the task under the number of the instance**, and cancels it before that of the instance. The checker gives it an async function that holds the places of the component, as an event handler does.
- **The places are shared by turns**, like the module values: what the code knew of them ends at each wait. Reserving them for the task, as in a function, would forbid every handler that changes what a task reads.
- **An argument is read at the `start`**, even by a task that the component keeps. A structure that can change needs a written `copy` (`MEM004`), since the place goes on changing.
- **A cleanup function starts its tasks outside the instance**, which is ending. They run to their end with copies, so a component can still send its last message.
- **Rendered to a value, a component runs no task**: it ends before their first turn.

Rejected: a new word such as `start here`, and a task that reserves what it uses. A cleanup function can't cancel a task that its own block started, because it would need to own it. The component keeps the task instead, and [the block replaces it](../conformance/modules/level-6/tasks-of-components/cases/Search.fa).

## 6. Which renderers

| Family | Examples | Renderers to write | Verdict |
| --- | --- | --- | --- |
| The widgets of each system | React Native | five (AppKit, UIKit, WinUI, GTK, Android) | not first: Android goes through JNI, Windows through COM, and a common layout engine is still needed |
| Own drawing on a 2D engine | Flutter, Avalonia, Compose Multiplatform | one | the native renderer |
| The system's webview | Tauri | none more | first |

The order. A target can have several renderers (§3.13), so it says what is written first, not what is possible. The renderers that give a value (HTML, plain text) come before all of them.

1. **The DOM renderer**, needed for the web in any case.
2. **Windows, macOS, Linux, iOS and Android through the system's webview**, with that same renderer: the interface is Fa compiled to wasm (still through LLVM) or to JavaScript, the core of the application is native Fa. Text, input and accessibility are solved there. It is the position of `documentation/README.md`. The known weak point is WebKitGTK on Linux. (From what the lead knows of Tauri 2, not checked again.)
3. **A drawn renderer**, when an application needs it (graphics performance, no webview). The components don't change: this is what the abstract vocabulary is for. A host of native widgets (UIKit, AppKit) stays possible behind the same contract.

On iOS, the default renderer is UIKit once it exists. The DOM renderer in the webview of the system is then another choice for the same target.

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
| The page of an application on `web` | `fa build` writes the smallest one. How a program adds an icon, a style or a font is open. |
| A reference to an element | For what a property or an event can't say. |
| The choice of a renderer at run time | Left out of the first version. |
| The vocabulary itself | Which primitives, which properties; "author, then platform, then default". |
| The test renderer and the test driver | [A renderer that prints each operation](../conformance/modules/level-6/display/) tests the updates on every engine. The operations of §7 come next. |
| Prerendering at build time | `html.render` gives the page. How the DOM renderer then takes over the elements that exist, and whether the compile-time interpreter can run it. |
| Hot reloading | The documentation says reactive state survives a reload; what happens to instances is not specified. |
| The native contract beyond C types | The limits of 3.11. |

## 9. Sources

- [How to design a programming language: the syntax](https://fa-lang.dev/articles/how-to-design-a-programming-language-the-syntax) (the draft, case 4)
- [Impeller's interop toolkit](https://flutter.googlesource.com/mirrors/engine/+/HEAD/impeller/toolkit/interop/), [`impeller.h`](https://api.flutter.dev/impeller/impeller_8h.html), [nimpeller](https://github.com/avaloniaui/nimpeller) (Avalonia's bindings)
- [AccessKit](https://github.com/AccessKit/accesskit), [accesskit-c](https://github.com/AccessKit/accesskit-c)
- [Vello](https://docs.rs/crate/vello/0.12.0)
- SDL3: [supported platforms](https://wiki.libsdl.org/SDL3/SupportedPlatforms/raw), [text input](https://wiki.libsdl.org/SDL3/Tutorials/TextInput), [new features](https://wiki.libsdl.org/SDL3/NewFeatures)
- Exact: [README](https://raw.githubusercontent.com/expo/exact/main/README.md), [an article on its announcement](https://dev.to/devrchancay/expo-exact-a-react-free-framework-is-react-native-dead-4d0a)
