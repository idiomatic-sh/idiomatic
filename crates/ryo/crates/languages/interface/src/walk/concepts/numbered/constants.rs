//! Projection and empty-word constants for `NumberedWalk`.

use ryo_relations::Relation;

/// Native tree relations projected directly from a file's `FileTree`.
pub(super) const PROJECTIONS: &[Relation] = &[Relation::SemanticSyntax, Relation::SemanticChild];

/// Empty UTF-8 bytes interned at slot 0 of every frozen fixed-name dictionary.
pub(super) const EMPTY_BYTES: &[u8] = b"";
