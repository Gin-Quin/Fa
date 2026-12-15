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
