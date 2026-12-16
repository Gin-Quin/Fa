---
status: todo
priority: P1
milestone: alpha
area: Analyzer
tags: [analyzer, incremental, modules, parameters, checks]
---

# Recheck calls through unchanged forwarders after a method edit

In [this package](../reviews/repros/alpha-bindings/forward/application/main.fa), [make](../reviews/repros/alpha-bindings/forward/library/make.fa) returns a [Box](../reviews/repros/alpha-bindings/forward/library/Box.fa). Remove ` = 0` from `work` and undo. With a caller supplying `value = 1`, rename the parameter to `amount` and undo. Fresh analysis produces `FN024` and `FN023` on the respective edits.

At `8cf0cddbc`, both `Session::update` and package analysis with a prior report leave the caller unchanged. They miss the new diagnostic or keep it after undo. Recheck consumers of the declaration that supplies the call signature even when the intervening function keeps the same result type. Compare both edit directions, ordered parameter swaps, removed owners, unrelated reuse and different thread counts. Preserve valid calls through an unchanged owner.

## Rename a method and undo

In the [inline field](../reviews/repros/alpha-drops/generic-instances/rename-simple/) and [alias](../reviews/repros/alpha-drops/generic-instances/rename-alias/) packages, rename `get` to `take` in `application/Token.foreign.fa`. Leave `Choice` and `inspect` unchanged. Fresh analysis drops the use of `Token.get` and gives `E-OBJ-5` in `inspect`. Both a reused session and the pipeline with a prior report keep the old use and accept the call. Undo must restore the use and clear the error. Also start with `take` and rename it to `get` to check for a stale refusal.

Repeat with the [generic inline field](../reviews/repros/alpha-drops/generic-instances/basic/) once [generic instance lookup](Resolve%20the%20methods%20of%20a%20generic%20instance%20that%20no%20code%20spells.md) accepts its initial call. Review 3 of implicit destructors reproduced both stale results there. A direct `Token<Integer>` parameter or a spelling of that instance in `inspect` already rechecks correctly.
