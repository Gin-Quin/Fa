# Build your application

Build a command-line tool that reports the average, highest and lowest scores. Give it one record per argument, such as `"Ana,90" "Bao,70"`. The library parses a string, so tests can also supply several lines at once. The project runs with the [current compiler](/getting-started/installation).

Inside the library, `use` gives neighboring modules local names. The [path `folder`](/architecture/modules#import-rules) starts in the current folder. The application reaches the same modules through `library`.

## Scaffold

Create the directories and work from `scores/`. Each Fa block below names its file on the first line.

```bash
mkdir -p scores/library scores/application
cd scores
```

The package needs no dependencies. Set the target in `package.fa`.

```fa
-- package.fa
export = {
	name = "scores"
	version = "0.1.0"
	targets = ["bun"]
}
```

## Model the data

Put the logic in `library/`, so it can be tested and reused. Start with the types. Each file exports exactly one value, named after the file.

```fa
-- library/Score.fa
export type = {
	name: String
	value: Integer where self is in 0..=100
}
```

The compiler checks the range of `value` whenever code constructs or changes a `Score`.

The two parsing failures have different fields. Declare them together in `ScoreError.fa` using `Errors`.

```fa
-- library/ScoreError.fa
export type = Errors {
	MalformedLine = { line: Integer, content: String }
	OutOfRange = { line: Integer, value: Integer }
}
```

## Parse the input

```fa
-- library/parseScores.fa
use { Score, ScoreError } = folder

export function = (contents: String): Array<Score>
	throws ScoreError.MalformedLine | ScoreError.OutOfRange
=> {
	mutable scores: Array<Score> = []
	let lines = contents.split("\n")

	for line, index in lines {
		if line.trim() == "" {
			continue
		}

		let parts = line.split(",")

		if parts.length != 2 {
			throw ScoreError.MalformedLine {
				line = index + 1
				content = line
			}
		}

		let value = Integer.parse(parts[1].trim()) catch _ => {
			throw ScoreError.MalformedLine {
				line = index + 1
				content = line
			}
		}

		if value is not in 0..=100 {
			throw ScoreError.OutOfRange { line = index + 1, value }
		}

		scores.push({
			name = parts[0].trim()
			value
		})
	}

	return scores
}
```

The loop index starts at zero. Adding one to the index in each error gives the reader a line number starting at one.

The signature lists both ways parsing can fail. A malformed record includes the original line. A score outside the accepted range includes the number the parser read.

After `if parts.length != 2 { throw ... }`, the compiler knows that `parts` has exactly two items, so `parts[0]` and `parts[1]` cannot fail. Without the check, indexing would `throws IndexError`, and you would have to handle it.

`Integer.parse` fails when the text is not a number. `catch` handles that failure by throwing a `ScoreError` instead, so the caller only ever deals with one error type.

After `if value is not in 0..=100 { throw ... }`, the compiler has narrowed `value` to `Integer where self is in 0..=100`, so it fits the `Score.value` field with no conversion.

`scores.push(...)` receives an object typed by context: the array holds `Score` values, so there is no need to write the type again.

## Compute the statistics

The summary is its own type, in its own file:

```fa
-- library/Summary.fa
use Score = folder.Score

export type = {
	count: Integer
	average: Float
	highest: Score
	lowest: Score
}
```

```fa
-- library/summarise.fa
use { Score, Summary } = folder

export function = (scores: Array<Score>): Summary? => {
	if scores.length == 0 {
		return none
	}

	mutable total = 0
	mutable highest = scores[0]
	mutable lowest = scores[0]

	for score in scores {
		total += score.value
		if score.value > highest.value {
			highest = score
		}
		if score.value < lowest.value {
			lowest = score
		}
	}

	return {
		count = scores.length
		average = total / scores.length
		highest
		lowest
	}
}
```

After the early return, the compiler knows `scores` contains at least one item. Both reads of `scores[0]` are safe. The division operator `/` produces a `Float` for `average`.

An empty input produces `none`. The caller can test for it before reading any fields. See [errors and optionals](/values/errors).

## Wire up the entry point

The entry point is the function exported by `application/main.fa`. It receives the command-line arguments and returns an exit code.

Use `library` to reach the package's library. A single `use` gives local names to the parser, the summary function and the error type. Joining the arguments with newlines lets the parser use the same line numbers it would use for a text file.

```fa
-- application/main.fa
use { parseScores, summarise, ScoreError } = library

export function = (arguments: Array<String>): Integer throws ScoreError => {
	let scores = try parseScores(arguments.join("\n"))
	let summary = summarise(scores)

	if summary is none {
		console.log("No scores found.")
		return 0
	}

	console.log("Scores:    {summary.count}")
	console.log("Average:   {summary.average.round()}")
	console.log("Highest:   {summary.highest.name} ({summary.highest.value})")
	console.log("Lowest:    {summary.lowest.name} ({summary.lowest.value})")
	return 0
}
```

The entry returns exit code `0` on success. If an error escapes through `try`, Fa prints it on standard error and exits with code `1`. The [entry point](/architecture/modules#the-entry-point) follows the same rule for every application.

## Test it

```fa
-- library/parseScores.test.fa
use { parseScores, ScoreError } = folder

test "parses well-formed input" {
	let scores = try parseScores("Ana, 90\nBao, 70")

	assert scores == [
		{ name = "Ana", value = 90 }
		{ name = "Bao", value = 70 }
	]
}

test "skips blank lines" {
	let scores = try parseScores("Ana, 90\n\nBao, 70")

	assert scores.length == 2
}

test "reports a malformed line" {
	let scores = parseScores("Ana") catch error => {
		assert error is ScoreError.MalformedLine
		[]
	}

	assert scores.length == 0
}

test "reports an out-of-range score" {
	let scores = parseScores("Ana, 150") catch error => {
		assert error is ScoreError.OutOfRange
		[]
	}

	assert scores.length == 0
}
```

`==` compares deeply, so a whole array of scores can be checked in one assertion.

```bash
fa test
```

## Run and build

From `scores/`, run the application with two records. The package name selects the application. Everything after `--` goes to the program.

```bash
fa check
fa run scores -- "Ana,90" "Bao,70"
```

```
Scores:    2
Average:   80
Highest:   Ana (90)
Lowest:    Bao (70)
```

Try `fa run scores -- "Ana,150"` to see the line number and the rejected score.

```
error: ScoreError.OutOfRange { line = 1, value = 150 }
```

Build the JavaScript once and use it with Bun.

```bash
fa build
bun build/bun/main.js "Ana,90" "Bao,70"
```

## What to add next

- Use [maps](/collections/maps) to keep each player's best score.
- Add a [test](/architecture/testing) for a tie or for input with only blank lines.
- Put the library in a [sibling package](/architecture/workspaces#depending-on-a-sibling-package) to reuse it from another application.
