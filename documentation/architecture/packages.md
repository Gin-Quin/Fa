# Packages

In Fa, a **package** is a directory of related files, marked by a `package.fa` file. A package can contain:

- a **library**: code that is shared with other packages, in the `library/` directory,
- an **application**: code that is compiled and run, in the `application/` directory,
- or both.

This is the file structure of a package:

```
myPackage/
├── package.fa
├── dependencies.fa
├── library/
│   ├── math.fa
│   ├── math.test.fa
│   └── .. your other library files ..
├── application/
│   ├── main.fa
│   └── .. your other application files ..
└── scripts/
    └── seed.fa
```

At level 2, create `package.fa` and the folders you need by hand. Scaffolding with `fa new` is planned.

```bash
fa new package myPackage
```

## What each part is for

| Path | Purpose |
| --- | --- |
| `package.fa` | the [configuration](/architecture/configuration) of the package |
| `dependencies.fa` | the [dependencies](/architecture/dependencies) of the package |
| `library/` | code exported to the outside world when the package is published |
| `application/` | the runnable program; `application/main.fa` is its [entry point](/architecture/modules#the-entry-point) |
| `scripts/` | one-off scripts, run with `fa run` (for example `fa run scripts/seed.fa`) |

A script is run like a [standalone file](/architecture/overview#standalone-files): its top-level statements run in order, it receives its command-line arguments in `arguments`, and the folder `scripts/` is its root. It also sees the `library` namespace and the dependencies of the package, like the files of `application/`.

:::tip
If you're writing a library, you can omit the `application/` folder.

If you're developing an application, the `library/` folder is optional, but recommended: it is your application's "local" library, holding the logic that the application and the tests use.
:::

## Libraries and applications

The difference is what a package produces.

A **library package** exposes everything under `library/`. It is published as source, unbundled and uncompiled, and consumed by other packages. See [deploying a library](/guides/deploy-a-library).

An **application package** is compiled into a program for the [targets](#targets) listed in its configuration. Its `application/` directory is private: nothing in it can be used by another package.

A package that has both is a common and useful shape: the library holds the logic, and the application is a thin entry point around it.

## Library and application roots

The `library/` and `application/` directories are two separate roots: the files of `application/` don't see the files of `library/` implicitly.

To use the library from the application, use the `library` namespace:

```fa
-- application/main.fa
export function = () => {
	let total = library.math.add(1, 2) -- uses `library/math.fa`
	console.log(total)
}
```

Inside each root, files are accessed through [implicit namespaces](/architecture/modules). The dependencies of the package are available in both roots. The files of `library/` never see the files of `application/`, and a package without a `library/` directory has no `library` namespace.

## Tests

Test files sit next to the code they test, and are named `*.test.fa`:

```
library/
├── math.fa
└── math.test.fa
```

Test files can live in `library/` and in `application/`, and see the names of their folder like any other file. They are excluded from builds. See [testing](/architecture/testing).

## Commands

Run these from anywhere inside the package:

```bash
fa run  # <-- run the application on Bun
fa test  # <-- run the tests
fa check  # <-- type-check without producing output
fa format  # <-- format every source file
fa build  # <-- compile the application
```

A package build writes `build/bun/main.js` by default. Change the directory with [`build.output`](/architecture/configuration#build) or `--output=<directory>`. Building a library on its own checks its modules without writing a JavaScript file. A build excludes tests and scripts. `fa check` also checks the scripts and every test file, even those excluded by `test.include`.

The compiler reports the file and location of each diagnostic. A total across files, such as `3 errors, 1 warning in 2 files`, and notes identifying other targets for `DEP009` are planned.

## Package configuration

The `package.fa` file contains the configuration of the package, which is a regular [Fa configuration file](/architecture/configuration):

```fa
export = {
	name = "farm"
	version = "1.0.0"
	targets = ["web", "bun", "native"]
}
```

See [configuration](/architecture/configuration) for every available field.

## Targets

:::note
The level 2 CLI produces JavaScript for Bun. It checks the names in `targets` and requires Bun support from dependencies. Multiple outputs, other runtimes and cross-compilation are planned.
:::

The target list specifies which outputs an application can request.

| Target | Output |
|---|---|
| `web` | JavaScript for the browser |
| `bun` | JavaScript for the server, running on [Bun](https://bun.sh) (the default server runtime) |
| `node` | JavaScript for the server, running on [Node.js](https://nodejs.org) |
| `native` | a native binary for the machine running the compiler |
| `native-linux`, `native-windows`, `native-macos` | a native binary for another operating system: see [cross-compilation](#cross-compilation) |
| `wasm` | WebAssembly |

On `web`, `arguments` is empty: a browser page has no command-line arguments. A page also cannot report a deadlock when its event loop becomes idle, because it has no process-exit hook. Tests that require command-line arguments or a deadlock report do not apply to this target.

When the configuration doesn't list any target, the application is compiled for `web`, `bun` and `native`.

### Cross-compilation

Like Zig, Fa **cross-compiles out of the box**: from any machine, you can build native binaries for Windows, Linux and macOS. For hosted native builds on Linux x86-64, see the [host toolchain requirements](/getting-started/installation).

A native target is named `native-<os>`, optionally followed by a CPU architecture, `x64` (the default) or `arm64`:

| Target | Output |
|---|---|
| `native-linux` | a Linux binary (`x64`) |
| `native-windows` | a Windows binary (`x64`), with the `.exe` extension |
| `native-macos` | a macOS binary (`x64`) |
| `native-linux-arm64`, `native-windows-arm64`, `native-macos-arm64` | the same, for ARM processors |

```bash
fa build --target=native-windows
fa build --target=native-linux-arm64
```

```fa
export = {
	name = "scores"
	targets = ["native-linux", "native-windows", "native-macos-arm64"]
}
```

Each binary is written to `build/<target>/`, for example `build/native-windows/scores.exe`. `native` alone is an alias for the target matching the machine that runs the compiler.

Inside the code, `std.build.target` is the name of the target being compiled, so a platform-specific branch is selected with [`@if`](/advanced/metaprogramming) and the other platforms are not compiled at all.

:::tip
Depending on the chosen targets, some features may or may not be available. Using a feature that a selected target doesn't support is a compile error.
:::
