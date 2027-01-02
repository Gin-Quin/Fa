# Testing

Tests live next to the code they test, in files ending in `.test.fa`:

```
library/
├── math.fa
└── math.test.fa
```

Test files are excluded from builds, so test-only code never reaches your output.

Run `fa test` in a package or workspace, or name one or more files explicitly. Outside a project, `fa test` discovers test files in the current directory.

```bash
fa test  # <-- every test of the package or workspace
fa test myPackage  # <-- the tests of one package of the workspace
fa test library/math.test.fa  # <-- run a single file
fa test --all  # <-- also those that passed and did not change
```

:::note
Tests run on Bun or as a native executable, including tests that wait, use `provide` or own resources. Watch mode (`fa test --watch`), coverage and other targets are planned.
:::

## Writing a test

A test is declared with the `test` keyword, followed by its name and its body:

```fa
-- math.test.fa
use math = folder.math

test "adds two numbers" {
	assert math.add(2, 3) == 5
}

test "handles negative numbers" {
	assert math.add(-2, 3) == 1
	assert math.add(-2, -3) == -5
}
```

Tests are written at the top level of a `*.test.fa` file, or in its namespaces (see [grouping](#grouping)). A test file exports nothing: it is the one exception to the rule of [one export per file](/architecture/modules#core-principles). It is only read by `fa test` and `fa check`, and its name can't be used by other files. Besides tests, it can declare values, functions and types for its tests, but it can't contain other top-level statements.

Tests can only be declared in test files. Two tests with the same name in the same namespace are a compile error.

Tests follow the usual [module rules](/architecture/modules). The alias above lets both tests call `math.add`. You can also write `folder.math.add` directly. The name `math.test.fa` grants no special access to `math.fa`.

## Assertions

`assert` is a keyword followed by a condition, without parentheses. The condition must be a `Boolean`:

```fa
assert value == 42
```

A failing assertion reports the expression, the values of its operands, and the source location, and fails the test. There is nothing to learn beyond `assert`, because Fa's operators already express what other frameworks need matchers for:

```fa
assert result is none
assert result is not none
assert value is String
assert userId is in allowedIds
assert 0 < score <= 100
assert users.length == 3
assert point == Point { x = 1, y = 2 } -- deep structural equality
assert tags == Set.from(["a", "b"]) -- sets compare without order
```

Outside tests, `assert` checks the condition at runtime: when it is false, the program [stops](/values/errors), with the same report on the error output and the exit code `101`.

## Testing errors

A test body can propagate errors with `try`: if an error escapes the test, the test fails and the error is reported.

```fa
test "reads a valid port" {
	let port = try folder.readPort("8080")

	assert port == 8080
}
```

To check that a function fails, handle the error with `catch`:

```fa
use { readPort, PortError } = folder

test "rejects an invalid port" {
	let port = readPort("not a number") catch error => when error is {
		PortError.InvalidNumber => -1
		else => throw error -- any other error fails the test
	}

	assert port == -1
}
```

## Providing requirements

When the code under test has [requirements](/advanced/requirements), the test provides them with `provide`, exactly like application code does:

```fa
use { Session, greeting } = folder

test "greets the current user" {
	provide Session = { user = { id = "42", name = "Ada" } }

	assert greeting() == "Hello, Ada!"
}
```

This is how dependencies are replaced by test doubles: a requirement whose type is a service (a type whose fields are function pointers) can be provided with a fake implementation.

```fa
use { ScoreApi, loadScore } = folder

test "loads the score from the API" {
	provide ScoreApi = {
		fetchScore = (_id: String) => 42
	}

	let score = try loadScore("ada")

	assert score == 42
}
```

## Grouping

In the same `math.test.fa`, the `math` alias also works in nested namespaces.

```fa
namespace addition = {
	test "adds positives" {
		assert math.add(2, 3) == 5
	}
}

namespace division = {
	test "divides evenly" {
		let result = try math.divide(6, 3)

		assert result == 2
	}

	test "reports a division by zero" {
		let result = math.divide(6, 0) catch error => when error is {
			DivisionByZero => -1
			else => throw error
		}

		assert result == -1
	}
}
```

## Setup and teardown

A test body is an ordinary block. Each test starts with fresh module values. Setup can use local data or a helper. In this example `testDatabase` returns a resource declared in `Database.foreign.fa`. Its [destructor](/advanced/foreign-code#releasing-c-resources) runs when the test leaves the block.

```fa
test "writes to the database" {
	mutable database = folder.testDatabase()

	database.insert(folder.User { name = "Ana" })

	assert database.count() == 1
} -- `database` is destroyed here
```

For setup shared by several tests, write a function:

```fa
type User = { name: String, active: Boolean }

function makeUser = (name: String) => User { name, active = true }

test "a new user is active" {
	assert makeUser("Ana").active
}
```

## Asynchronous tests

A test body is an asynchronous context, like the body of an `async function`: it can use `await`, without any special syntax:

```fa
test "fetches a profile" {
	let profile = try await folder.loadProfile(42)

	assert profile.id == 42
}
```

## Compile-time tests

A test declared with `@test` runs during compilation, on the compile-time interpreter, when `fa check` or `fa test` checks the test file (test files are not part of `fa build`). Use it for pure functions and type-level code: a failure is a compile error, and the test costs nothing at runtime. Like any compile-time code, its body must be [pure](/advanced/metaprogramming). `@test skip` checks the test without running it.

```fa
@test "the version parses" {
	let version = try folder.parseVersion("1.2.3")

	assert version.major == 1
}
```

## Skipping and focusing

```fa
test skip "not ready yet" {
	assert "blue".length == 4
}

test only "the one I am debugging" {
	assert "green".length == 5
}
```

`test skip` declares a test that is not run. When a `test only` exists, only the focused tests are run.

`fa test` fails if a `test only` exists when it runs in continuous integration (the `CI` environment variable is set) or on the default branch of the Git repository (the branch of `origin/HEAD`, else the `init.defaultBranch` of Git, else `main`), so a focused test cannot be merged by accident. Outside a Git repository, only the `CI` variable is checked.

## How tests run

- Each test runs with freshly initialized [module-level values](/architecture/modules#module-level-values-and-initialization): a test never sees what another test wrote into an `export mutable` value.
- The tests of a file run one after the other, in the order of the file. Different test files may run in parallel, and so may the tests of a file [whose result only depends on their code](#tests-that-are-not-run-again). What they write is always shown in the order of the files.
- A test passes when its body ends. It fails when an assertion is false, when an error escapes its body, or when it takes longer than the `timeout` of the [configuration](/architecture/configuration#test).
- When a test [stops](/values/errors) on a failed runtime check (an integer overflow, for example), the test fails, the remaining tests of its file are reported as not run, and the runner goes on with the next test file.
- `fa test` exits with the code `0` when every test that ran passed, and `1` otherwise.

- A test file still running after `FA_TEST_TIMEOUT` seconds (300 by default) is stopped and reported as failed with that reason.

## Tests that are not run again

A test that passed gives the same result as long as the code that it can reach is the same. `fa test` remembers it in the [cache](/architecture/dependencies#cache), and only runs the tests that an edit can change:

```
pass library/math.test.fa:3:1 adds two numbers (cached)
pass library/math.test.fa:7:1 handles negative numbers
```

- The code that counts is the one that the test can run: its body, the functions that it calls, in every package, and the module values that they use. Changing another function, a comment or the place of a declaration runs nothing again.
- A test that failed, that timed out or that did not run always runs the next time.
- A test also runs every time when its result can depend on something else than its code: when it can read a file, the clock, the network, another process or the environment, or when it calls C.
- The target, the options and the version of Fa are part of what a test depends on.

`fa test --all` runs all the tests.

## Continuous integration

The results don't depend on a place, a date or a machine, so a continuous integration can keep the folder of the cache from one run to the next. It then only compiles and tests what changed. With GitHub Actions:

```yaml
env:
  FA_CACHE: ${{ github.workspace }}/.fa-cache

steps:
  - uses: actions/checkout@v5
  - uses: actions/cache@v4
    with:
      path: .fa-cache
      key: fa-${{ runner.os }}-${{ runner.arch }}-${{ github.sha }}
      restore-keys: fa-${{ runner.os }}-${{ runner.arch }}-
  - run: fa test
```

Each run saves its results under the name of its commit, and starts from the last ones that were saved. Only restore a cache that your own workflows wrote: it holds compiled code.

## Coverage

```bash
fa test --coverage
```

Reports line and branch coverage per file, and writes an LCOV report to `build/coverage`.

## Testing across targets

Tests run on the `bun` target by default, which is the fastest to start, even when `bun` is not one of the targets of the package. Run them on another target when the behavior of a target matters:

```bash
fa test --target=native
fa test --target=wasm
fa test --target=wasm --watch
```

The watch mode keeps the selected target. WebAssembly tests run through their generated loader on Node.js or Bun.

## Configuration

Package discovery matches `test.include` against paths under `library/` and `application/`. The default `**/*.test.fa` includes every test in those roots. An explicit file bypasses this filter. A package-wide `fa check` checks all tests, including excluded files.

[`test.timeout`](/architecture/configuration#test) sets a limit in milliseconds for each test, 5000 by default. The separate `FA_TEST_TIMEOUT` limit applies to the whole file. A timeout ends that file's run.

:::implementation
## Implementation details

- The runner compiles the selected files before running any test. Those of one root make a single program, in which each test still starts alone with the module values that it needs. An error in one file prevents the run. Focus applies across all selected files.
- The compiler checks every test, including skipped ones. Bun runs a fresh process for each selected body. An assertion failure or an escaping error fails that test. A runtime stop or timeout leaves the remaining selected tests in the file unrun. The runner continues with the next file.
- Each entry resolves its own providers. The [driver tests](../../packages/driver/tests/tests.rs) compare independent entries on the interpreter and both JavaScript styles.
- The Bun runner uses the smaller of the per-test limit and the remaining file budget. The reference interpreter runs the same entries without process timeouts.
:::
