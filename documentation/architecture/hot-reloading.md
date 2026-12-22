# Hot reloading

:::note
Hot reloading and `fa develop` are planned. In level 2, run `fa run` or `fa test` again after editing a package.
:::

During development, Fa compiles to JavaScript and runs in [Bun](https://bun.sh). Because JavaScript is JIT-compiled, this gives near-instant feedback: far faster than recompiling a native binary on every keystroke.

Start a development session from the root of your package or workspace:

```bash
fa develop
```

This will:

- compile your code to JavaScript,
- run it in Bun,
- watch your source files,
- recompile and reload the affected modules when a file changes,
- re-run the tests that cover what changed.

## Targeting one package

In a [workspace](/architecture/workspaces), `fa develop` starts every package that implements it. Name a package to develop only that one:

```bash
fa develop api
```

## What is preserved

A reload replaces the changed modules and keeps the program running. [Reactive](/advanced/reactivity) state survives, so a user interface keeps its state across an edit. The [module-level values](/architecture/modules#module-level-values-and-initialization) of unchanged files keep their current values; those of a changed file, and the values whose initializers read them, are initialized again.

State is lost when the shape of the program changes in a way that cannot be reconciled: a changed type, a renamed or removed export, an added or removed file, or a changed configuration. Fa restarts the program in that case, and tells you why.

## Configuration

Set the development options in the `develop` field of `package.fa` (or of `workspace.fa`, for every package):

```fa
-- package.fa
export = {
	name = "farm"
	develop = {
		port = 3000
		open = true -- open a browser on start
		hotReload = false -- restart instead of reloading modules
	}
}
```

See [configuration](/architecture/configuration#develop).

## Developing against another target

`fa develop` uses the `bun` target by default, because it starts fastest. When you need to exercise behavior that differs per target, ask for it:

```bash
fa develop --target=native
fa develop --target=web
```

Native reloads are slower, since each change recompiles.

:::caution
Development builds are unoptimized and keep debug information. Always measure performance on a `fa build` output, never on `fa develop`. See [performance](/guides/performance).
:::

:::implementation
## Implementation details

- Development builds call across modules through a registry of the exported entities, one indirection per call: a reload replaces the entries of the changed modules, and the callers see the new code without being reloaded.
- A reload is replaced by a restart when the shape of a type changes, an export is renamed or removed, a file is added or removed, or a configuration file changes.
:::
