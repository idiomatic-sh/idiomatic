//! Projection and buffer size constants for `NumberedWalk`.

use ryo_relations::catalog::types::Relation;

/// Native tree relations projected directly from a file's `FileTree`.
pub(super) const PROJECTIONS: &[Relation] = &[Relation::SemanticSyntax, Relation::SemanticChild];

/// Token-word vector capacity above which `TypedWalkReader::words` shrinks back to `RETAIN_WORDS`.
pub(super) const TRIGGER_WORDS: usize = 65_536;

/// Retained token-word capacity after shrinking an oversized buffer (`8_192` symbols = `32 KiB`).
pub(super) const RETAIN_WORDS: usize = 8_192;

/// Notes byte capacity above which `TypedWalkReader::notes` shrinks back to `RETAIN_NOTES_BYTES` (`64 KiB`).
pub(super) const TRIGGER_NOTES_BYTES: usize = 64 * 1024;

/// Retained per-file notes byte capacity after shrinking (`8 KiB`).
pub(super) const RETAIN_NOTES_BYTES: usize = 8 * 1024;
