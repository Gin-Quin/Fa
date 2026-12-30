# Components

A **component** is a reusable part of a user interface: some state, the functions that change it, and the tree of elements that shows it.

```fa
use { Button, Column, Text } = std.ui

component Counter = {
	property initial: Integer = 0

	state count = initial
	derived doubled = count * 2

	function increment = () => count += 1

	function reset = () => count = initial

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

A component is not tied to an environment. It describes elements, and a [renderer](#primitives-and-renderers) says what they become: a page in a browser, a view of a phone, or the [HTML of an email](#rendering-to-a-value).

The base components are in [`std.ui`](#the-base-components). Most examples of this page leave out the `use` line.

:::caution
The platform of the `web` target is a page. The other platforms, `ios` and the windows of a computer, have no renderer yet. Everything but the display in a page works on every target, with a renderer [written in Fa](#displaying-with-a-renderer-in-fa).
:::

## The body of a component

A component is declared with the `component` keyword, following the same shape as every other declaration. Its body follows the rules of the [top of a module](/architecture/modules#module-level-values-and-initialization), with three declarations of its own:

| Declaration | Declares |
| --- | --- |
| `property`, `mutable property` | an input, given by the parent |
| `state`, `derived`, `watch` | [reactive](/advanced/reactivity) values and blocks |
| `let`, `mutable`, `function`, `type` | values, functions and types, as in a module |
| `mount` | a block that runs when the component is displayed |
| `render` | the tree of elements |

- The declarations are initialized in order, each time an instance is created. A declaration can read the ones above it: `state count = initial` reads the property `initial`.
- A component only holds declarations. A statement, like a call that prints, goes in a function, a `watch` block or a `mount` block.
- There is no `self`. The names declared in the body are in scope in the whole body, and its functions are closures: `increment` changes `count` directly, and can be given as a value (`onClick = increment`). They can be written in any order, but two of them can't call each other.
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

```fa
component Greeting = {
	property name: String
	property punctuation: String = "!"

	render {
		Text { value = "Hello, {name}{punctuation}" }
	}
}
```

An element gives the properties as an object literal gives its fields, and follows the same rules: a property without a default must be given, and a name that is not a property is an error. As for a field, a default can't read the other names of the component.

```fa
Greeting { name = "Ada" }
Greeting { name = "Ada", punctuation = "?" }
Greeting {} -- error: the property `name` is missing
```

A property is **read-only** in the component, and it is **alive**, like a [`derived`](/advanced/reactivity#derived-values) value that the parent gives: when the expression written in the element reads reactive values, the property changes with them.

```fa
component Page = {
	state user = "Ada"

	render {
		Greeting { name = user } -- `name` follows `user`
	}
}
```

The component can read a property at any time, or never, so its expression **only computes** a value. It is an error when it, or a function that it calls, prints, changes something outside, starts a task or reads a `mutable` module value.

Like every copy, a copy of a property is a plain value: `state count = initial` reads `initial` once, when the instance is created, and doesn't follow it afterwards.

A property can hold a function. This is how a component reports an event:

```fa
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

- A function that gives **no value** reports an event. It can change what the component that wrote it declares, and the values of modules.
- A function that **gives a value**, like `format: (price: Integer) => String`, only computes it, as the expression of a property does.
- A call that reports an event can change any value that a component declares, and any module value, so the compiler forgets what it knew about them. A `for` over such a value refuses the call: loop over a copy, like `for row in copy rows`.
- The component can call the functions it receives, give them to its own elements, and give them as arguments to ordinary functions. Nothing that can last longer than the component keeps them: neither a module-level value, nor a function stored there, nor a [task](/advanced/concurrency) that nothing waits for. `let task = start do { … }` keeps the task, which can read the properties at each of its turns and call the functions. A function kept in a variable can't use what the component received either.
- The cleanup function of a `watch` block of the component can use all of it, and report an event.

An optional function is read into a local value before the call:

```fa
component Card = {
	property title: String
	property onOpen: (() => Void)? = none

	function open = () => {
		let report = onOpen
		if report != none { report() }
	}

	render { Button { text = title, onClick = open } }
}
```

### Mutable properties

A property declared with `mutable` can be written by the component. It designates a place of the parent: reading it reads that place, and writing it changes that place.

