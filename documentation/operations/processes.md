# Processes

`Process`, from `std.process`, starts other programs and tells where the current one runs.

```fa
use { Process, ProcessError } = std.process

function currentBranch = (): String? throws ProcessError => {
	let result = try Process.capture("git", ["branch", "--show-current"])
	if result.status == 0 { String.fromUtf8Lossy(result.output).trim() } else { none }
}
```

A page can't start a program: naming `Process` in a program for the target `web` is the error `MOD020`.

## Starting a program

| Function | Result |
| --- | --- |
| `Process.run(command, arguments, directory, timeLimit)` | runs the program, which reads and writes where the current one does, and gives its exit code |
| `Process.capture(command, arguments, directory, timeLimit)` | runs the program, which has nothing to read, and gives a `ProcessResult` |

A `ProcessResult` is a `{ status: Integer, output: Bytes, errors: Bytes }`: the exit code of the program, and what it wrote on its standard output and its standard error. [`String.fromUtf8Lossy`](/values/bytes) reads them as text.

The `command` is a path when it contains a `/`. Otherwise, the program is looked for in the directories of the variable `PATH`. The `arguments`, an empty list by default, reach the program as they are: no shell reads them, so a space, a quote or a `*` has no special meaning, and a text that comes from a user can't start something else.

The program starts in the `directory`, or in the one of the current program without it.

With a `timeLimit`, in milliseconds, a program that runs for longer is stopped: the error is `ProcessError.TimedOut`.

A program that a signal ended has the exit code that a shell gives it: 128 and the number of the signal.

## Errors

An exit code that isn't zero is a result, not an error. Both functions fail with a `ProcessError` when the program could not start, or took too long. Each of its members holds the `command`:

| Member | Reason |
| --- | --- |
| `NotFound` | no program has this name, or the `directory` is missing |
| `PermissionDenied` | the file is not a program, or the system refuses it |
| `TimedOut` | the program was still running at the end of its `timeLimit` |
| `Other` | another reason, that the `message` describes |

## The current program

| Function | Result |
| --- | --- |
| `Process.variable(name)` | the value of an environment variable, a `String?` |
| `Process.path()` | the path of the native executable, or of the JavaScript file |

The [entry function](/architecture/modules#the-entry-point) receives the arguments of the program and gives its exit code.

## Waiting

`run` and `capture` are `async`, and [can be called without `await`](/advanced/concurrency#blocking-calls-and-targets), as above. Like the functions of [files](/operations/files#waiting), they keep the thread until the program ends. A native program starts several at once with [`std.parallel`](/advanced/concurrency#1-parallel-iterations).
