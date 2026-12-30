//! Associated sentinel constants and measured service for table primitives.

use super::constants::BYTE_SPAN_POINT;
use super::interface::TableServicePort;
use super::types::{ByteSpan, Count, Offset, TablePoint};
use instrumentation::{Instruments, PointName};

impl Count {
    /// Zero logical items.
    pub const ZERO: Self = Self(0);
}

impl ByteSpan {
    /// A missing span starts past its end.
    pub const NO_SPAN: Self = Self {
        start: Offset(u32::MAX),
        end: Offset(u32::MIN),
    };
}

impl From<TablePoint> for PointName {
    fn from(point: TablePoint) -> Self {
        match point {
            TablePoint::ByteSpan => instrumentation::point_literal(BYTE_SPAN_POINT),
        }
    }
}

/// Measured service implementing [`TableServicePort`].
#[derive(Debug)]
pub(super) struct TableService<I> {
    /// Worker instrumentation selected at composition.
    instruments: I,
}

impl<I: Instruments> TableService<I> {
    /// Bind the selected instrumentation recorder.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> TableServicePort for TableService<I> {
    fn byte_span(&self, start: Offset, end: Offset) -> ByteSpan {
        self.instruments
            .measure(PointName::from(TablePoint::ByteSpan), || ByteSpan {
                start,
                end,
            })
    }
}
