//! The names of the `scopes` concept: where the file itself is.

/// Where the file itself is, as an owner: the root of its tree.
pub(crate) const FILE_OWNER: ryo_language::Position =
    ryo_language::position_from_le_bytes(0_u32.to_le_bytes());
