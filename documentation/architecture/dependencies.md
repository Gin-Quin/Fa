# Dependencies

A Fa package can use code that is not on your machine: libraries hosted on Git, or files published on the web. A typical use case is to load the types of a published API.

:::note
The compiler supports [sibling packages](#sibling-packages) in the same workspace. Use a relative path string in `dependencies.fa`. Select the library by its key under `deps`, as in `deps.shared.models`. External folders, remote fetches, inline imports, source generators, version resolution, lockfiles, caching and `fa update` are planned.
:::

## Declaring dependencies

Dependencies are declared in the `dependencies.fa` file, at the root of a package (or of a workspace, to share them between all its packages). Like every [configuration file](/architecture/configuration), it exports an object: each key is the name of a dependency, and each value is its source.

```fa planned
-- dependencies.fa
export = {
	farm = "github:farmers/farm@4"
	weather = "https://api.weather.com/fa/types.fa"
	ui = "https://cdn.example.com/ui@2.1.0/"
}
```

In the library, application, scripts and tests, select a dependency by its key under `deps`. A `use` can name the dependency itself or any of its exports.

```fa planned
use { cows, pigs } = deps.farm
use weather = deps.weather

function summary = (forecast: weather.Forecast) => forecast.summary
```

Each key must be a valid identifier. It can match a source file or folder because `deps.farm` and `root.farm` have [different paths](/architecture/modules#name-lookup). Choose distinct keys to use two major versions side by side.

```fa planned
-- dependencies.fa
export = {
	farm = "github:farmers/farm@4"
	legacyFarm = "github:farmers/farm@3"
}
```

Only the dependencies declared by a package are visible in it: the dependencies of a dependency are not.

### Sources

| Source | Example |
|---|---|
| Git repository | `"github:farmers/farm@4"`, `"gitlab:farmers/farm@4"`, `"git+https://example.com/farm.git@4"` |
| Local package (workspace sibling or external folder) | `"../shared"` |
| Remote file | `"https://api.weather.com/fa/types.fa"` |
| Remote folder | `"https://cdn.example.com/ui@2.1.0/"` |

Use versioned sources whenever possible: a version range for Git repositories (`@4`), a version in the URL for remote files. An unversioned URL is allowed, but `fa` emits a warning.

A source is written as a string, or as a `DependencySource` object that generates the Fa code of the dependency from a fetched file (see [loading types from an API](#loading-types-from-an-api)):

```fa planned
type DependencySource = String | {
	source: String -- fetched and locked like any other source
	generate: (content: String) => String -- turn the content into Fa code
}
```

`file://`, local paths and local Git repositories (`git+file://…`, `git+/srv/x.git`) are allowed only from the root package, workspace packages and their explicitly named local dependencies. A fetched dependency declaring or importing one is `DEP008`. An `http://` source gets `DEP004` because its first content is unauthenticated. Only the URL path identifies a version (`/v3/`, `@2.1.0`, `-1.2`), never its host.

### Git repositories

A Git repository is a Fa package: its `library/` directory is what the dependency exports, its `dependencies.fa` declares its own dependencies, and its `application/`, `scripts/` and test files are ignored.

The versions of a repository are its Git tags that are semantic versions, written `4.2.1` or `v4.2.1`. The `version` field of the `package.fa` of the tagged commit must be the same version, otherwise the version is rejected with an error.

### Remote files and folders

A remote file is a module on its own: it can't see other files, and uses other remote code only with `@import`.

A remote folder must serve a `manifest.fa` file at its root, which exports the paths of its `.fa` files, relative to the folder:

```fa planned
-- https://cdn.example.com/ui@2.1.0/manifest.fa
export = ["button.fa", "card.fa", "layout/grid.fa"]
```

The folder forms its own [source root](/architecture/modules). Its files use `root.layout.grid`, and the consumer uses `deps.ui.button` and `deps.ui.layout.grid`. It has no dependencies, and uses other remote code only with `@import`.

### Version ranges

Versions of Git repositories follow [semantic versioning](https://semver.org) (`major.minor.patch`). The version after `@` is a range:

| Range | Resolves to |
|---|---|
| `@4` | the latest `4.x.y` version |
| `@4.2` | the latest `4.2.x` version |
| `@4.2.1` | exactly the version `4.2.1` |
| `@0` | the latest `0.x.y` version: `0` follows the same rule as any other major version |

A pre-release version (`5.0.0-beta.1`) is only chosen when the range names it exactly. The version that was actually resolved is recorded in the [lockfile](#lockfile).

### Resolving versions

A library can be required by several packages of the workspace and by several dependencies, with different ranges. A library is identified by its repository, never by the key that names it, and `fa` resolves it once per major version:

- for each repository and each major version, `fa` chooses the latest version that satisfies every range that asks for this major version;
- if no version satisfies them all, for example `@4.2.1` and `@4.3`, resolution fails with an error that names the packages asking for each range;
- different major versions coexist: `farm@3` and `farm@4` are two distinct libraries in the same program. A value of one can be used where the other expects a type of the same shape, by [structural typing](/advanced/structural-typing).

### Sibling packages

In a [workspace](/architecture/workspaces), a package depends on another package of the same workspace with a relative path instead of a repository:

```fa
-- packages/api/dependencies.fa
export = {
	shared = "../shared"
}
```

A relative path starts beside the `dependencies.fa` that declares it. For the workspace manifest, use `"packages/shared"` to reach the same package. A sibling dependency exposes only its `library/` modules. For example, `deps.shared.models` selects `packages/shared/library/models.fa`. Changes take effect on the next compilation without publishing or changing a version. Sibling packages need no lockfile entry.

The compiler rejects a path that fails to identify a sibling package (`DEP008`) or a dependency whose targets exclude Bun (`DEP009`). It loads library source files as names are resolved. Several paths to the same package share one copy of its module values.

Planned support for local packages outside a workspace includes relative paths such as `shared = "../shared"`. The lockfile will record a hash of `package.fa`, `dependencies.fa` and `library/`. Changed contents will require `fa update shared`.

### Shared dependencies

A `dependencies.fa` file at the root of a workspace applies to every package of the workspace. A package can still declare its own dependencies: a key of the package replaces the same key of the workspace, so a package can use a different version of a shared dependency.

There are no test-only dependencies: the dependencies of a package are available to its tests, and a dependency used only by the tests is never compiled into the application.

## Inline imports

A remote module can also be imported directly in the code, with the `@import` intrinsic. The source is resolved at compile time, exactly like a source declared in `dependencies.fa`, and locked in the same lockfile:

```fa planned
use weather = @import("https://api.weather.com/fa/types.fa")

function summary = (forecast: weather.Forecast) => forecast.summary
```

The argument of `@import` is a string literal naming a Git repository, a remote file or a remote folder, just like a source in `dependencies.fa`. Use `@import` only for non-local sources. Reach local modules through [`folder` or `root`](/architecture/modules#import-rules) and sibling packages through `deps`.

:::tip
Prefer `dependencies.fa` for dependencies used in several files: all the external sources of the package are then visible in one place.
:::

## Lockfile

The first time a dependency is resolved, `fa` writes its exact version and the hash of its content into the `dependencies.lock` file. This file should be committed.

There is one lockfile per workspace, at its root, or per package outside a workspace, or per standalone file, next to it. It records every remote source of the program, including the dependencies of the dependencies and the sources of `@import`. Its content is Fa syntax, generated by `fa` and sorted, so that its diffs are easy to review:

```fa planned
-- Example of dependencies.lock with shortened hashes.
export = [
	{
		source = "github:farmers/farm"
		version = "4.2.1"
		commit = "9f2c1e7a4b0d3c8e6f5a2b1c0d9e8f7a6b5c4d3e"
		hash = "sha256:3a7bd3e2360a…6b9942dd4f1b"
	}
	{
		source = "https://api.weather.com/fa/types.fa"
		hash = "sha256:ef2d127de37b…8f5564afe39d"
	}
]
```

The hash is the SHA-256 of the content: the bytes of a remote file, the files listed by the manifest of a remote folder, or the files of a Git repository that the dependency uses (`package.fa`, `dependencies.fa` and `library/`). Several files are hashed together, sorted by path, each one as its path, a zero byte, its length in bytes, a zero byte, then its bytes.

On the next builds, the content of every dependency is checked against its hash. If a remote file changed, the build fails with a clear error, instead of silently changing the behavior of your program:

```
error: the content of `weather` changed since it was locked
  source: https://api.weather.com/fa/types.fa
  help: run `fa update weather` to accept the new version
```

A source added to `dependencies.fa` or to an `@import` is resolved and added to the lockfile by the next command that needs it. A locked version is never changed implicitly; to update dependencies deliberately:

```bash
fa update  # <-- resolve every range again, to the latest allowed versions
fa update weather  # <-- only the dependency named `weather`
```

A hash is `sha256:` followed by 64 lowercase hexadecimal digits; a Git commit has 40 or 64 hexadecimal digits. Other forms make the lockfile invalid. Remote manifests and Git trees use relative `/` paths without empty segments, `.`, `..`, backslashes, colons or control characters (`DEP007`).

## Cache

Resolved dependencies are stored in a local cache, so builds work offline and are reproducible, for example in continuous integration. A build whose dependencies are all locked and cached needs no network.

The cache is shared by all the projects of the user. It lives in `~/.cache/fa` on Linux, `~/Library/Caches/fa` on macOS and `%LOCALAPPDATA%\fa` on Windows, or in the folder named by the `FA_CACHE` environment variable. Its entries are addressed by their hash, so it can be deleted at any time.

The folder `builds` of this cache holds the results of the compiler: what it said of each file, compiled code, and the tests that [passed](/architecture/testing#tests-that-are-not-run-again). A command only does again what an edit changed, in any folder that has the same sources. This folder keeps 2 GB at most, and forgets first what no command used for long. An empty `FA_CACHE` makes a command start from nothing and keep nothing.

## Loading types from an API

Most APIs don't publish Fa files, but describe themselves with a schema (OpenAPI, JSON Schema, GraphQL, ...). A library can turn a schema into Fa types, with a `DependencySource` that has a `generate` function:

```fa planned
-- dependencies.fa
use { openapi } = @import("github:example/fa-openapi@1")

export = {
	stripe = openapi("https://api.stripe.com/openapi.json")
}
```

Here, `openapi` returns `{ source = url, generate = ... }`. `fa` fetches the schema and locks it like any other source, then runs `generate` on its content, with the compile-time interpreter. The generated source becomes the module `deps.stripe`. `generate` must be pure, so the generated code only changes when the locked schema changes.

```fa planned
use stripe = deps.stripe

function loadCustomer = (): stripe.Customer throws stripe.ApiError => {
	try stripe.customers.retrieve("cus_123")
}
```

## Security

Dependencies are trusted, like in npm or Cargo: a dependency can contain code that runs at compile time (see [metaprogramming](/advanced/metaprogramming)) or at build time (in configuration files). Only add dependencies from sources you trust.
