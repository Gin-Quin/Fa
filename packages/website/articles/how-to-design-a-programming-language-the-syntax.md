# How to design a programming language: the syntax

A bad syntax costs a programming language a lot. The learning curve is longer, developers spend more time typing “useless” characters, and debugging is more complicated.

When I specified the syntax of Fa, I had two objectives:

- invent a syntax that answers real-world problems,
- invent a syntax that is easily readable, usable, and without ambiguities.

“This one reads better” is an opinion, and opinions don't settle design discussions. The need for a benchmark that gives a score to a syntax quickly became clear.

This article is the first of the series *How to design a programming language*. It describes the method I invented to compare the syntaxes of different languages, then applies it to Fa, TypeScript, Go and Rust, and to four user interface frameworks: React, Svelte, Flutter and Dioxus.

## What makes a good syntax?

1. **Don't use too many special characters.** The more special characters there are, the harder the language is to understand.
2. **Don't be ambiguous.** Remove every special character, and a program becomes unreadable: they are necessary to remove ambiguity.
3. **Keep special characters coherent.** Ideally, one special character is used for one and only one task. There are not that many characters on a keyboard, though, so some of them will end up with several usages.
4. **Be concise.** The fewer characters needed, the better the syntax.
5. **Don't use abbreviations.** It's difficult for newcomers to guess the meaning of an abbreviation. Only the few that entered the developers' lingua should be allowed.

These rules pull against each other. The first one asks for fewer special characters and the second one needs them; the fourth one asks for short code and the fifth one forbids the easiest way to get it. A good syntax is a balance, and a balance can be weighed.

## A formula for readability

Let's invent a formula that calculates the readability from these rules. Five numbers are measured on a piece of code:

| Measure | What is counted |
| --- | --- |
| **Characters** | the total count of characters |
| **Lines** | the total count of lines |
| **Punctuation** | the total count of special characters |
| **Operators** | the count of distinct special characters, once for each of their meanings |
| **Abbreviations** | the total count of abbreviations |

They are combined into one score:

:::formula
**Complexity** = Characters +&nbsp;4&nbsp;×&nbsp;Lines +&nbsp;4&nbsp;×&nbsp;Punctuation +&nbsp;10&nbsp;×&nbsp;Abbreviations +&nbsp;10&nbsp;×&nbsp;Operators

**Readability** = :fraction[10,000 / Complexity]
:::

A special character weighs four times as much as a letter, because it is decoded rather than read. It doesn't weigh more, because punctuation also helps: a language without any would be unreadable. An operator and an abbreviation weigh ten, because they have to be learned before they can be read at all.

**Operators** is where the third rule lives. In TypeScript, `:` gives a type to a name in `text: string` and a value to a field in `{ done: false }`: one character, two meanings, two operators. A language that reuses the same character for unrelated tasks pays for each of them.

The score of one piece of code means nothing alone. What matters is the **ratio** between the scores of two pieces of code that do the same job. In the tables below, the Fa version is the reference: its ratio is always 1x. A version at 0.8x is 20% less readable than the Fa one, and a version above 1x is more readable. The best result of each line is in bold.

## The rules of the measurement

A score is only worth something when anyone can compute it again and get the same number. These are the rules I follow:

- **The same job, in the idiom of each language.** Every version of a case does the same thing with the same names. The first three cases were compiled and run in the four languages, and print the same results. The components of the fourth case were checked by the compiler of their framework, except the Fa one, whose syntax is still a draft.
- **Standard formatting.** The code is formatted by the standard tool of its language (`fa format`, `bun fmt`, `gofmt`, `rustfmt`, `dart format`, and `dx fmt` for Dioxus), with lines of at most 100 columns.
- **Characters.** A level of indentation is one character, whatever the formatter writes, and the spaces that align code in columns are not counted. Line breaks are.
- **Lines.** Every line counts, including the empty ones.
- **Punctuation.** A special character is anything that is not a letter, a digit, an underscore or a space. The text of strings and comments is not code: only their delimiters and the marks of an interpolation count. The decimal point of a number doesn't count.
- **Operators.** A pair like `{}` or a group like `=>` is one operator. It counts once for each meaning it has in the code: braces around a block and braces around the fields of an object are two operators.
- **Abbreviations.** Every occurrence counts. I tolerate the ones that most languages share: `const`, `int`, `bool`, `enum`, `struct`, `async`, `id`, `min` and `max`. Everything else counts, like `fn`, `func`, `str`, `Vec`, `err`, `fmt`, `f64` or `println`.
- **No imports.** Fa has none, since a file sees its siblings. Counting the `import`, `use` and `package` lines of the other languages would only widen the gaps.

