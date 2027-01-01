//! Reserved keyword classification and parsed kind-selection types for DSL argument parsing.

use super::super::ir_ids::types::TickCount;
use ryo::query::select::Kinds;

/// Parsed AST [`Kinds`] filter paired with its proportional native byte footprint.
pub(crate) struct ParsedKinds {
    /// Canonical Ryo kind selection.
    pub(crate) kinds: Kinds,
    /// Native byte footprint of kind strings carried in `kinds`.
    pub(crate) payload_bytes: TickCount,
}

/// Closed check outcome when matching a keyword against a method's reserved parameter set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KwargRole {
    /// Keyword is handled directly by the caller and skipped by inline predicate parsing.
    Reserved,
    /// Keyword should be parsed as an inline node predicate.
    Predicate,
}

/// Closed set of reserved keyword parameters for inline predicate parsing.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReservedKwargs {
    /// No reserved keywords (`select.contents`).
    None,
    /// `kind` (`select.ast`, `parent`, `prev`, `next`, `prior`, `leading`, `child`, etc.).
    Kind,
    /// `outside`, `inside` (`select.line`).
    LineScope,
    /// `kind`, `through` (`after`, `before`, etc.).
    KindThrough,
    /// `name`, `kind`, `through` (`field`).
    NameKindThrough,
    /// `kind`, `outside` (`contains`).
    KindOutside,
    /// `kind`, `through`, `outside`.
    KindThroughOutside,
    /// `prop`, `kind`, `through`, `outside` (`after_same`, `before_same`).
    PropKindThroughOutside,
}
