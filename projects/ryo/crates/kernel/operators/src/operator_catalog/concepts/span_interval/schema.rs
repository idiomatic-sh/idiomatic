//! Validate physical endpoints against the byte count of the active source.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::{ByteSpan, CellWord, Count};

/// The two input words and the physical extent in which they are interpreted.
pub(crate) struct SpanInterval {
    /// The start endpoint comes from this span.
    pub(crate) left: CellWord,
    /// The end endpoint comes from this span.
    pub(crate) right: CellWord,
    /// Length of the source in bytes.
    pub(crate) source_len: Count,
}

/// A checked, packed interval ready for publication.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CheckedSpan(CellWord);

impl From<CheckedSpan> for CellWord {
    fn from(span: CheckedSpan) -> Self {
        span.0
    }
}

impl TryFrom<SpanInterval> for CheckedSpan {
    type Error = OperatorFault;
    fn try_from(interval: SpanInterval) -> Result<Self, Self::Error> {
        let left = u64::from(interval.left);
        let right = u64::from(interval.right);
        let source_len = interval.source_len;
        let absent = (u64::from(u32::from(ByteSpan::NO_SPAN.start)) << u32::BITS)
            | u64::from(u32::from(ByteSpan::NO_SPAN.end));
        let low = u64::from(u32::MAX);
        for word in [left, right] {
            let upper = word & low;
            if word != absent
                && (word >> u32::BITS > upper
                    || usize::try_from(upper)
                        .map_or(true, |offset| offset > usize::from(source_len)))
            {
                return Err(OperatorFault::InvalidSpan);
            }
        }
        let composed = if left == absent || right == absent {
            absent
        } else {
            if left >> u32::BITS > right & low {
                return Err(OperatorFault::InvalidSpan);
            }
            (left & !low) | (right & low)
        };
        Ok(Self(composed.into()))
    }
}
