# Files, processes, network and clock

How the standard library reaches the machine. The documentation gives the rules of [files](../documentation/operations/files.md), [processes](../documentation/operations/processes.md), [HTTP](../documentation/operations/http.md) and [waiting](../documentation/advanced/concurrency.md#blocking-calls-and-targets). The lead decided this design on 29 December 2026. The conformance programs show [files](../conformance/level-7/files/), [processes](../conformance/level-7/processes/), [HTTP](../conformance/level-7/http/) and the [clock](../conformance/level-7/time/) on Bun and native.

## The library is in Fa, over a few functions of the platform

A file of the standard library can declare a function without a body:

```fa
function receiveBytes: (socket: Integer) => Answer = @platform("receiveBytes")
```

Each platform gives it:

| Target | Where the function is |
| --- | --- |
| native | `fa_receive_bytes`, in the [runtime](../packages/native-runtime/src/sockets.rs) |
| Bun, page | exported by the JavaScript file with the same name beside the declaration, as `X.platform.js` for `X.fa` |

In the [IR](intermediate-representation.md), it is a function `platform`, beside the functions `foreign` of [C](foreign-code.md). The checker reads the names that the JavaScript file exports, so a wrong name is an error of the build. Only the library can write `@platform`.

These functions know nothing about Fa beyond its values. Their arguments and results are numbers, strings, bytes, tuples, arrays and records. An error is a number and a message that the library turns into a typed error. So the rules that a program sees are written once, in Fa: the errors of a file, the routes of a server, the names of headers, the redirections.

The alternatives were:

- **C, through `@extern`.** The structures and the constants of the system differ on each machine, and a page has no C.
- **An operation of the IR for each action.** Each stage and each engine would have learned files and sockets.

## A function that waits

A platform function can be `async`. Each engine hides how it waits:

- **JavaScript**: the exported function is an ordinary `async` function. It receives an `AbortSignal` as its last argument, which a cancelled task aborts. The [wrapper](../packages/codegen-js/src/platform.rs) resumes the task when the promise ends.
- **Native**: the runtime function receives the frame of the caller last. It answers `true` when it has suspended the task, and will wake it. The [wrapper](../packages/codegen-native/src/platform.rs) is a coroutine that suspends itself on this answer.

`CONC020` refuses a call without `await` that reaches one of them in a page or on Bun. The [check](lowering.md#blocking-calls-that-can-wait) is the one of `sleep`. Bun can sleep without giving its thread, so it accepts `sleep` there.

## Sockets on native

A task that waits for a socket sleeps until a time, like any other, and registers its socket with `epoll`. The [scheduler](../packages/native-runtime/src/tasks.rs) knows an interface of three functions, `Events`, so a program without the network links none of this. It asks `epoll` instead of sleeping when no task is ready. While tasks are ready, it asks once per millisecond, so a busy program still answers.

One thread serves every connection. A blocking call uses `poll` on its only socket.

A `Socket` is a value of Fa with a destructor. Cancelling the task of a request destroys it, which closes the connection. Each connection of a server has its own task, which goes on after the server: the runtime knows the listener of each one, and once the listener is closed, the connection receives nothing more. So its handler ends, and its wait for another request too.

## HTTP on native

[The library](../packages/std/library/http/native/) reads and writes HTTP/1.1: connections that serve several requests, bodies in chunks, `100-continue`. It refuses what two readers could understand in two ways, such as two lengths or a carriage return inside a line, because the second message could hide in the first one. A name of a header that is not valid is not sent, and an end of line in a value becomes a space.

A body goes into one block of bytes as it comes, so many small chunks cost no more than a large one.

Limits protect a server: 64 KiB of headers, `maximumBody`, and one minute of silence.

On a machine of 8 cores, with a client on the same machine and 50 connections, the native server gave about 70,000 short answers per second and used 26 MB. `Bun.serve` behind the same program gave 55,000 and used 165 MB.

## What a target lacks

The names of a page exclude `std.fs.File`, `std.fs.Directory`, `std.process.Process` and `std.http.Server` (`MOD020`), and those of any JavaScript program exclude `std.parallel`. The checker reports the name where the program writes it, before it reads the file, so no message mentions a function of the library.

A server chooses its implementation with `@if std.build.target is "native"`, the only place where the targets differ. Both give a `Listener` and an `exchange`.

## Limits

- The interpreter and the compiler can't call a function of the platform. Such programs compare two engines instead of three.
- [Files keep the thread](tasks/Read%20files%20without%20keeping%20the%20thread.md), on both targets, and so do the wait for another program and the search of the address of a host on native.
- [A native program has no `https`](tasks/Use%20https%20in%20native%20programs.md).
- [A header has one value](tasks/Send%20several%20headers%20of%20the%20same%20name.md), so a response can set one cookie.
- [A body is whole in memory](tasks/Stream%20the%20bodies%20of%20HTTP.md), in both directions.
