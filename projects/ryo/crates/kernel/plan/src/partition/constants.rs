//! Column names owned by rule partitioning.

use ryo_table::{NameText, table::service::name_literal};

/// Canonical relation name of the file inventory relation (`filesystem.file`).
pub(crate) const FILE_INVENTORY_NAME: &str = "filesystem.file";
/// Output column written by a `file` emit subject eligible for per-file slicing.
pub(crate) const FILE_SUBJECT: NameText<'static> = name_literal(b"file");
/// Parent column name on a native child-edge base relation.
pub(crate) const PARENT_COLUMN: NameText<'static> = name_literal(b"parent");
/// Child column name on a native child-edge base relation.
pub(crate) const CHILD_COLUMN: NameText<'static> = name_literal(b"child");
/// Node identity column name on tree-backed axis inputs.
pub(crate) const ID_COLUMN: NameText<'static> = name_literal(b"id");
/// Canonical alias assigned to the sole source of a cut-boundary pushed filter select.
/// Matches `canonical_alias(0)` in `lower::concepts::canonical`; `intern_steps` also re-normalizes
/// every pushed single-source select immediately after pushdown.
pub(crate) const PUSHED_SOURCE_ALIAS: &str = "$0";
