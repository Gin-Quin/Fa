---
status: blocked
priority: P1
milestone: alpha
area: Tasks
depends-on: ["[[Join paths that skip parameter defaults]]", "[[Keep the caller reachable after starting a Never body]]", "[[Recheck calls through unchanged forwarders after a method edit]]", "[[Settle inferred errors on recursive calls]]"]
tags: [tasks, errors, checks, incremental, concurrency]
---

# Type errors from binding a started call

[Omit a default that can throw](../reviews/repros/alpha-collection/start-default-unhandled.fa). Both package checks at `8cf0cddbc` accept the unhandled creation. They warn `W-ERR-2` on [a handler for creation](../reviews/repros/alpha-collection/start-default-failure.fa), and `W-ERR-1` on `try start` with `E-ERR-10` on the enclosing declaration if only that default propagates. The same happens with a method.

[Creation can fail before the body runs](../../documentation/advanced/concurrency.md#tasks). Require `E-ERR-3` on a missing handler, a reachable creator handler and valid propagation for an escaping error of a selected default. The task can independently fail with the same error. Supplying the input, even explicit absence, skips that default. Keep the redundant-handler warning for errors that are fully handled in the default or can only come from the body.

Check declaration selection, receiver offsets, named inputs, imported helpers, generic substitution, repeated error variants and pattern defaults. Move the failing default between parameters while keeping the function signature unchanged, undo and compare both incremental checks with fresh results. Keep [native creation](Handle%20failing%20defaults%20before%20scheduling%20a%20task.md) and [JavaScript binding](Evaluate%20omitted%20defaults%20at%20start%20time%20on%20JavaScript.md) consistent with that distinction.

Check binding expressions that can leave before producing an argument. An async declaration currently accepts a default that waits before propagating an error, and a default whose handler returns from the declaration. Establish how those bindings complete at creation and how earlier owned inputs are released. Preserve ordinary call semantics. A declaration with one of these defaults does not by itself mean that a call selects it.

Classify the errors that can escape each selected binding independently of when it completes. A handled error does not escape even if the handler returns early. Keep the existing task result contract. The [binding rules](../../documentation/functions/defining-functions.md#parameters) place escaping errors at creation. Check the execution mode and completion of defaults separately before changing either backend.

[A callback used by an omitted default](../reviews/repros/alpha-collection/start-default-callback.fa) can throw even if its formal type has no errors. Both paths at `6206fdd73` accept creation without a handler. A handler for the join alone prints 0 on Bun, Node and native O0 and O3. Check supplying 42 and calling the same callback only in the body. In those controls keep the redundant creation-handler warning.

For a declared parameter pattern, check each possible fallback in binding order. A supplied object can still contain an absent field. Track both the concrete errors that can escape and which callback arguments the selected fallback can invoke. An error in the body alone remains a join error. Compare imports and edits that swap the callback used without changing the signature. [Function values with parameter patterns](Check%20pattern%20binding%20errors%20through%20function%20values.md) need the same declaration facts.

A [recursive call from a default](../reviews/repros/alpha-collection/start-default-recursive.fa) can select a later default while skipping the one that contains the call. Both package checks at `f411e2dc4` accept line 4. Require the same unhandled creation error there as outside the declaration. A creator handler should be reachable unless the call supplies both inputs. Check both directions of reference, mutual recursion and a skipped default containing an early return. The declared error set alone cannot distinguish a binding error from one in the body.
