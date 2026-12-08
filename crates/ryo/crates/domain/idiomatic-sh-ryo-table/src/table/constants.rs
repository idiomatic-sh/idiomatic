//! Distinguished table values.

use super::types::{ByteSpan, wrap_offset};

/// An absent span starts past its end.
pub const NO_SPAN: ByteSpan = ByteSpan {
    start: wrap_offset(u32::MAX),
    end: wrap_offset(u32::MIN),
};

/// Empty text used exclusively on rejected UTF-8 input.
pub(super) const EMPTY_NAME: &str = "";

/// First width where sorted name lookup wins on both Django-derived name families.
pub(super) const INDEXABLE_WIDTH: usize = 192;
