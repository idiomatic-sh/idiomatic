//! Measuring count, outcome, projection, and empty-word constants for `NumberedWalk`.

use instrumentation::{CountName, OutcomeName, count_literal, outcome_literal};
use ryo_relations::Relation;

/// Native tree relations projected directly from a file's `FileTree`.
pub(super) const PROJECTIONS: &[Relation] = &[Relation::SemanticSyntax, Relation::SemanticChild];

/// Empty UTF-8 bytes interned at slot 0 of every frozen fixed-name dictionary.
pub(super) const EMPTY_BYTES: &[u8] = b"";

/// Measurement count name for walked tree elements and token words.
pub(super) const COUNT_ELEMENTS: CountName = count_literal(b"elements");

/// Measurement count name for written per-file project note bytes.
pub(super) const COUNT_BYTES: CountName = count_literal(b"bytes");

/// Outcome recorded when a file walk succeeds.
pub(super) const OUTCOME_WALKED: OutcomeName = outcome_literal(b"walked");

/// Outcome recorded when a file walk returns `WalkError::Library`.
pub(super) const OUTCOME_LIBRARY: OutcomeName = outcome_literal(b"library");

/// Outcome recorded when a file walk returns `WalkError::Unsupported`.
pub(super) const OUTCOME_UNSUPPORTED: OutcomeName = outcome_literal(b"unsupported");
