# Stale or incomplete payloads of generic union instances

Repros of the type-store defect found by task M5 (ownership categories) and its review, 2026-11-25. See `design/todo.md`, "Payloads of generic union instances are built once".

- `store_reader_review.rs` (reviewer): four probes of existing readers that pass on the trunk and must keep passing (`retained_analysis_keeps_instance_payloads`, `retained_box_still_has_data_for_lowering`, `rebuilt_instance_does_not_disagree_with_checker_cache`, `checker_cache_can_remember_a_placeholder_after_global_completion`), and `observed_diagnostics_after_member_payload_edit`, which fails on the trunk (a reused session misses `E-TYPE-1` that a fresh session reports). Sources: `retained-instance-{before,after}.fa`.
- `stale-instance-cases.rs` (M5): the three cases with the categories a correct store gives (an instance built before its declaration has data; an edited `Choice<Item>`, `revised-generic-{before,after}.fa`; a local placeholder hiding published global data). The query answers `Unresolved` for them today.

To run them: copy the `.rs` file and its sources into `packages/analyzer/src/types/ownership/` and declare it as a `#[cfg(test)]` module of `ownership.rs`.
