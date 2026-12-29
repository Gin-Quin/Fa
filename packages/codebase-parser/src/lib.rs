//! `fa-codebase-parser`: the files of a Fa codebase and the name tables of
//! its folders (advanced brief §15.2), see [`codebase`].

pub mod codebase;
pub mod workspace;

pub use codebase::{
	Codebase, Configuration, DERIVED, Entry, FileKind, Folder, FolderId, Layout, PLATFORM_RENDERER,
	Root, SKIPPED_FOLDERS, ScanDiagnostic, SourceFile, is_identifier, is_package_source,
	settings_of,
};
pub use workspace::{
	Closest, Discovered, WorkspacePackages, discover, find_workspace, scan_workspace,
};
