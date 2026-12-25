# Codebase Parser

`Codebase::scan_package` and `Codebase::scan_standalone` scan source files. `Codebase::from_paths` builds the same tables from relative paths. Each folder has a table of files and subfolders, with the contents of `(group)` folders merged into their parent. The scanner reports invalid names (`MOD001`), names that differ only by case (`MOD002`) and duplicate entries (`MOD003`).

The [checker](../checker/src/modules.rs) resolves bare names in lexical scopes and the prelude. [`Codebase::lookup`](src/codebase.rs) selects a namespace available in the current file. `Codebase::member` follows one component of an [explicit path](../../documentation/architecture/modules.md#name-lookup) in that table. For example, a missing `folder.count` is an error even when `root.count` exists.

`Codebase::from_packages` builds a `deps` table for each package. Each key points at the corresponding library root. Several keys can share one library. `Codebase::suggested_path` consults the tables without requesting any source files from the driver.
