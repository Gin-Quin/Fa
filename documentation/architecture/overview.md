# Architecture overview

With Fa, you can work at three different levels:

- **Standalone file**: a single file that you can run directly.
- **Package**: a collection of related files: a library, an application, or both.
- **Workspace**: a collection of related packages.

Each level is a superset of the one before it. Start with a file, grow into a package when the file gets too big, and group packages into a workspace when they need to share code.

| Level | Marker file | Contains |
| --- | --- | --- |
| Standalone file | none | one entry file and the modules it references under its directory |
| Package | `package.fa` | `dependencies.fa`, `library/`, `application/`, `scripts/` |
| Workspace | `workspace.fa` | `dependencies.fa`, `packages/` |

:::note
The current compiler supports standalone files, packages and workspaces. Use `fa check`, `fa run`, `fa build`, `fa test` and `fa format`. The current targets are Bun, pages and native executables. Dependencies must be [local workspace packages](/architecture/dependencies#sibling-packages).
:::

## Standalone files

Standalone files are the simplest form of Fa code. They are single files that you can run directly:

```bash
fa run myFile.fa  # <-- don't forget the .fa extension
fa build myFile.fa  # <-- write build/bun/myFile.js
```

`fa run` compiles the file for the `bun` target and runs it with [Bun](https://bun.sh), available separately from the [Fa compiler](/getting-started/installation). With `--target=native` it runs a [native executable](/getting-started/installation#native-and-webassembly-targets) instead.

The entry file's directory is the program's `root`. In the entry file, `folder` and `root` refer to the same directory. In a nested module, `folder` follows that module's logical folder. See [module paths](/architecture/modules#import-rules).

```fa
-- mySiblingFile.fa and utils/ are next to this file
console.log(folder.mySiblingFile)
console.log(root.utils.format("Hello"))
```

The file given to `fa run` is the program. Its top-level statements run in source order, after [initialization](/architecture/modules#module-level-values-and-initialization) of the values they use from other files. A statement can use `try`. An error that escapes ends the program with exit code `1`, as for an [entry function](/architecture/modules#the-entry-point). Level 5 adds `await`.

The arguments given after the file name (`fa run myFile.fa first second`) are in `arguments`, an implicit `Array<String>` that the top level of a standalone file or a script sees: `arguments.get(0)` is the first one (`first`). If the file exports a function, it is called after the top-level statements, as an entry function: it receives the same arguments, and its result is the exit code.

Arguments are decoded as UTF-8, replacing each maximal invalid subpart with one `U+FFFD`, following WHATWG, like `String.fromUtf8Lossy`. Invalid argument text never stops the program.

The other files are modules: they contain only declarations, like the files of a package (see [module-level values and initialization](/architecture/modules#module-level-values-and-initialization)).

Files above the entry file's directory are inaccessible. To organize code across several folders, create a [package](#packages).

Support for remote modules through `@import` is planned. Their versions and hashes will be locked in a `dependencies.lock` file next to the standalone file. See [dependencies](/architecture/dependencies).

Standalone files are useful for:

- writing one-off scripts,
- writing small programs,
- playing around with ideas,
- learning Fa.

## Packages

Standalone files are great, but when your code grows, you'll need a way to organize it. This is where packages come in.

A **package** is a directory that contains a `package.fa` file, and optionally:

- a `dependencies.fa` file,
- a `library/` directory,
- an `application/` directory,
- a `scripts/` directory.

A package can contain a library, an application, or both. See [packages](/architecture/packages).

When working with packages, you can use the following commands:

```bash
fa run  # <-- run the application
fa test  # <-- run the tests
fa check  # <-- type-check without producing output
fa build  # <-- compile the application
```

Scaffolding packages with `fa new` is planned.

```bash
fa new package myPackage
```

## Workspaces

A **workspace** is a collection of related packages. Workspaces are useful for building several libraries and applications that are closely related, and make sharing code between them easy, without publishing it.

A workspace is a directory containing a `workspace.fa` file and a `packages/` directory, which contains the packages of the workspace. See [workspaces](/architecture/workspaces).

Scaffolding workspaces with `fa new` is planned.

```bash
fa new workspace
```

Workspace commands select the packages they apply to. `build` selects applications, `test` selects packages with tests, and `check` and `format` cover all packages. The planned `develop` and `preview` commands will select applications.

```bash
fa check  # <-- check every package
fa test  # <-- run the tests of all packages
fa build  # <-- compile all applications
```

You can also run a command on a specific package, named by the `name` field of its `package.fa`:

```bash
fa run myPackage  # <-- run one application
fa test myPackage  # <-- run the tests of myPackage
fa build myPackage  # <-- compile the application of myPackage
```

## Command line

Project commands look for the closest `package.fa`, then for the closest `workspace.fa`. Without a selector, a command inside a package uses that package. At the workspace root, name a package or let the command select all applicable members. `fa run` requires a single selected package with an application. To pass arguments, include the package name or directory, as in `fa run myPackage -- --verbose`.

The table specifies the full command line, including planned features. For now, `fa run`, `fa test` and `fa build` accept `--target=bun`, the default, or `--target=native`, and `fa build` also accepts `--target=web`. `fa check` accepts the three for a file without a package, and checks a package for each of its targets. They accept `--overflow-checks=true` or `--overflow-checks=false`. Put options before the file or package with `fa run`. The compiler also provides `fa help` and `fa version`.

Scaffolding, development and preview commands, dependency updates, binding generation, watch mode, coverage, automatic fixes, JSON diagnostics and help for individual commands are pending.

| Command | Description |
| --- | --- |
| `fa run [--target=<target>] <file.fa> [arguments...]` | run a standalone file or a [script](/architecture/packages#what-each-part-is-for): compile it for `bun` and run it with Bun, or for `<target>` and run the result; everything after the file goes to the program (a `--` right after the file is accepted and dropped) |
| `fa run [<package>] [arguments...]` | run the selected application's [entry function](/architecture/modules#the-entry-point) |
| `fa test <file.test.fa>...` | run explicitly selected [test files](/architecture/testing) |
| `fa new package <name>` | scaffold a package in a new folder `<name>`: the package of the [hello world](/guides/hello-world#growing-into-a-package) guide, with a test |
| `fa new workspace [<name>]` | scaffold a workspace (`workspace.fa`, `dependencies.fa`, `packages/`), in a new folder `<name>` or in the current folder |
| `fa develop [<package>] [--target=<target>]` | compile, run, watch and reload; `bun` by default (see [hot reloading](/architecture/hot-reloading)) |
| `fa test [<package>] [--watch] [--coverage] [--target=<target>]` | run the tests; `bun` by default (see [testing](/architecture/testing)) |
| `fa check [<file.fa> \| <package>] [--fix] [--format=json]` | check a standalone file, a package or every package of a workspace: every file (library, application, scripts, tests) for every configured target, run the compile-time tests, produce no output; `--format=json` prints the diagnostics as JSON, one object per line on stdout (`file`, `range`, `severity`, `code`, `message`, and `fixes` when the code can be corrected without a choice), for editors and CI; `--fix` applies those fixes to the files of the project (never a dependency's, a path through a symbolic link, a file it can't open for writing or a file changed during the check), in place with a backup next to the file while it writes, prints one line per file changed on stderr, and checks again (a fix that overlaps another waits for the next run); a save by another program (an editor, a formatter) is never knowingly lost, except one writing the same file between its read and its write, and an ordinary failure (permissions, a full disk, an interruption, a crash) never loses the original text; a program rearranging the project's folders or taking the backup's name while it runs is outside what it defends against. The editor offers the same fixes as quick fixes |
| `fa format [<file or folder>...] [--check]` | format the source files (without a path, the closest package, else the workspace); `--check` only reports the files that are not formatted |
| `fa build [<package> \| <file.fa>] [--target=<target>] [--output=<directory>]` | check every file of the library and the application, and compile the application, or a standalone file, for its targets or for one target, into `<directory>/<target>/` (`build.output`, `build` by default) |
| `fa preview [<package>] [--target=<target>]` | run the output of `fa build`; without `--target`, the first target of the configuration that runs on this machine |
| `fa update [<dependency>...]` | resolve the dependencies again and rewrite the lockfile, for all of them or for the named ones (see [dependencies](/architecture/dependencies#lockfile)) |
| `fa bind <header.h> [--output <file>] [-- clang flags...]` | generate a [foreign file](/advanced/foreign-code#generating-bindings) from a C header |
| `fa help [<command>]` | describe the commands |
| `fa version` | print the version of `fa` |

The current `fa build` writes JavaScript in `build/bun/`, a page in `build/web/` with `--target=web`, or an executable in `build/native/` with `--target=native`. The JavaScript of a package is `main.js`, its page is `index.html` with `index.js`, and its executable has the name of the package. A standalone output keeps the source file’s stem. Open a page directly, or put its folder on any server of files. See [installation](/getting-started/installation) for the commands to run either one. The planned outputs include a WebAssembly module and its loader, and JavaScript for Node.js.

The exit code of a command is `0` when it succeeds and `1` when it fails (a compile error, a failing test, a changed locked dependency, a wrong argument). `fa run` and `fa preview` exit with the exit code of the program: its returned value or `0`, `1` for an escaped error, `101` for a [stop](/values/errors#stops).

## Which level do I need?

- Writing a script, or trying an idea? A **standalone file**.
- Writing something you will publish, test, or come back to? A **package**.
- Building several applications and libraries that share code? A **workspace**.
