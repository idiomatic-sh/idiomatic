//! Distinguished table values.

use super::types::{ByteSpan, Offset};

/// An absent span starts past its end.
pub const NO_SPAN: ByteSpan = ByteSpan {
    start: Offset::from_le_bytes([255; 4]),
    end: Offset::from_le_bytes([0; 4]),
};

/// The fill width differs from its declared schema.
pub(super) const INVALID_WIDTH: &str = "invalid column count";

/// A fill contains columns of different lengths.
pub(super) const UNEQUAL_LENGTHS: &str = "unequal column lengths";

/// The transfer destination lacks a public null identifier.
pub(super) const MISSING_NULL: &str = "missing public null symbol";

/// Introduces the existing schema in a provider conflict.
pub(super) const CONFLICTING_PROVIDER: &str =
    "file frontier schema differs between providers: existing ";

/// Introduces the other schema in a provider conflict.
pub(super) const INCOMING_PROVIDER: &str = ", incoming ";

/// The population schema differs from the prepared schema.
pub(super) const STEP_MISMATCH: &str = "frontier schema differs from its prepared step";

/// The retained population exceeds addressable memory.
pub(super) const ROW_OVERFLOW: &str = "closed population exceeds address space";

/// A file cannot cross the handoff.
pub(super) const UNBOUND_FILE: &str = "unbound file on handoff";

/// A node origin cannot cross the handoff.
pub(super) const UNBOUND_NODE: &str = "unbound node origin on file handoff";

/// A symbol cannot cross the handoff.
pub(super) const UNBOUND_WORD: &str = "unbound symbol on handoff";

/// The symbol kind spelling used in provider diagnostics.
pub(super) const SYMBOL_KIND: &str = "Sym";

/// The number kind spelling used in provider diagnostics.
pub(super) const NUMBER_KIND: &str = "Num";

/// Empty text used exclusively on rejected UTF-8 input.
pub(super) const EMPTY_NAME: &str = "";

/// Four words cover the common grouping keys.
pub(super) const INLINE: usize = 4;
