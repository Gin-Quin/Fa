# The compiler in Fa

This workspace holds the Fa compiler written in Fa. It follows the Rust one of `packages/` package by package, with the same names, the same diagnostics and the same output, so each part is compared with its model. The [architecture](../design/compiler-architecture.md) describes both. Only the runtime of native programs (`packages/native-runtime`) stays in Rust, and LLVM optimizes and assembles the native code.

| Package | Contents |
| --- | --- |
| `foundation` | small functions that every package shares |
| `parser`, `formatter` | tokens, syntax tree, `fa format` |
| `codebase` | the files of a package and of its dependencies |
| `operations` | the operations of the language on constants, one answer for every engine |
| `checker` | names, types, effects, compile time and components |
| `ir`, `lowering` | the intermediate representation, its text and its validator, and the ownership |
| `interpreter` | the reference engine, which also runs the compile time |
| `codegen-js`, `codegen-native` | JavaScript for Bun and pages, LLVM for native programs |
| `driver` | reads the sources, compiles, keeps the [results of the commands](../design/incremental-compilation.md#between-commands), starts `opt`, `llc` and the linker |
| `fa` | the command |
| `conformance`, `edits`, `checker-cases`, `comparison`, `generation` | tools that compare this compiler with what the tests announce, with its own answers without any cache, and with the Rust one |

## Building the compiler with itself

```sh
just bootstrap                    # from the Rust compiler
just bootstrap --seed <folder>    # from a compiler written in Fa, without the Rust one
```

The first compiler builds stage 1 from this workspace, stage 1 builds stage 2 and stage 2 builds stage 3, each in a new folder. Stages 2 and 3 must be the same file, byte for byte. Stage 2 becomes the seed, `build/bootstrap/seed`: a folder with the command, the standard library, the runtime archives and the tools of LLVM, which works from any place.

A seed names the revision of its sources in `revision`, and each stage writes its time and its peak of memory in `<stage>.cost`.

### From the last compiler that works

A change that breaks the compiler can't break the seed, which is a copy. Correct the sources, then run `just bootstrap --seed build/bootstrap/seed` again. The seed changes only when stages 2 and 3 are the same.

Without a seed, or when the sources use something that the seed doesn't know yet, there are two ways back:

- the Rust compiler of the same revision, with `just bootstrap`;
- a seed of an earlier revision: check it out in another folder, build its seed there with `just bootstrap`, then give this folder with `--seed`.

A change of the runtime also needs the first way, once: a seed holds the runtime of its revision.

A feature that the compiler wants to use for itself therefore lands in two steps: first the compiler that accepts it, whose stage 2 becomes the seed, then the sources that use it.

## Working on the compiler

```sh
just self check checker                   # one package, with the seed
just self test --target=native parser     # the tests beside the code of a package
just self conformance conformance/level-2 # programs that say what they print, on every engine
just self edits 6 conformance/edits       # the same answers with the cache and without
```

Without a package, `just self check` and `just self test --target=native` take the whole workspace. They only do again [what the edits since the last command changed](../design/incremental-compilation.md#between-commands): 11 s and 9 s after the edit of one body of the checker, half a second when nothing changed. `--all` runs every test.

`just self` runs the command of the seed in this folder, so a change of the compiler never needs Cargo. `conformance` compiles the programs with the compiler in this folder, not with the seed. Its runner then stays in `build/conformance/home/bin`: `conformance edits <program>...` changes the files of each program at random, and compares a check from the [records of the files](../design/incremental-compilation.md#the-records-of-the-check) with a check of everything.
