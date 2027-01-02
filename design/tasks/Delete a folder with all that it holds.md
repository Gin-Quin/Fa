---
status: backlog
priority: P4
milestone: next
area: Library
tags: [library, files]
ids: []
depends-on: []
---

# Delete a folder with all that it holds

[`Directory.delete`](../../documentation/operations/files.md) only deletes an empty folder. A program that made a temporary folder walks it and deletes each file, then each folder. The compiler in Fa had four copies of this walk, and now [one function](../../compiler/packages/foundation/library/removeDirectory.fa).

## To decide

- An option of `Directory.delete`, or a function with its own name, so that nobody deletes a tree by mistake (recommended).
- A temporary folder that deletes itself at the end of its scope, like the other resources.

## Acceptance

- A link inside the folder is deleted, and never what it leads to.
- An error names the first path that can't be deleted. What follows stays.