```fa
component Field = {
	mutable property value: String

	function clear = () => value = ""

	render {
		Row { children = [
			TextInput { text = value }
			Button { text = "Clear", onClick = clear }
		] }
	}
}

component Form = {
	state name = ""

	render {
		Column { children = [
			Field { value = name } -- typing in the field changes `name`
			Text { value = "Hello, {name}" }
		] }
	}
}
```

- The element must give a mutable **place** that lasts as long as it does: a `state` value, a `mutable` value of the component, a mutable property of the component that writes the element, or a field of one of these (`user.name`). A `let` value, a `derived` value, a read-only property or any other expression is an error.
- An element of a collection, like `rows[index]`, and the item of a loop are not such places: the collection can lose them while the component is on the display. Give the value, and a function that writes it.
- There is no mark in the element, as there is none in the call of a function that [`mutates`](/values/declaring-values#function-parameters) its argument: the declaration of the component says it.
- A mutable property is reactive when its place is: the `watch` blocks and `derived` values that read the place follow a write made by the component.
- A mutable property with a default can be left out: the instance then has a value of its own, initialized with the default. The property of a [primitive](#primitives-and-renderers) can't have one.
- A `mutable use` can't designate a mutable property: write the property itself.
- A change of one part, like `names.push(name)` or `user.name = name`, gives the whole value back to the place: a block that reads another part of it runs again, and a long array is copied. For a large collection, give a function that makes the change where the collection is.

Use a mutable property when the component edits a value of its parent, and a function when it reports an event.

## The tree

The `render` block holds one expression, which gives the element of the component: a component has one root, so its parent places it, moves it and lays it out as one element.

An element is written like an object literal: the name of a component, then its properties between braces. Its children are a property too, a list named `children`:

```fa
Column { gap = 8, children = [
	Text { value = "Name" }
	Text { value = name }
] }
```

A tree has no syntax of its own. Its conditions and its loops are the [`if` and `for` of every list](/collections/arrays#items-chosen-with-if-and-for):

```fa
Column { children = [
	Text { value = title }

	if showDetails { Text { value = details } }

	for item in items {
		ItemRow { item = item }
	}
] }
```

The expression of a `render` block can itself be an `if` or a `when` whose branches are elements:

```fa
component Content = {
	property loading: Boolean

	render {
		if loading {
			Spinner {}
		} else {
			Article {}
		}
	}
}
```

### How the tree changes

The tree is reactive without being built again, and there is no virtual tree to compare:

- When a reactive value changes, only the properties whose expression reads it change. The platform receives a text, a number or a boolean only when it is another one. An object or a collection is given again without being compared.
- In a list of elements, the items of an `if` or a `when` are created when their branch is chosen, and destroyed when another one is.
- A `for` follows its collection the way the collection identifies its items:

| Collection | An instance stays with |
| --- | --- |
| `Array`, a range | its position: when the item at a position changes, the instance there gets the new item; the instances at the end are created and destroyed as the length changes |
| `Map`, like the one that `keyedBy` gives | its key |
| `Set` | its value |
| [`Pool`](/collections/pools) | its item, wherever the others go. After `clear()` or the assignment of another pool, its place |

So the rows of a list that keep a state of their own (a row being edited, an open panel), and whose items are removed or reordered, are kept in a `Pool` or in a `Map`: each row then keeps its instance.

The rows of an `Array` are kept by key with [`keyedBy`](/collections/arrays#common-methods). It gives a `Map` of the items, in the same order, by the keys that its function computes.

```fa
type Todo = { id: Integer, title: String, done: Boolean }

component TodoList = {
	state todos: Array<Todo> = []

	function remove = (id: Integer) => {
		todos = todos.filter((todo) => todo.id != id)
	}

	render {
		Column { children = [
			for (id, todo) in todos.keyedBy((todo) => todo.id) {
				TodoRow { todo = todo, onRemove = () => remove(id) }
			}
		] }
	}
}
```

When the first todo is removed, its row goes away and the others keep their instance. With `for todo in todos`, by position, the last instance would be destroyed and every other one would get the next todo.

There is no key to write in the loop itself: `keyedBy` is a method like the others, and useful outside a tree too. Two items with the same key stop the program.

An element that a function gives belongs to the place of the call: `row(todo)` in this `for` stays with the key of its round. A list that a call computes, like `children = todos.map((todo) => TodoRow { todo })`, has no rounds, so its instances stay with their position, as in a `for` over the array itself.

## Elements

An element is a value. It describes an instance (a component, and the values of its properties), and creates one where it is placed: as the root of a `render` block, or among the children of an element that is itself placed.

| Type | Accepts |
| --- | --- |
| the name of a component, like `Text` | an element of that component |
| `Element`, from `std.ui` | an element of any component |
| a union, like `Tab \| Divider` | an element of one of them |

```fa
let title = Text { value = "Animals" } -- a `Text`
let anything: Element = title
```

- An element is an item of a list, is given to a property, bound with `let`, or returned by a function. Any expression of an element type can stand in a tree: `title`, `row(animal)`.
- The properties of an element whose component is known can be read, and are alive: `title.value`. An `Element` has none.
- Placing an element twice creates two instances, which share nothing. An element that is never placed creates none.
- An element refers to the values that the component declares, and copies the other local values when it is written: the item of a loop, a local value of a function. A `state` or `derived` value declared in a block of the tree ends with this block, so an element can't read it: declare it in the component.
- A value of the component that an element, or a function, already uses can't be moved: write `let other = copy words`.
- An array of the elements of one component is accepted where an `Array<Element>` is expected: `children = names.map((name) => Text { value = name })`.
- A property is read later than the code that writes the element, when an optional value can have changed. So a test around the element says nothing in its properties: name the value first.

```fa
Column { children = [
	if message != none {
		let text = message
		Text { value = text }
	}
] }
```

- An element can't be stored in a `mutable` or a `state` value, nor in a module-level value: it lives in the trees and in the properties of the instance that wrote it. To show one element or another, choose with an `if` or a `when` in the tree.
- Elements can't be compared, printed nor spread: `==` on an element is an error, as on a function.
- A function that returns elements receives functions as a component does: it can give them to these elements.

```fa
function toolbar = (save: () => Void, label: String): Element => Row {
	children = [Button { text = label, onClick = save }]
}
```

## Children

`children` is a property like the others. A component that takes children declares it, with the type of the elements it accepts, and places them in its own tree:

```fa
component Card = {
	property title: String
	property children: Array<Element> = []

	render {
		Column { children = [
			Text { value = title }
			...children
		] }
	}
}
```

```fa
Card { title = "Farm", children = [
	Text { value = "Three cows" }
	Text { value = "Two pigs" }
] }
```

- `...children` adds every element of the list, as a spread does in any list. A `for` over `children` places them one by one.
- `children` is alive, like every property: when an `if` or a `for` of the list changes, the list changes. The component that placed the children follows it by element: the instance of a child lives as long as its element stays in the list, and a child that moves in the list moves on the display.
- Without a default, `children` must be given, like any property.

The type of `children` says which elements are accepted, and gives their properties:

```fa
component Tab = {
	property title: String
	property children: Array<Element> = []

	render {
		Column { children }
	}
}

component Tabs = {
	property children: Array<Tab>

	state selected = 0

	render {
		Column { children = [
			Row { children = [
				for tab, index in children {
					Button { text = tab.title, onClick = () => selected = index }
				}
			] }

			for tab, index in children {
				if index == selected { tab }
			}
		] }
	}
}
```

Here, a child of `Tabs` that is not a `Tab` is an error, and `Tabs` reads the `title` of each tab to draw its bar.

There is no slot. A component that needs other parts from its parent takes them as other properties: an element, a list of elements, or a function that returns an element when the part depends on a value.

```fa
component AnimalList = {
	property header: Element
	property actions: Array<Element> = []
	property row: (animal: Animal) => Element
	property animals: Array<Animal>

	render {
		Column { children = [
			header
			Row { children = actions }

			for animal in animals {
				row(animal)
			}
		] }
	}
}
```

```fa
AnimalList {
	header = Text { value = "Animals" }
	actions = [Button { text = "Add", onClick = add }]
	row = (animal) => Text { value = animal.name }
	animals = farm.animals
}
```

## Mounting

Creating an instance and displaying it are two moments. [Rendering to a value](#rendering-to-a-value) creates the instance, reads its tree and destroys it, without ever displaying it.

A `mount` block runs when the component is displayed. Like a `watch` block, it can end with a cleanup function, which runs when the component is removed from the display:

```fa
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

Use a `watch` block for what follows values, and a `mount` block for what needs the component on a display: a sound, a timer, a subscription to the platform. A `watch` block runs when the instance is created, so it also runs when the component is rendered to a value.

The `mount` blocks of a tree run once its elements are on the display, a child's before its parent's. They run after the code that made the elements appear, as a pending `watch` block does. Their cleanups run before the elements are removed. A component that is removed before its `mount` block could run never runs it.

What a `mount` block reads is not followed: it runs once. It can change what the component declares.

## Tasks

A task started in the code of a component belongs to its instance: it can read and change what the component declares, and it is cancelled when the component is removed.

```fa
use { Button, Column, Text } = std.ui

component Profile = {
	property id: Integer

	state name: String? = none

	async function load = (): Void => {
		name = await loadProfile(id)
	}

	mount { start load() }

	render {
		Column { children = [
			Text { value = name ?? "Loading…" }
			Button { text = "Load again", onClick = () => do { start load() } }
		] }
	}
}
```

If this component is removed while it loads, `load` stops at its `await` and never writes `name`. Each instance has its own tasks, so a list whose rows load something needs nothing more.

- **The tasks of a component take turns**, like [those that share module-level values](/advanced/concurrency#tasks-and-references). Each turn sees the current values, and an event handler can change them during any wait. So after an `await`, what the compiler knew about them is forgotten, and a loop over one of them can't wait in its body (`REF012`): loop over a copy.
- **Arguments are read at the `start`.** In `start show(name)`, the task keeps the name of that moment. A function that names `name` itself reads the current one. An array or an object that can change needs a written copy: `start save(copy rows)` (`MEM004`).
- **The variables of a handler are copied**, the item of a loop included, since the handler ends before its task. The task can't change them (`REF021`), and can't use one that [can't be copied](/advanced/memory-management#copies-moves-unique-values-and-shared-handles) (`MEM003`).
- **Errors are handled in the task**, as in any task that isn't kept.
- **Cancelling happens at a wait.** A task that removes its own component goes on until its next `await`.

A component can also keep a task, and cancel it. Here, each change of the text replaces the search that runs:

```fa
use { Column, Text, TextInput } = std.ui
use { sleep } = std.time

component Search = {
	state text = ""
	state results: Array<String> = []
	mutable search: Task<Void>? = none

	async function find = (title: String): Void => {
		await sleep(200) -- the person may still be typing
		results = await searchBooks(title)
	}

	watch {
		search?.cancel()
		search = start find(text)
	}

	render {
		Column { children = [
			TextInput { text }
			for title in results { Text { value = title } }
		] }
	}
}
```

Two kinds of tasks outlive the component, and can't use its values:

- One started by a function declared outside the component. Call such a function to send something that must arrive even when the person leaves the screen.
- One started by a cleanup function, which runs when the component ends.

A component that is [rendered to a value](#rendering-to-a-value) runs no task: it ends before any of them could begin.

## Starting an application

An application with a user interface has a component as its [entry point](/architecture/modules#the-entry-point), instead of a function:

```fa
-- application/main.fa
use { Button, Column, Text } = std.ui

export component = {
	state count = 0

	render {
		Column { children = [
			Text { value = "Total: {count}" }
			Button { text = "+1", onClick = () => count += 1 }
		] }
	}
}
```

```bash
fa build --target=web  # <-- write build/web/index.html and its script
```

The root can declare `property arguments: Array<String>`, to receive the command-line arguments as an entry function does. A page has none. Its other properties need a default, since nothing gives them.

The [renderer of the target](#choosing-a-renderer) displays the root: in the page, in a window or on the screen. The program starts in this order:

1. The renderer starts the platform.
2. When the display is ready, the module-level values are initialized.
3. The instance of the root is created, then displayed.
4. The `mount` blocks run.

When the application closes, the cleanups of the `mount` blocks run, the instances are destroyed, then the module-level values. In a page, the tasks that nothing waits for don't end first, as they do in a program: they stop where they are. A page closes when the person leaves it. If the browser keeps it to show it again, the program goes on as it was.

## Rendering to a value

A component can also be rendered from the code, to HTML or to plain text. This is how a server writes an email:

```fa
-- library/WelcomeMail.fa
use { Column, Heading, Link, Text } = std.ui

export component = {
	property name: String
	property orders: Array<Order>

	render {
		Column { children = [
			Heading { value = "Welcome, {name}" }

			for order in orders {
				Text { value = "{order.title}: {order.price}" }
			}

			Link { text = "Your account", url = "https://example.com/account" }
		] }
	}
}
```

```fa
use { html, plainText } = std

let mail = WelcomeMail { name = user.name, orders = orders }

send(user.email, html.render(mail), plainText.render(mail))
```

`render` takes an element and gives a `String`. It creates the instance, reads its tree once, then destroys it:

- `state` and `derived` values have their initial value, and each `watch` block runs once, when its instance is created. The `mount` blocks don't run. A `watch` block of a child can report an event to its parent: the properties of the elements after this child see the change, but the `if` and the `for` of its list are read before the children are created.
- It doesn't wait: load the data first, with `await`, and give it to the properties.
- The primitives escape the text that they receive, so a name can't add tags to the page.
- Rendering the same element twice creates two instances.

It works on every target, native programs included. The same component can be shown in a page and sent by email.

## Primitives and renderers

A component without a `render` block is a **primitive**: an element that a renderer knows. Its properties are its contract.

```fa
-- ui/Text.fa, in the standard library
export component = {
	property value: String
	property fontWeight: "normal" | "bold" = "normal"
}
```

A **renderer** implements primitives, one file for each. There are two kinds:

| | It displays | It gives a value |
| --- | --- | --- |
| Examples | `dom`, `uikit` | `html`, `plainText` |
| Its elements | are created once, then updated | are read once |
| Chosen | [for the target](#choosing-a-renderer), in `package.fa` | by a call, like `html.render(mail)` |
| Written in | the language of the platform: `Text.dom.js`, or [Fa](#displaying-with-a-renderer-in-fa) | Fa: `Text.html.fa` |

### The base components

`std.ui` holds the primitives that every renderer implements (`Column`, `Text`, `Button`, `TextInput`). They are not the elements of one platform: this is what lets one program run on the web and natively. When a primitive has no exact equivalent, the renderer chooses the closest one: `html` writes a button that does nothing, and `plainText` writes its text.

They are not in the [prelude](/architecture/modules#prelude), because many applications have a `Button` of their own. A file that needs both can name the namespace:

```fa
-- Button.fa
use { ui } = std

export component = {
	property text: String
	property onClick: () => Void

	render {
		ui.Button { text = text.toUpperCase(), onClick = onClick }
	}
}
```

### The files of a renderer

The file that implements a primitive has the name of the primitive, then the name of the renderer. A renderer has a folder in the standard library, or a package of its own, which gives it its name:

| Folder or package | Its files |
| --- | --- |
| `html`, in `std` | `render.fa`, `Text.html.fa`, `Column.html.fa` |
| `dom`, in `std` | `render.js`, `Text.dom.js`, `Column.dom.js` |
| the package `pdf` | `render.fa`, `Text.pdf.fa`, `Column.pdf.fa` |

A renderer that gives a value is called the same way wherever it comes from: `html.render(mail)`, or `deps.pdf.render(mail)`.

A folder of a package can be a renderer too: what makes one is its `render.fa`, or its `render.js` when it is written in JavaScript.

A package can declare other primitives, and implements them beside their declaration: `Chart.fa`, `Chart.dom.js` and `Chart.html.fa`. The compiler looks for a file beside the primitive, then in the renderer. Fa code can't name these files: only their renderer calls them. Each primitive that a program uses needs a file for each renderer of this program. A missing file is an error when the program is built.

### Text with several styles

A `Paragraph` holds the parts of a text, which follow each other and wrap together. Each part with its own style is a `Text`:

```fa
Paragraph { children = [
	Text { value = "Your order has " }
	Text { value = "shipped", fontWeight = "bold" }
	Text { value = "." }
] }
```

The spaces are those of the strings: nothing is added between two parts.

### Choosing a renderer

Each target with a display has a renderer by default. The [`renderer`](/architecture/configuration#renderer) field of `package.fa` chooses another one, given by Fa, by a dependency or by a folder of `library/`:

| Target | Default | What it is |
| --- | --- | --- |
| `web` | `dom` | the elements of the page |
| `ios` | `uikit` | the views of the system |

A target without a default needs the field to build an application whose entry is a component. The renderer that displays is chosen when the program is built, never while it runs.

### Giving a value

For a renderer that gives a value, a primitive is a function. It receives the element, and the values of its children when the primitive has some:

```fa
-- Text.html.fa
use { escape } = std.html
use { Text } = std.ui

export function = (text: Text): String => {
	let content = escape(text.value)
	if text.fontWeight == "bold" {
		"<b>{content}</b>"
	} else {
		"<span>{content}</span>"
	}
}
```

```fa
-- Column.html.fa
use { Column } = std.ui

export function = (_column: Column, children: Array<String>): String =>
	"<div>{children.join("")}</div>"
```

The renderer itself is the function of `render.fa`. `@render` creates the instance of an element and gives what these functions make of it. Only this file can write it:

```fa
-- render.fa
use { Element } = std.ui

export function = (element: Element): String => @render(element)
```

All the functions of a renderer give the type of this one, which doesn't have to be a `String`: a renderer that gives an `Array<String>` receives an `Array<Array<String>>` for the children. A function property, like `onChange`, is not called.

### Displaying

A renderer that displays implements a primitive in the language of the platform:

```js
// Text.dom.js
export const create = () => document.createElement("span");
export const value = (span, value) => {
	span.textContent = value;
};
export const fontWeight = (span, fontWeight) => {
	span.style.fontWeight = fontWeight;
};
```

The element of the platform never becomes a Fa value. What a component needs from the platform goes through a property (`focused = true`) or through a function it gives (`onResize = …`).

The renderer itself has two functions, in its `render.js`:

| Function | Role |
| --- | --- |
| `start(open, close)` | starts the platform, calls `open` when the display is ready, and `close` when it goes away |
| `display(element)` | puts the element of the root on the display |

```js
// render.js
let shown;

export const start = (open, close) => {
	addEventListener("pagehide", (event) => {
		if (!event.persisted) close();
	});
	open();
};

export const display = (element) => {
	if (shown) shown.replaceWith(element);
	else document.body.append(element);
	shown = element;
};
```

`display` is called again when the element of the root changes. The platform can keep control after `start`, as iOS does: the program only runs when the platform calls it.

The compiler puts these files in the script of the program. It reads the names that they export, and nothing else:

- An exported function is declared at the start of a line, outside a comment, by `export const name = …` or `export function name`.
- A file imports nothing, and has no `export default` nor `export { … }`.
- What a file declares without `export` stays its own.

### The functions of a primitive

The file of a primitive, for a renderer that displays, exports these functions. Below, *element* is the element of the platform that `create` gave.

| Function | Called |
| --- | --- |
| `create()` | when an instance is created; it returns the element |
| `name(element, value)`, one per property, named like it | once after `create`, with the first value, then each time the value changes |
| `name(element, value, set)`, for a mutable property | the same; the platform calls `set(newValue)` to write the place |
| `insert(element, child, before)` | to add a child, or to move one that is already there; `before` is the child it goes before, or nothing to go last |
| `remove(element, child)` | to take a child out |
| `destroy(element)` | when the instance is destroyed |

- `insert` and `remove` are required when the primitive declares `children`, and are not used otherwise. `children` has no function of its own.
- `destroy` is optional: a file whose elements need no cleanup doesn't export it.
- A property of a primitive can't be named `create`, `insert`, `remove` or `destroy`, nor be a word that JavaScript keeps for itself, such as `class`.
- A `child` is always the element of another primitive of the same renderer: the components that have a `render` block leave nothing on the platform.
- Only `children` holds elements in a primitive: another property of an element type is an error at its declaration.

The calls are made in this order:

1. `create`, then the function of each property, in the order of their declarations.
2. `insert` for each child, in order. Each child is complete (its own properties set, its own children inserted) before it is inserted.
3. The element is inserted in its parent.

When a part of a tree goes away, its root is taken out of its parent with `remove`, then `destroy` is called for each element of the part, a child before its parent.

All these functions are called on the thread that owns the tree.

### The values that cross

A property of a primitive has one of these types. The file receives the value as the JavaScript target represents it:

| Type | In JavaScript |
| --- | --- |
| `Boolean` | a boolean |
| `Integer`, `Float`, and the other [numbers](/values/numbers) | a number; a `BigInt` for the sized integers of 64 bits and more |
| `String` | a string |
| a union of literals, like `"start" \| "center" \| "end"` | the literal |
| an [enumeration](/types/enumerations) | the number of its member |
| `T?` | the value, or `undefined` for `none` |
| an object or a tuple of these types | an object with the same fields; an array |
| an `Array` of these types | an array; a `Uint8Array` for [`Bytes`](/values/bytes) |
| a function whose parameters and result have these types, or an optional one that gives nothing | a function |
| `Array` of an element type | only for `children`, through `insert` and `remove` |

Any other type is an error at the declaration of the primitive. A function can't be a part of an object or of an array, nor a parameter of another function.

- A value given to a function of the file is valid during the call: the file copies an array or an object it keeps.
- A function is given once, and stays valid until `destroy`: calling it always runs the function that the property holds at this moment. An optional one is given again when it becomes `none` or stops being it. After `destroy`, a call of a function that gives nothing does nothing, and a call of one that has to give a value stops the program.
- A function property of a primitive can't be `async` nor take a variable number of arguments, and can't declare `throws` nor `requires`: the platform could neither wait for it, handle its errors, nor provide what it needs.
- The platform calls a function with arguments of the types of its parameters; a `null` is read as `none`. The arguments are copied, so the platform can change its own later. The call is a [callback called by the platform](/advanced/reactivity#when-watch-blocks-run): the pending `watch` blocks run before it returns, and the display is up to date. A task that never waits for anything but its [turn](/advanced/concurrency#letting-other-tasks-run) goes on later: the browser gets its turn every few milliseconds.
- A call made while the program runs, such as an event that `remove` causes, waits until the display is up to date. A function that gives a result is called at once. An error that stops the program in either one ends the page.
- `fa develop` (planned) checks the values that the platform gives (the arguments of a function, the value given to `set`), and stops the program with the name of the primitive and of the property when one has the wrong type. `fa build` trusts them.

A primitive with a mutable property receives the function that writes it:

```fa
-- TextInput.fa
export component = {
	mutable property text: String
	property onSubmit: () => Void = () => {}
}
```

```js
// TextInput.dom.js
export const create = () => document.createElement("input");
export const text = (input, text, set) => {
	if (input.value !== text) {
		input.value = text;
	}
	input.oninput = () => set(input.value);
};
export const onSubmit = (input, onSubmit) => {
	input.onkeydown = (event) => {
		if (event.key === "Enter" && !event.isComposing) onSubmit();
	};
};
```

Call `set` from an event of the platform. The function of the property is then called with the value that the place holds in the end: a `watch` block can have refused the one that the platform gave, and the element must not show it any more. A value given to `set` while the function of its own property runs is written, but doesn't call this function again.

### Displaying with a renderer in Fa

A renderer that displays can also be written in Fa. This suits a display that is not a platform, such as a test that records each operation or a drawing in a terminal. It works on every target. A program has one renderer that displays, whatever its language.

Its `render.fa` exports an async function, and `@display` puts an element on the display until the task ends:

```fa
-- render.fa
use { Element } = std.ui

export async function = (element: Element): Void => {
	await @display(element, (shown) => console.log("display {shown}"))
}
```

An element of the platform is a number here. The compiler gives a new one to each primitive, and the renderer finds what it needs with it. `@display` calls its second argument with the number of the root, then with another one when the root changes.

The file of a primitive exports a namespace with [the same functions](#the-functions-of-a-primitive). Each one receives the number first, `create` included:

```fa
-- Text.trace.fa
export namespace = {
	function create = (element: Integer) => {
		console.log("{element} = Text")
	}

	function value = (element: Integer, value: String) => {
		console.log("{element}.value = {value}")
	}

	function fontWeight = (
		_element: Integer
		_fontWeight: "normal" | "bold"
	) => {}
}
```

```fa
-- Column.trace.fa
export namespace = {
	function create = (element: Integer) => {
		console.log("{element} = Column")
	}

	function gap = (_element: Integer, _gap: Integer) => {}

	function insert = (element: Integer, child: Integer, before: Integer?) => {
		console.log("{element}: insert {child} before {before}")
	}

	function remove = (element: Integer, child: Integer) => {
		console.log("{element}: remove {child}")
	}
}
```

The file of a primitive can keep a function that it receives until `destroy`, in a module-level value of the folder. Only the files of the renderer can do this: any other code that calls a function of the folder with a function or an element is an error, since the component could end first. `render.fa` itself is what the program calls.

The program starts the display as any other task, and ends it with `cancel()`. A program can have several displays, which share the module-level values:

```fa
let first = start trace.render(Page {})
let second = start trace.render(Page {})
await Task.yield()
first.cancel() -- the second one stays
```

The end of a display runs the cleanups of its components, which can change module-level values. So in a program with a renderer that displays, the end of a task has the effect of an `await` on them: the code after it takes its references again, and checks their values again.

### Native targets

:::note
Planned: no native renderer is written yet, except in Fa.
:::

The contract is the same on every target; only the language of the implementation changes.

- **`wasm`**: the program is loaded by JavaScript, and uses the same files as `web` (`Text.dom.js`). The loader converts the values between the memory of the program and JavaScript.
- **`native`**: each function is a C function named after the primitive and the function (`Text_create`, `Text_value`, `Column_insert`), provided by a library of [`build.link`](/architecture/configuration#build), and called like an [`@extern`](/advanced/foreign-code#declaring-c-functions) function:

| In the contract | In C |
| --- | --- |
| the element | `void *` |
| a property | a parameter of its [C type](/advanced/foreign-code#c-types); a `String` is received as a `const char *`, valid during the call, an enumeration as an `int32_t`, the position of its member in the declaration, and a union of literals as the type of its literals |
| a function | two parameters: a C function pointer, and a `void *` context that the platform gives back as the first argument of each call |
| `set`, for a mutable property | the same two parameters |

A property whose type has no C type (an object that is not a [`CStruct`](/advanced/foreign-code#cstruct), an array) can't be implemented natively: declaring it is an error when the program is built for `native`.

:::implementation
## Implementation details

The [design record](../../design/components.md#5-implementation) holds the reasons. The points marked *planned* need another platform.

- **Lowering**: the checker and the lowering turn a component into the existing forms, so the engines learn no concept. An instance is a call: a function whose locals are what the component declares. Rendered to a value, its result is what the renderer makes of its tree. On a display, the same body is a task, which waits until the instance goes away.
- **Order**: the declarations run in the order of the source. A function is declared just before the first statement that needs it, so it can be named above its declaration.
- **Elements**: an element is an object with one function for each property, which computes its value in the code that wrote the element. The element refers to the places at the top of the component, and copies the others. An `Element` has one function for each renderer of the program, which creates the instance.
- **Properties**: in the component, a property is a `derived` value that calls the function of the element. The functions of a component that hold its places are lent: the checker refuses to keep them where they could last longer than it.
- **Mutable properties**: an element also has a function that writes the place, in the code that wrote the element.
- **Events**: a function property without a result has an effect of its own, "events": it changes every module value and every place that a component declares. Creating an instance has this effect too, since its `watch` blocks can call such a function.
- **Composite components** disappear at compile time: only the primitives reach the renderer, through static calls to the functions of their file. A component has one function for each renderer that the program calls.
- **Instances on a display** have a number. [`Element.display.fa`](../../packages/std/library/ui/Element.display.fa), in the standard library, holds their tasks, their children and the order of their elements. It moves as few elements as possible.
- **A list of elements** is one `watch` block, which computes the list again when what it reads changes. Each element has a key: the place in the source that wrote it, called the function that gives it or named it, after the position, the key or the value of each round of a `for` around it. The instances of the keys that stay are kept, and receive the new element. No tree is compared, and a component below the list runs again only for a property that changed.
- **JavaScript**: the script of a page holds the text of each file that the program uses, in a function that returns the exported ones. The compiler has no JavaScript parser: it reads the lines that begin with `export` or `import`. The elements of the page are in a map, by the number of their instance. An event starts a task, and gives the turns of the program until nothing is ready.
- **WebAssembly** (*planned*): the loader keeps a table of the elements of the platform, and the program holds their indices. It decodes the strings from the memory of the program, and wraps each function given to the platform so that it calls back into the program.
- **Native** (*planned*): one typed C symbol per function of the contract. No dynamic value crosses the boundary. A function given to the platform is a generated function without captures, and its context.
:::
