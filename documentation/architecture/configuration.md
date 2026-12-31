# Configuration

Packages and workspaces are configured with Fa files: `package.fa`, `workspace.fa` and `dependencies.fa`.

Configuration files are **regular Fa files**. There is no separate configuration language to learn: you can use values, functions and libraries. Since the type of the configuration is known, the compiler and the editor check it: a typo in a field name or an invalid value is an error, with autocompletion.

:::note
The compiler evaluates configuration files and local helpers. Use `fa check package.fa`, `fa check workspace.fa` or `fa check dependencies.fa` to check a configuration directly. The CLI uses the package name, `entry`, `build.output`, `build.overflowChecks`, `build.link`, `build.libraryPaths`, `test.include`, `test.timeout` and the overrides of the target being compiled. It checks dependency support for this target against `targets`. Other output options and development settings are validated but have no effect yet. `@import` is planned.
:::

## How configuration files are executed

Configuration files are executed before the package is compiled, by the same interpreter that runs [compile-time code](/advanced/metaprogramming). The value they export is the configuration used by `fa`.

Like compile-time code, they are deterministic: they can't read the clock, random numbers or the environment variables, and they can't reach the network. They can read the files of the package or of the workspace with `@readFile`, and these files become inputs of the build. The only remote code they can use comes from `@import`, which goes through the [lockfile](/architecture/dependencies#lockfile), like every dependency.

The language specifies two stages of evaluation. The compiler currently reads package and workspace settings before dependency manifests.

1. Evaluate the workspace `dependencies.fa`, then the package `dependencies.fa`. Each can use `@import` and `folder` for neighboring helpers. The package can also use `workspace`. Neither has access to `deps`.
2. Evaluate `workspace.fa`, then `package.fa`. The same rules apply.

## Syntax

Like every Fa file, a configuration file [exports](/architecture/modules#exporting-code) exactly one value: here, an object.

```fa
-- package.fa
export = {
	name = "farm"
	version = "2.1.0"
	targets = ["web", "bun", "native"]
}
```

The export of a configuration file is typed by the file it is in, with no annotation to write:

| File | Type of its export |
| --- | --- |
| `package.fa` | `PackageConfiguration` |
| `workspace.fa` | `WorkspaceConfiguration` |
| `dependencies.fa` | an object with one field per dependency: the name of the field is the name of the dependency, and its value a `DependencySource` |

These types, and `Target`, are available in every configuration file:

```fa
type Target = "web" | "bun" | "node" | "native" | "wasm"
	| "native-linux" | "native-windows" | "native-macos"
	| "native-linux-arm64" | "native-windows-arm64" | "native-macos-arm64"

type PackageConfiguration = {
	name: String
	version: String?
	targets: Array<Target> = ["web", "bun", "native"]
	entry: String = "application/main.fa"
	renderer: String?

	description: String?
	license: String?
	repository: String?
	authors: Array<String> = []

	build: BuildOptions = {}
	develop: DevelopOptions = {}
	test: TestOptions = {}
	overrides: TargetOverrides = {}
}

type BuildOptions = {
	optimize: Boolean = true
	overflowChecks: Boolean? -- enabled in development by default
	sourceMaps: Boolean = false
	output: String = "build"
	minify: Boolean = true
	asynchronous: Boolean? -- default: detected from the program
	link: Array<String> = []
	libraryPaths: Array<String> = []
	cLibrary: CLibraryOptions?
}

type CLibraryOptions = {
	header: String
	prefix: String
	api: String
}

type DevelopOptions = {
	port: Integer where self is in 1..=65535 = 3000
	open: Boolean = false
	hotReload: Boolean = true
}

type TestOptions = {
	include: Array<String> = ["**/*.test.fa"]
	timeout: Integer where self >= 1 = 5000
}

type TargetOverride = {
	entry: String?
	renderer: String?
	build: BuildOptions?
	develop: DevelopOptions?
	test: TestOptions?
}

type TargetOverrides = {
	web: TargetOverride?
	bun: TargetOverride?
	node: TargetOverride?
	native: TargetOverride?
	wasm: TargetOverride?
}
```

`WorkspaceConfiguration` has the same fields as `PackageConfiguration`, all optional. `DependencySource` is described in [dependencies](/architecture/dependencies#sources).

Values and functions can be used to build the configuration:

```fa
let version = "2.1.0"

function withServerTargets = (targets: Array<Target>): Array<Target> =>
	[...targets, "bun", "node"]

export = {
	name = "farm"
	version = version
	description = "Farm utilities, version {version}"
	targets = withServerTargets(["web"])
}
```

## Sharing values between configuration files

Use `folder.shared` to read a helper named `shared.fa` beside a configuration file. A package configuration can also use `workspace.shared` for a helper at the workspace root.

Only helper files are visible. Configuration files cannot name `package.fa`, `workspace.fa` or `dependencies.fa` as modules, enter neighboring directories (`library/`, `application/`, `scripts/`, `packages/`), or use `root` or `deps`.

```fa
-- myWorkspace/shared.fa
export = {
	defaultTargets = ["web", "native"]
	license = "MIT"
}
```

```fa
-- myWorkspace/packages/farm/package.fa
let { defaultTargets, license } = workspace.shared

export = {
	name = "farm"
	license = license
	targets = [...defaultTargets, "wasm"]
}
```

## Package configuration

All the fields of a package configuration, at a glance:

```fa
-- package.fa
export = {
	name = "farm"
	version = "4.2.1"
	targets = ["web", "native"]
	entry = "application/main.fa"

	description = "Utilities to manage a farm"
	license = "MIT"
	repository = "github:farmers/farm"
	authors = ["Ada Lovelace"]

	build = {
		optimize = true
		sourceMaps = false
		output = "build"
		minify = true
	}

	develop = {
		port = 3000
		open = true
		hotReload = true
	}

	test = {
		include = ["library/**/*.test.fa"]
		timeout = 5000
	}

	overrides = {
		web = {
			build = { minify = true }
		}
	}
}
```

| Field | Type | Description |
|---|---|---|
| `name` | `String` | Name of the package, unique in its workspace. Required. |
| `version` | `String` | [Semantic version](https://semver.org) of the package. Required for a published library. |
| `targets` | `Array<Target>` | Targets the application is compiled for. Defaults to `["web", "bun", "native"]`. |
| `entry` | `String` | Entry file of the application. Defaults to `"application/main.fa"`. |
| `renderer` | `String` | What displays an application whose entry is a component. |
| `description` | `String` | Short description of a published library. |
| `license` | `String` | License of a published library. |
| `repository` | `String` | Where the source code of a published library lives. |
| `authors` | `Array<String>` | Authors of a published library. |
| `build` | `BuildOptions` | Options of `fa build`. |
| `develop` | `DevelopOptions` | Options of `fa develop`. |
| `test` | `TestOptions` | Options of `fa test`. |
| `overrides` | `TargetOverrides` | Per-target overrides. |

Every field of `build`, `develop`, `test` and `overrides` is optional.

### `targets`

The targets to build for: any of `web`, `bun`, `node`, `native` and `wasm`, plus the cross-compiled native targets `native-linux`, `native-windows` and `native-macos` (with an optional `-arm64` suffix). See [targets](/architecture/packages#targets) for what each one produces.

```fa
export = {
	name = "farm"
	targets = ["web", "native"]
}
```

When `targets` is not set, the package is built for `web`, `bun` and `native`, or only for `web` when its application displays a component.

:::tip
Some features exist only on some targets. Code using a feature that a selected target does not support fails to compile, rather than degrading silently. See [concurrency](/advanced/concurrency).
:::

### `entry`

The entry file of the application, which exports the function called when the program starts, or the component that it displays (see [modules](/architecture/modules#the-entry-point)). Defaults to `application/main.fa`.

```fa
export = {
	name = "server"
	entry = "application/server.fa"
}
```

### `renderer`

The renderer that displays an application whose entry [exports a component](/advanced/components#starting-an-application). When it is not set, each target uses [its own default](/advanced/components#choosing-a-renderer). The name is the first of these that exists:

1. a renderer of Fa: `"dom"`, and later `"uikit"`;
2. the key of a dependency that is a renderer;
3. a folder of `library/` that is a renderer.

```fa planned
export = {
	name = "farm"
	targets = ["web", "ios"]
	overrides = {
		ios = { renderer = "swiftui" } -- a key of `dependencies.fa`
	}
}
```

The renderers that give a value, like `html`, are not chosen here: the code calls them.

### `build`

Options of `fa build`:

```fa
export = {
	name = "farm"
	build = {
		optimize = true -- optimize for speed; defaults to true for `fa build`
		overflowChecks = true -- check release builds too
		sourceMaps = false -- emit source maps
		output = "build" -- one folder per target under build/
		minify = true -- JavaScript and WebAssembly targets only
		asynchronous = true -- request an event loop
		link = ["sqlite3"] -- C libraries to link, for the foreign files
		libraryPaths = [] -- extra folders where the C libraries are searched
	}
}
```

`overflowChecks` says whether possible integer overflows are checked at runtime in the code of the package (not of its dependencies). By default, like Rust, they are checked in development (`fa run`, `fa test`, `fa develop`), where an overflow stops the program, and not in a release build (`fa build`), where it wraps around on `native` and `wasm` and loses precision beyond 2^53 on the JavaScript targets. Set it to force one behaviour everywhere. Everything else is always checked: a certain overflow is a compile error, and divisions by zero, indexes and conversions keep their checks. `fa build`, `fa run` and `fa test` take the same option as `--overflow-checks=true|false`, which is how a standalone file sets it. Prefer `checkedAdd` and the other explicit variants when an overflow must be handled in every build (see [overflow](/values/numbers#overflow)).

`asynchronous` says whether the program runs with an event loop (see [synchronous programs](/advanced/concurrency#synchronous-programs)). By default, the compiler decides: a program is asynchronous when its entry starts a task or awaits something that may wait. Set it to `false` to build a program as one blocking call (tasks then run to their end as soon as they are started, and the compiler warns that the output order may change), or to `true` to keep the event loop. It can differ per target (`overrides = { web = { build = { asynchronous = true } } }`). `fa build`, `fa run` and `fa test` take the same option as `--asynchronous=true|false`; `fa build -v` says which mode a program builds in, and why. The name is `asynchronous` because `async` is a keyword.

`link` names the C libraries of the [foreign files](/advanced/foreign-code), without the `lib` of their files. `libraryPaths` gives folders to search before those of the system. A relative path starts at the folder of the package. A program that uses a dependency is linked with its libraries too.

`cLibrary` builds the package as a C library, with a generated header: `header` is the header's file name, `prefix` the prefix of the C names, and `api` the foreign file whose export is the C interface. It supports `native` (static and shared libraries) and `wasm` (a WebAssembly module and an importable loader with `dispose()`). See [foreign code](/advanced/foreign-code#exposing-a-library-to-c).

Native library generation is planned. The `cLibrary` setting belongs under `overrides.native.build` for a project that also targets JavaScript. The design reserves `FFI013` for a misplaced setting. The prefix is a C identifier, the header a file name, and outputs go to `<output>/native/`.

### `develop`

Options of `fa develop` (see [hot reloading](/architecture/hot-reloading)):

```fa
export = {
	name = "farm"
	develop = {
		port = 3000
		open = true -- open a browser on start
		hotReload = true -- reload the changed modules instead of restarting
	}
}
```

### `test`

Options of `fa test` (see [testing](/architecture/testing)):

```fa
export = {
	name = "farm"
	test = {
		include = ["library/**/*.test.fa"] -- only library tests
		timeout = 5000 -- in milliseconds, for each test
	}
}
```

## Per-target overrides

The `overrides` object overrides fields for one target. Its keys are target names, and it can override `entry`, `renderer`, `build`, `develop` and `test`:

```fa
export = {
	name = "farm"
	targets = ["web", "native"]

	overrides = {
		web = {
			build = { minify = true }
		}
		native = {
			build = { optimize = true }
		}
	}
}
```

## Workspace configuration

`workspace.fa` accepts the same fields as `package.fa`. They are the **defaults** of every package of the workspace, and each package overrides them field by field in its own `package.fa`:

```fa
-- workspace.fa
export = {
	name = "myWorkspace"
	version = "1.0.0"
	license = "MIT"
	targets = ["web", "native"]
}
```

```fa
-- packages/tool/package.fa
export = {
	name = "tool"
	targets = ["native"] -- this package is native-only
}
```

Here, the `tool` package is version `1.0.0`, licensed under MIT, and built only for `native`.

Nested objects are merged the same way: a package that sets `build = { minify = false }` keeps the other `build` options of the workspace.

## How the configuration is merged

The configuration used to compile a package for a target is built from the fields **written** in each file, in this order, each step overriding the previous one:

1. `workspace.fa`;
2. `package.fa`;
3. the entry of `overrides` for the target being compiled, from `workspace.fa` then from `package.fa`;
4. the defaults of `PackageConfiguration`, for the fields that are still missing.

Objects are merged field by field, at every depth. Any other value, including an array, replaces the previous one: a package that sets `targets = ["native"]` builds only for `native`.

The same rule applies to explicitly typed objects. Given `let options: BuildOptions = {}`, a helper can read `options.output` as `"build"`. Exporting `build = options` still inherits the workspace output. Writing `build = { output = "build" }` explicitly selects `"build"`.

## Configuration at compile time

Four namespaces of `std` give the [merged configuration](#how-the-configuration-is-merged) to the code of a package. Use their values directly, without `@`, or import the names you need with `use`. The shape of `package.fa` stays the same.

| Namespace | Static values |
| --- | --- |
| `std.package` | `name`, `version`, `description`, `license`, `repository`, `authors`, `targets`, `entry` |
| `std.build` | `target`, `builtAt` and the [build options](#build) |
| `std.develop` | `port`, `open`, `hotReload` |
| `std.test` | `include`, `timeout` |

```fa
use { package, build } = std

console.log("{package.name} v{package.version}")
console.log("Built at {build.builtAt} for {build.target}")

@if build.optimize {
	useFastPath()
} @else {
	useDebugPath()
}
```

`std.package` describes the package containing the source file. A library reads its own version, even when an application depends on it. Optional fields without a default, such as `version`, are `none` when omitted. Standalone files use the defaults, with an empty package name.

The other three namespaces describe the current build of the application or library. `std.package.targets` lists the configured targets. `std.build.target` selects the current one. For example, the compiler only checks the matching branch of this function:

```fa
use { target } = std.build

function setUpStorage = () => {
	@if target is "native" {
		useFileStorage()
	} @else {
		useBrowserStorage()
	}
}
```

`std.build.builtAt` is the start of the command in milliseconds since the Unix epoch, an `Integer` in the same units as `std.time.now()`. All packages and targets built by one command share that instant. To reproduce a build that uses it, set `SOURCE_DATE_EPOCH` to a fixed number of **seconds** since the Unix epoch. For example, `SOURCE_DATE_EPOCH=1700000000 fa build` sets `builtAt` to `1700000000000`.

See [metaprogramming](/advanced/metaprogramming).

## Dependencies

The `dependencies.fa` file declares the dependencies of a package or a workspace. See [dependencies](/architecture/dependencies).

:::implementation
## Implementation details

- The driver currently reads workspace settings and package settings before loading their dependency manifests. Each configuration and its helper files pass through parsing, checking, lowering and IR validation for evaluation. The interpreter evaluates even a literal export. The driver validates the result against the schema.
- The interpreter tracks which fields came from built-in configuration defaults. Spreading a configuration object preserves these omissions. Writing a field overrides it, even when the value equals the default. Reading literal exports without evaluation remains pending.
:::
