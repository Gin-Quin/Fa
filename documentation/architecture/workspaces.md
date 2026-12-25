# Workspaces

A **workspace** is a collection of [packages](/architecture/packages) that are related to each other. Workspaces exist so that several applications and libraries can share code without publishing it.

A workspace is a directory that contains a `workspace.fa` file and a `packages/` directory.

This is a typical workspace file structure:

```
myWorkspace/
├── workspace.fa
├── dependencies.fa
└── packages/
    ├── shared/
    │   ├── package.fa
    │   └── library/
    │       └── models.fa
    ├── api/
    │   ├── package.fa
    │   ├── dependencies.fa
    │   ├── library/
    │   └── application/
    │       └── main.fa
    └── web/
        ├── package.fa
        ├── dependencies.fa
        ├── library/
        └── application/
            └── main.fa
```

For now, create `workspace.fa` and `packages/` by hand. Scaffolding with `fa new` is planned.

```bash
fa new workspace
```

## Nested packages

The `packages/` directory is scanned recursively to find all the folders that contain a `package.fa` file, so packages can be grouped in subdirectories:

```
myWorkspace/
├── workspace.fa
└── packages/
    ├── shared/
    │   └── package.fa
    └── applications/
        ├── api/
        │   └── package.fa
        └── web/
            └── package.fa
```

The intermediate `applications/` directory is organisational only: it doesn't affect the names of the packages, which come from the `name` field of their `package.fa` and must be unique in the workspace. The scan doesn't enter the folder of a package: a package can't contain another package.

## Depending on a sibling package

A package of the workspace depends on another one the same way it depends on any library, but with a relative path instead of a repository:

```fa
-- packages/api/dependencies.fa
export = {
	shared = "../shared"
}
```

The path goes from the folder of the package to the folder of the other package, so it follows the intermediate directories: from `packages/applications/api`, the package `shared` of the example above is `"../../shared"`.

The key `shared` gives the library the [path](/architecture/modules#import-rules) `deps.shared`. Use `deps.shared.models.User` to reach the type exported by its `models` namespace.

```fa
-- packages/api/application/main.fa
export function = () => {
	let user: deps.shared.models.User = { name = "Ada" }
	console.log("Hello {user.name}")
}
```

Sibling packages are built from source. Run the command again to pick up a change in `shared` without publishing or changing its version. Automatic reloading with `fa develop` is planned.

## Shared dependencies

A `dependencies.fa` file at the root of the workspace applies to every package:

```fa
-- myWorkspace/dependencies.fa
export = {
	shared = "packages/shared"
}
```

A package can still declare its own dependencies: a key of the package replaces the same key of the workspace, so a package can use a different version of a shared dependency. See [dependencies](/architecture/dependencies).

The compiler accepts relative paths to workspace packages. A shared path starts at the workspace root. Remote sources and the single workspace lockfile, `dependencies.lock`, are planned.

## Workspace configuration

`workspace.fa` holds the settings shared by every package. They are defaults: each package overrides them field by field in its own `package.fa`.

```fa
-- myWorkspace/workspace.fa
export = {
	name = "myWorkspace"
	version = "1.0.0"
	targets = ["web", "bun", "native"]
}
```

The other `.fa` files at the root of the workspace are available to the configuration files of the packages through the `workspace` namespace. See [configuration](/architecture/configuration#sharing-values-between-configuration-files).

## Commands

At the workspace root, `fa build` selects applications, `fa test` selects package tests and `fa check` checks all packages. `fa format` includes the workspace files and the packages. Inside a package these commands default to the closest package.

With several packages selected, a relative `--output` starts in each package's directory. For a single package it starts in the working directory. A build fails if two packages would write the same file.

```bash
fa format --check  # <-- list unformatted files
fa test  # <-- tests of every package
fa check  # <-- type-check everything
fa build  # <-- compile every application
```

Use a package name or directory to select one package for checking, testing, building or running.

```bash
fa run api
fa test shared
fa build web
```

See the [overview](/architecture/overview#workspaces).
