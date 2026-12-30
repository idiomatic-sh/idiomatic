//! VM frame limits, fast-gate flag bits, and screened-clause demand flag bits.

/// Maximum number of live lexically-scoped node/token registers in one VM frame.
pub(crate) const MAX_VM_REGS: usize = 24;
/// Maximum number of bound capture slots in one match row.
pub(crate) const MAX_VM_SLOTS: usize = 24;
/// Fast-gate flag: clause has a maximum end byte offset bound.
pub(crate) const FG_HAS_MAX_END: u8 = 1 << 0;
/// Fast-gate flag: clause has an ASCII first-byte mask.
pub(crate) const FG_HAS_FIRST_BYTE: u8 = 1 << 1;
/// Fast-gate flag: clause has required root needles.
pub(crate) const FG_HAS_NEEDLES: u8 = 1 << 2;
/// Fast-gate flag: clause requires a preceding sibling.
pub(crate) const FG_NEEDS_PREV: u8 = 1 << 3;
/// Fast-gate flag: clause requires a following sibling.
pub(crate) const FG_NEEDS_NEXT: u8 = 1 << 4;
/// Fast-gate flag: clause requires the same needle byte at least twice.
pub(crate) const FG_NEEDLE_TWICE: u8 = 1 << 5;
/// Fast-gate flag: clause has hoisted scoped ancestor guards checked against `active_guards`.
pub(crate) const FG_HAS_SCOPED_GUARDS: u8 = 1 << 6;
/// Screened-clause flag: clause belongs to a rule's exclude set.
pub(crate) const SC_IS_EXCLUDE: u8 = 1 << 0;
/// Screened-clause flag: clause requires descending unknown kinds (`>= 1024`).
pub(crate) const SC_DESCEND_UNKNOWN: u8 = 1 << 1;
/// Screened-clause flag: clause is a token-root clause.
pub(crate) const SC_HAS_TOKEN_ROOT: u8 = 1 << 2;
/// Screened-clause flag: clause requires lexical tokens.
pub(crate) const SC_NEEDS_TOKENS: u8 = 1 << 3;
/// Screened-clause flag: clause requires CFG analysis.
pub(crate) const SC_NEEDS_CFG: u8 = 1 << 4;
/// Screened-clause flag: clause inspects ancestor frames.
pub(crate) const SC_NEEDS_ANCESTORS: u8 = 1 << 5;
