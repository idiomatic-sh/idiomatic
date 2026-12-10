//! The `language` service: free functions named by verb over the domain's types, with no IO and
//! no ports. It says which files are json, and which of them are read as json with comments.

use super::constants::{
    COMMENTED_DOTFILES, COMMENTED_EXTENSION, COMMENTED_PREFIXES, EXTENSION, MANIFEST_EXTENSION,
    WORKSPACE_EXTENSION,
};
use crate::domain::syntax::types::{Dialect, SourceSlice};
use ryo_language::{Recognition, SourcePath};

/// The name of the file a path ends with.
fn file_name(path: SourcePath<'_>) -> SourceSlice<'_> {
    let raw = <&str>::from(path);
    SourceSlice(raw.rsplit('/').next().unwrap_or(raw))
}

/// Whether `path` names a json file: one ending in `.json`, `.jsonc`, `.code-workspace` or `.webmanifest`, or one of the
/// configurations named without an extension (`.babelrc`, `.eslintrc`, `.swcrc`).
#[must_use = "returns whether JSON recognizes the file path"]
pub(crate) fn reads(path: SourcePath<'_>) -> Recognition {
    let raw = <&str>::from(path);
    if [
        EXTENSION,
        COMMENTED_EXTENSION,
        WORKSPACE_EXTENSION,
        MANIFEST_EXTENSION,
    ]
    .iter()
    .any(|ending| raw.ends_with(ending))
        || COMMENTED_DOTFILES.contains(&file_name(path).0)
    {
        Recognition::Reads
    } else {
        Recognition::Declines
    }
}

/// How the file at `path` is read, as TypeScript and VS Code read it: a `.jsonc` or `.code-workspace` file, `tsconfig.json`, `jsconfig.json`, the
/// configurations named like them, and `.babelrc`, `.eslintrc` and `.swcrc` are json with comments; every other file is json as the standard defines it.
#[must_use = "returns the JSON dialect for the file path"]
pub(crate) fn dialect(path: SourcePath<'_>) -> Dialect {
    let raw = <&str>::from(path);
    let name = file_name(path);
    let extended = name.0.ends_with(EXTENSION)
        && COMMENTED_PREFIXES
            .iter()
            .any(|prefix| name.0.starts_with(prefix));
    if raw.ends_with(COMMENTED_EXTENSION)
        || raw.ends_with(WORKSPACE_EXTENSION)
        || COMMENTED_DOTFILES.contains(&name.0)
        || extended
    {
        Dialect::Jsonc
    } else {
        Dialect::Strict
    }
}
