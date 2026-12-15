//! The names of the `scopes` concept: where the file itself is.
use ryo_language::Position;

/// Where the file itself is, as an owner: the root of its tree.
pub(crate) const FILE_OWNER: Position = Position(0_u32);
