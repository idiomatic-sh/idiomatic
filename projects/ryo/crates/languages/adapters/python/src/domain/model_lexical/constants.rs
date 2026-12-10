//! The constants of the model's `lexical` part.

use ryo_language::{NameText, Position};

/// The module: the root of the file's nodes, and its outermost scope.
pub(crate) const MODULE: Position = ryo_language::position_from_le_bytes((0_u32).to_le_bytes());

/// The position of no node.
pub(crate) const NO_NODE: Position = ryo_language::position_from_le_bytes(u32::MAX.to_le_bytes());

/// What a wildcard import names in place of a name.
pub(crate) const WILDCARD: NameText<'static> = ryo_language::name_literal(b"*");