A [script](https://github.com/Gin-Quin/Fa/blob/main/packages/website/scripts/syntaxScore.ts) does the counting. One part is written by hand: the list of the operators of each piece of code, since a program can't tell that one character has two meanings. That list is in the script too, which refuses a list that doesn't match the special characters of its code. The same script fails when a table of this article no longer matches the code above it.

## Case 1: data and functions

A type and two functions over a list: the total of a cart, and the names of its expensive items.

:::tabs
```fa
type Item = {
	name: String
	price: Float
	quantity: Integer
}

function total = (items: Array<Item>): Float => {
	items.map((item) => item.price * Float(item.quantity)).sum()
}

function expensive = (items: Array<Item>, limit: Float): Array<String> => {
	items.filter((item) => item.price > limit).map((item) => item.name)
}
```

```ts
type Item = {
	name: string;
	price: number;
	quantity: number;
};

function total(items: Item[]): number {
	return items.reduce((sum, item) => sum + item.price * item.quantity, 0);
}

function expensive(items: Item[], limit: number): string[] {
	return items.filter((item) => item.price > limit).map((item) => item.name);
}
```

```go
type Item struct {
	Name     string
	Price    float64
	Quantity int
}

func total(items []Item) float64 {
	sum := 0.0
	for _, item := range items {
		sum += item.Price * float64(item.Quantity)
	}
	return sum
}

func expensive(items []Item, limit float64) []string {
	var names []string
	for _, item := range items {
		if item.Price > limit {
			names = append(names, item.Name)
		}
	}
	return names
}
```

```rust
struct Item {
	name: String,
	price: f64,
	quantity: u32,
}

fn total(items: &[Item]) -> f64 {
	items
		.iter()
		.map(|item| item.price * item.quantity as f64)
		.sum()
}

fn expensive(items: &[Item], limit: f64) -> Vec<String> {
	items
		.iter()
		.filter(|item| item.price > limit)
		.map(|item| item.name.clone())
		.collect()
}
```
:::

|  | Fa | TypeScript | Go | Rust |
| --- | ---: | ---: | ---: | ---: |
| Characters | 325 | **324** | 393 | 332 |
| Lines | **13** | **13** | 23 | 20 |
| Punctuation | 64 | 62 | **47** | 68 |
| Abbreviations | **0** | **0** | 2 | 10 |
| Operators | **11** | 13 | **11** | 13 |
| Complexity | **743** | 754 | 803 | 914 |
| Readability | **13.46** | 13.26 | 12.45 | 10.94 |
| Ratio | **1x** | 0.99x | 0.93x | 0.81x |

Fa and TypeScript are nearly tied, at 0.99x: the same number of lines, and one character apart. To keep the comparison fair, the two Fa functions have braces around their body, like the TypeScript ones; Fa also accepts a body of one expression without braces. The small gap that remains comes from the operators: TypeScript ends its statements with semicolons, and has no `sum` to call, so it adds with `reduce`. Go has the least punctuation of the four, but no `map` and no `filter` to chain, so it needs 23 lines. Rust pays for its ten abbreviations: `fn`, `f64`, `u32`, `iter` and `Vec`.

## Case 2: errors

A function reads a port from the settings. The port can be missing or invalid, and the caller falls back to a default one.

:::tabs
```fa
type ConfigError = Errors {
	Missing = { key: String }
	Invalid = { key: String, value: String }
}

function readPort = (settings: Map<String, String>): Integer throws ConfigError => {
	let value = settings.get("port")
	if value is none {
		throw ConfigError.Missing { key = "port" }
	}
	Integer.parse(value) catch _error => throw ConfigError.Invalid { key = "port", value }
}

function serve = (settings: Map<String, String>) => {
	let port = readPort(settings) catch _error => 8080
	console.log("Listening on port {port}")
}
```

```ts
function readPort(settings: Map<string, string>): number {
	const value = settings.get("port");
	if (value === undefined) {
		throw new Error("Missing setting: port");
	}
	const port = Number(value);
	if (!Number.isInteger(port)) {
		throw new Error(`Invalid port: ${value}`);
	}
	return port;
}

function serve(settings: Map<string, string>) {
	let port = 8080;
	try {
		port = readPort(settings);
	} catch {}
	console.log(`Listening on port ${port}`);
}
```

```go
func readPort(settings map[string]string) (int, error) {
	value, ok := settings["port"]
	if !ok {
		return 0, errors.New("missing setting: port")
	}
	port, err := strconv.Atoi(value)
	if err != nil {
		return 0, fmt.Errorf("invalid port: %q", value)
	}
	return port, nil
}

func serve(settings map[string]string) {
	port, err := readPort(settings)
	if err != nil {
		port = 8080
	}
	fmt.Println("Listening on port", port)
}
```

```rust
enum ConfigError {
	Missing { key: String },
	Invalid { key: String, value: String },
}

fn read_port(settings: &HashMap<String, String>) -> Result<u16, ConfigError> {
	let value = settings.get("port").ok_or(ConfigError::Missing {
		key: "port".to_string(),
	})?;
	value.parse().map_err(|_| ConfigError::Invalid {
		key: "port".to_string(),
		value: value.clone(),
	})
}

fn serve(settings: &HashMap<String, String>) {
	let port = read_port(settings).unwrap_or(8080);
	println!("Listening on port {port}");
}
```
:::

|  | Fa | TypeScript | Go | Rust |
| --- | ---: | ---: | ---: | ---: |
| Characters | 526 | 455 | **423** | 508 |
| Lines | **17** | 19 | 19 | 19 |
| Punctuation | 74 | 76 | **66** | 96 |
| Abbreviations | **0** | **0** | 12 | 5 |
| Operators | **11** | 14 | 12 | 18 |
| Complexity | 1000 | **975** | 1003 | 1198 |
| Readability | 10.00 | **10.26** | 9.97 | 8.35 |
| Ratio | 1x | **1.03x** | 1.00x | 0.83x |

This is the case Fa loses. TypeScript and Go use untyped errors, where Fa and Rust declare a type for them: that declaration makes the Fa version the longest of the four, and TypeScript comes out slightly ahead, at 1.03x. Go is level with Fa: it has the least punctuation again, and loses its lead to twelve abbreviations (`func`, `err`, `fmt`, `strconv`, `Atoi`…).

The like-for-like comparison is with Rust, since both type their errors. Rust scores 0.83x, with 96 special characters against 74 for Fa, and 18 operators against 11.

## Case 3: unions

A shape is a square, a rectangle or a point, and a function computes its area.

:::tabs
```fa
type Shape = Union {
	Square = { side: Float }
	Rectangle = { width: Float, height: Float }
	Point
}

function area = (shape: Shape): Float => when shape is {
	Shape.Square as { side } => side ** 2
	Shape.Rectangle as { width, height } => width * height
	Shape.Point => 0.0
}
```

```ts
type Shape =
	| { kind: "square"; side: number }
	| { kind: "rectangle"; width: number; height: number }
	| { kind: "point" };

function area(shape: Shape): number {
	switch (shape.kind) {
		case "square":
			return shape.side ** 2;
		case "rectangle":
			return shape.width * shape.height;
		case "point":
			return 0;
	}
}
```

```go
type Shape any

type Square struct {
	Side float64
}

type Rectangle struct {
	Width, Height float64
}

type Point struct{}

func area(shape Shape) float64 {
	switch shape := shape.(type) {
	case Square:
		return shape.Side * shape.Side
	case Rectangle:
		return shape.Width * shape.Height
	default:
		return 0
	}
}
```

```rust
enum Shape {
	Square { side: f64 },
	Rectangle { width: f64, height: f64 },
	Point,
}

fn area(shape: &Shape) -> f64 {
	match shape {
		Shape::Square { side } => side.powi(2),
		Shape::Rectangle { width, height } => width * height,
		Shape::Point => 0.0,
	}
}
```
:::

|  | Fa | TypeScript | Go | Rust |
| --- | ---: | ---: | ---: | ---: |
| Characters | 275 | 324 | 315 | **259** |
| Lines | **11** | 15 | 22 | 13 |
| Punctuation | 39 | 55 | **27** | 47 |
| Abbreviations | **0** | **0** | 1 | 6 |
| Operators | 11 | 13 | **9** | 11 |
| Complexity | **585** | 734 | 611 | 669 |
| Readability | **17.09** | 13.62 | 16.37 | 14.95 |
| Ratio | **1x** | 0.80x | 0.96x | 0.87x |

Fa and Rust have unions and pattern matching in the language, and it shows in the number of lines. TypeScript encodes the union with a `kind` field and a `switch`, which costs it 55 special characters against 39 for Fa. Go has the least punctuation once more, and comes close to Fa despite its 22 lines. Its version is also the only one that doesn't check that every shape is handled, which the score doesn't see.

## Case 4: a component

User interfaces are where syntax is under the most pressure: state, events and a tree of elements meet in the same file. The comparison is with four frameworks: React, written in TypeScript with hooks; Svelte 5, with runes; Flutter, in Dart; and Dioxus, a Rust framework close to React. Every version uses the same imaginary `Column`, `Text` and `Button` components.

:::note
The `component` syntax of Fa is a draft. It is not in the documentation yet, it may change, and the component below was formatted by hand.
:::

:::tabs
```fa
component Counter = {
	property initial: Integer = 0

	state count = initial
	derived doubled = count * 2

	function increment = () => count += 1

	function reset = () => count = initial

	function onMount = () => console.log("Mounted")

	watch {
		console.log("Count changed: {count}")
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

```tsx
function Counter({ initial = 0 }: { initial?: number }) {
	const [count, setCount] = useState(initial);
	const doubled = count * 2;

	const increment = () => setCount(count + 1);

	const reset = () => setCount(initial);

	useEffect(() => {
		console.log("Mounted");
	}, []);

	useEffect(() => {
		console.log(`Count changed: ${count}`);
	}, [count]);

	return (
		<Column gap={8}>
			<Text value={`Count: ${count}`} />
			<Text value={`Doubled: ${doubled}`} />
			<Button text="+1" onClick={increment} />
			<Button text="Reset" onClick={reset} />
		</Column>
	);
}
```

```svelte
<script lang="ts">
	let { initial = 0 }: { initial?: number } = $props();

	let count = $state(initial);
	const doubled = $derived(count * 2);

	const increment = () => count++;

	const reset = () => (count = initial);

	onMount(() => {
		console.log("Mounted");
	});

	$effect(() => {
		console.log(`Count changed: ${count}`);
	});
</script>

<Column gap={8}>
	<Text value="Count: {count}" />
	<Text value="Doubled: {doubled}" />
	<Button text="+1" onClick={increment} />
	<Button text="Reset" onClick={reset} />
</Column>
```

```flutter
class Counter extends StatefulWidget {
	const Counter({super.key, this.initial = 0});

	final int initial;

	@override
	State<Counter> createState() => _CounterState();
}

class _CounterState extends State<Counter> {
	late int count = widget.initial;

	int get doubled => count * 2;

	void update(int value) {
		setState(() => count = value);
		print('Count changed: $count');
	}

	void increment() => update(count + 1);

	void reset() => update(widget.initial);

	@override
	void initState() {
		super.initState();
		print('Mounted');
	}

	@override
	Widget build(BuildContext context) {
		return Column(
			gap: 8,
			children: [
				Text(value: 'Count: $count'),
				Text(value: 'Doubled: $doubled'),
				Button(text: '+1', onClick: increment),
				Button(text: 'Reset', onClick: reset),
			],
		);
	}
}
```

```dioxus
#[component]
fn Counter(#[props(default)] initial: i32) -> Element {
	let mut count = use_signal(|| initial);
	let doubled = use_memo(move || count() * 2);

	let increment = move |_| count += 1;

	let reset = move |_| count.set(initial);

	use_effect(|| println!("Mounted"));

	use_effect(move || println!("Count changed: {count}"));

	rsx! {
		Column { gap: 8,
			Text { value: "Count: {count}" }
			Text { value: "Doubled: {doubled}" }
			Button { text: "+1", onclick: increment }
			Button { text: "Reset", onclick: reset }
		}
	}
}
```
:::

|  | Fa | React | Svelte | Flutter | Dioxus |
| --- | ---: | ---: | ---: | ---: | ---: |
| Characters | **511** | 565 | 523 | 806 | 535 |
| Lines | 27 | 25 | 25 | 42 | **22** |
| Punctuation | **77** | 129 | 125 | 125 | 100 |
| Abbreviations | **0** | **0** | 2 | 2 | 7 |
| Operators | **13** | 20 | 18 | 16 | 17 |
| Complexity | **1057** | 1381 | 1323 | 1654 | 1263 |
| Readability | **9.46** | 7.24 | 7.56 | 6.05 | 7.92 |
| Ratio | **1x** | 0.77x | 0.80x | 0.64x | 0.84x |

Fa comes first, and this is the widest gap of the four cases. It comes from punctuation: Fa needs 77 special characters, and the others between 100 and 129.

- **Dioxus** is the closest, at 0.84x. Its `rsx!` tree has no tags and looks a lot like the `render` block of Fa, and it is the shortest version in lines. It loses its lead to seven abbreviations (`fn`, `i32`, `mut`, `rsx`, `props`, `println`) and to the closures, macros and attributes of Rust.
- **Svelte** scores 0.80x. Runes remove the setters and the dependency arrays of React, but the tags, the `$` signs and the semicolons remain: 125 special characters.
- **React** scores 0.77x, with the most punctuation and the most operators: tags, template strings, array destructuring, dependency arrays and semicolons.
- **Flutter** scores 0.64x. One component is two classes, three `@override` annotations and 42 lines. It has no effect that watches a value, so its version logs from the method that changes the count.

Fa is not the shortest in lines: only Flutter is longer. Its tree of elements is written with one element per line and empty lines between its parts, and the formula charges for these lines.

## The results

Here are the totals of the three general cases. Every count is the sum of the three cases, and the readability is the average of their three scores.

|  | Fa | TypeScript | Go | Rust |
| --- | ---: | ---: | ---: | ---: |
| Characters | 1126 | 1103 | 1131 | **1099** |
| Lines | **41** | 47 | 64 | 52 |
| Punctuation | 177 | 193 | **140** | 211 |
| Abbreviations | **0** | **0** | 15 | 21 |
| Operators | 33 | 40 | **32** | 42 |
| Complexity | **2328** | 2463 | 2417 | 2781 |
| Readability (average) | **13.52** | 12.38 | 12.93 | 11.41 |
| Ratio | **1x** | 0.92x | 0.96x | 0.84x |

On general-purpose code, Fa comes first. Go follows closely at 0.96x, then TypeScript at 0.92x and Rust at 0.84x. Fa is not the shortest, as Rust and TypeScript use slightly fewer characters, but it has the fewest lines, and no abbreviation at all.

On the component, the gaps are wider: Dioxus scores 0.84x, Svelte 0.80x, React 0.77x and Flutter 0.64x.

## What the score doesn't say

A formula is not a proof, and this one has limits worth knowing.

- **The weights are a judgment.** Nothing says that a special character costs exactly four letters. The abbreviation term is the most sensitive: remove it, and on the general cases Go passes Fa (13.58 against 13.52) and Rust passes TypeScript (12.47 against 12.38). Fa's lead over Go comes entirely from Go's abbreviations. Its lead over TypeScript and over the four frameworks doesn't depend on them.
- **Familiarity is not measured.** A developer who has written Go for ten years reads `err != nil` without seeing it. The formula measures what there is to decode, not what an expert has stopped noticing.
- **Punctuation can buy something.** Rust's `&` says who owns a value, and the other versions leave that unsaid. The score counts the cost of a character, never what it pays for.
- **Four cases are a small sample, and I chose them.** I designed one of the languages compared here. The formatting comes from the standard tools and the counting from a script, but the cases and the list of operators are mine. The [script](https://github.com/Gin-Quin/Fa/blob/main/packages/website/scripts/syntaxScore.ts) is in the repository: add your own cases, change the weights, and see what moves.

A score will never replace taste. What it gives is something to point at: when two candidate syntaxes compete, score them on the same code, and look at where the difference comes from.
