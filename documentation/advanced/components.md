# Components

A **component** is a reusable part of a user interface: some state, the functions that change it, and the tree of elements that shows it.

```fa planned
component Counter = {
	property initial: Integer = 0

	state count = initial
	derived doubled = count * 2

	function increment = () => count += 1

	function reset = () => count = initial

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

A component is not tied to an environment. It describes elements, and a [renderer](#primitives-and-renderers) displays them: the same component runs in a browser, in a native application or in a test.

:::caution
Components are specified, but not implemented yet, and some parts are still open: they are marked on this page. Its code blocks are not checked by the compiler.
:::

## The body of a component

A component is declared with the `component` keyword, following the same shape as every other declaration. Its body follows the rules of the [top of a module](/architecture/modules#module-level-values-and-initialization), with three declarations of its own:

| Declaration | Declares |
| --- | --- |
| `property` | an input, given by the parent |
| `state`, `derived`, `watch` | [reactive](/advanced/reactivity) values and blocks |
| `let`, `mutable`, `function`, `type` | values, functions and types, as in a module |
| `mount` | a block that runs when the component is displayed |
| `render` | the tree of elements |

- The declarations are initialized in order, each time an instance is created. A declaration can read the ones above it: `state count = initial` reads the property `initial`.
- There is no `self`. The names declared in the body are in scope in the whole body, and its functions are closures: `increment` changes `count` directly, and can be given as a value (`onClick = increment`).
- A component has at most one `render` block. A component without one is a [primitive](#primitives-and-renderers).

## Instances

An element of a tree, like `Counter { initial = 5 }`, creates an **instance** of the component: its own state, its own `derived` values and its own `watch` blocks. Two elements of the same component share nothing.

An instance is not a value:

- it can't be stored in a variable, copied, moved or compared;
- it belongs to its parent in the tree, and is destroyed with it;
- its `watch` blocks live as long as it does: they are stopped, and their [cleanup](/advanced/reactivity#cleanup) runs, when the instance is destroyed.

This is the difference with a [type](/values/objects):

| | A type | A component |
| --- | --- | --- |
| Is | the shape of values | a description of instances |
| An instance | is a value: copied, moved, compared | is not a value: it lives at one place of a tree |
| Its members | are read through `self` in a method | are the names of the body |
| Created | by an object literal, anywhere | by an element, in a tree |

## Properties

A property is an input of the component. It is declared like a field: `property name: Type` must be given, `property name: Type = default` can be left out.

```fa planned
component Greeting = {
	property name: String
	property punctuation: String = "!"

	render {
		Text { value = "Hello, {name}{punctuation}" }
	}
}
```

An element gives the properties as an object literal gives its fields, and follows the same rules: a property without a default must be given, and a name that is not a property is an error.

```fa planned
Greeting { name = "Ada" }
Greeting { name = "Ada", punctuation = "?" }
Greeting {} -- error: the property `name` is missing
```

A property is **read-only** in the component, and it is **alive**, like a [`derived`](/advanced/reactivity#derived-values) value that the parent gives: when the expression written in the element reads reactive values, the property changes with them.

```fa planned
component Page = {
	state user = "Ada"

	render {
		Greeting { name = user } -- `name` follows `user`
	}
}
```

Like every copy, a copy of a property is a plain value: `state count = initial` reads `initial` once, when the instance is created, and doesn't follow it afterwards.

A property can hold a function. This is how a component reports an event:

```fa planned
component Toggle = {
	property label: String
	property onChange: (checked: Boolean) => Void

	state checked = false

	function flip = () => {
		checked = not checked
		onChange(checked)
	}

	render {
		Button { text = label, onClick = flip }
	}
}
```

:::note
A property that the component can write, to change a value of its parent, is not specified yet.
:::

## The tree

The `render` block gives the element of the component. An element is the name of a component followed by braces, written like an object literal: its properties are given with `name = value`.

Inside the braces, a line that starts with `-` adds a **child**:

```fa planned
Column {
	gap = 8

	- Text { value = "Name" }
	- Text { value = name }
}
```

`- item` appends to the list being built, so it is also written inside the `if`, `for` and `when` of a tree:

```fa planned
Column {
	- Text { value = title }

	if showDetails {
		- Text { value = details }
	}

	for item in items {
		- Row { item = item }
	}
}
```

The children fill the `children` property of the element, which its component declares with the type of the elements it accepts: with `property children: Array<Tab>`, a child that is not a `Tab` is an error.

There is no slot: a component that needs a part of its tree from its parent, with parameters, takes a property that holds a function.

:::caution
`--` starts a comment: a doubled dash turns a child into a comment. The compiler warns about a comment of a tree that reads like an element.
:::

The tree is reactive without being built again. When a reactive value changes, only the properties whose expression reads it change; a part of the tree inside an `if`, a `for` or a `when` is created and destroyed when its condition or its list changes. There is no virtual tree to compare.

:::note
The type that accepts any element, and the way a component places the children it receives in its own tree, are not specified yet.
:::

## Mounting

Creating an instance and displaying it are two moments. A renderer that produces a page at build time creates the instance, reads its tree and destroys it, without ever displaying it.

A `mount` block runs when the component is displayed. Like a `watch` block, it can end with a cleanup function, which runs when the component is removed from the display:

```fa planned
component Player = {
	property track: String

	mount {
		startPlayback(track)

		() => stopPlayback() -- cleanup: runs when the component is removed
	}

	render {
		Text { value = "Playing {track}" }
	}
}
```

Use a `watch` block for what follows values, and a `mount` block for what needs the component on a display: a sound, a timer, a subscription to the platform. A `watch` block runs when the instance is created, so it also runs at build time.

## Primitives and renderers

A component without a `render` block is a **primitive**: an element that the platform draws. Its properties are its contract.

```fa planned
-- Text.fa
component Text = {
	property value: String
}
```

A primitive is implemented for each [target](/architecture/packages) by a file next to it, written in the language of the platform. It exports `create`, which gives the element of the platform, and one function per property, named like it, which receives that element and the value:

```js
// Text.web.js
export const create = () => document.createTextNode("");
export const value = (node, value) => {
	node.data = value;
};
```

| Function | Called |
| --- | --- |
| `create` | when an instance is created |
| one per property | with the value of the property, then each time it changes |
| `insert`, `remove` | for a primitive that has children, when a child is added or removed |

- The file of a primitive `Text` for the target `web` is `Text.web.js`; without it, `Text.js` is used by every JavaScript target. A primitive without an implementation for the target being built is an error where it is used.
- A **renderer** is the set of these implementations for one target. It is chosen when the program is built, by its target.
- The element of the platform never becomes a Fa value. What a component needs from the platform goes through a property (`focused = true`) or through a function it gives (`onResize = …`).

Components are written with a **vocabulary** of primitives that every renderer can implement (`Column`, `Text`, `Button`), not with the elements of one platform: this is what lets one program run on the web and natively.

:::note
The rest of the contract (destroying an element, the values an event gives, the functions of a native target) will be specified with the first renderer.
:::

:::implementation
## Implementation details

Nothing is implemented yet. The design record is `design/components.md`; this section gives the direction.

- **Lowering**: the analyzer lowers a component to the existing forms. An instance is a scope: its `state` values are cells, its `derived` values and `watch` blocks are the nodes of [reactivity](/advanced/reactivity), destroyed with the scope. The interpreter and the two backends learn no concept.
- **Instances**: an instance is owned by its parent's instance, and never moves: the nodes of its `watch` blocks hold the addresses of its cells.
- **Properties**: a property whose expression reads no reactive place (the analyzer knows it) is a plain value. Otherwise it is a derived value computed in the scope of the parent.
- **Composite components** disappear at compile time: only the primitives call the renderer, through static calls to the functions of their file.
- **Dynamic regions**: an `if`, a `for` or a `when` of a tree is a `watch` block that creates and destroys instances.
- **No virtual tree**, and no code for one platform generated by the compiler: a primitive's file is the only code that touches the platform.
- **JavaScript**: the file of a primitive is a module, imported by the modules that use the primitive.
- **Native and WebAssembly**: the same contract gives one typed C symbol per function. No dynamic value crosses the boundary.
:::
