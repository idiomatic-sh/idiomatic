//! Distinguished table values.

use super::types::{ByteSpan, Offset};

/// An absent span starts past its end.
pub const NO_SPAN: ByteSpan = ByteSpan {
    start: Offset::from_le_bytes([255; 4]),
    end: Offset::from_le_bytes([0; 4]),
};
