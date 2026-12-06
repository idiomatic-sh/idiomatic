//! Distinguished table values.

use super::types::{ByteSpan, Offset};

/// An absent span starts past its end.
pub const NO_SPAN: ByteSpan = ByteSpan {
    start: Offset(u32::MAX),
    end: Offset(u32::MIN),
};

/// Empty text used exclusively on rejected UTF-8 input.
pub(super) const EMPTY_NAME: &str = "";
