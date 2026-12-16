---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, generics, modules, checks]
---

# Propagate generic copy checks through import cycles

In [this chain](../reviews/repros/alpha-callable/first/main.fa) the [even](../reviews/repros/alpha-callable/first/left.fa) and [odd](../reviews/repros/alpha-callable/first/right.fa) steps alternate between two modules. Step 13 copies a parameter. On `1a904fba1`, passing a task directly to step 12 or 13 gives `MEM003`. Calling step 0 passes in a standalone file and in a package.

Propagate copy requirements to a fixed point in each cyclic unit before diagnostics and interface publication. On edit, removing the only store must remove the requirement throughout the cycle. Test a read-only chain, both import orders, parallel builds and edits against fresh analysis. Returning the argument by value still requires a copy.

On `a0bf80994` a chain alternating between two files loses the error from 8 calls, and from 7 when the files are discovered in the other order, in a standalone program and on both package paths. Raising the four rounds of a cyclic unit to eight moves the loss to 16 calls. No constant bound is a fix.

Repeating whole files until no interface changes is not a fix either. It was tried on 16 December and refused in review.

- The requirement can ride on type parameters. [Each turn](../reviews/repros/alpha-cycles/rotate9/library/right.fa) rotates nine type arguments and the [caller](../reviews/repros/alpha-cycles/rotate9/application/main.fa) puts the task in the last one. [Eleven parameters through a callback](../reviews/repros/alpha-cycles/pack11/library/right.fa) behave the same. The copy is reached after more rounds than the unit has declarations. Both packages pass on `a0bf80994`. Expect `MEM003` at the call in `main.fa`, with the same answer standalone, on both package paths and after an edit.
- A first answer can be provisional. In [this valid package](../reviews/repros/alpha-cycles/transient/library/right.fa) a compile-time condition reads the return type of a function of the other file before that file is analyzed, and its arm copies the parameter. Later rounds skip the arm, but two functions that call each other then keep each other's requirement. The package must stay accepted and print 42. It passes today only because four rounds do not carry the false requirement to the caller: [calling `left.go` directly](../reviews/repros/alpha-cycles/transient-near/application/main.fa) gets a false `MEM003` on `a0bf80994`, on both package paths. Expect no error there either.
- Whole-file rounds are quadratic on valid chains. 64 copies of an integer went from 77 ms to 763 ms in a debug build, and the retained types from 568 to 4,468.

Compute the requirement per parameter. Record for each generic call which parameter receives which type argument of its caller. Close the copied set over these edges once the bodies of the unit are checked, starting from no requirement. Never start from the answer of an earlier round or of an earlier edit. Bound the work by the edges of the unit and measure 64, 256 and 1,000 calls against a read-only chain.
