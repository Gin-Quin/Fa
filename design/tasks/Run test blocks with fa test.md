---
status: done
priority: P3
milestone: alpha
area: CLI
tags: [cli, level-1, tests, driver]
ids: ["26"]
---

# Run test blocks with fa test

Bring [test blocks](../../documentation/architecture/testing.md#writing-a-test) to the checker, IR and `fa test`. Identify the subset of test discovery that works before multi-file modules arrive.

## Acceptance

- Check passing and failing assertions, test names, source locations and the command’s exit status. Compare the same test body on both engines.
- Keep test-only declarations out of normal builds. Record the remaining package and workspace behavior under [level 2](Implement%20language%20level%202.md).

## Result

`a1e7e238c`

The CLI discovers standalone files or accepts explicit paths. Both engines exercise test isolation, selection and assertion details. [Package discovery](Implement%20language%20level%202.md) needs modules and project configuration.
