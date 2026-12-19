//! Checked conversion from relative regex byte offsets into a packed source span.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::{CellWord, Count};
use std::ops::Range;

/// A byte range returned by the regular expression engine.
pub(crate) struct RelativeOffsets(pub Range<usize>);

/// An interval in a particular slice of the source.
pub(crate) struct MatchRange(pub Count, pub RelativeOffsets);

/// A byte span that fits both packed table endpoints.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct AbsoluteSpan(CellWord);

impl From<AbsoluteSpan> for CellWord {
    fn from(span: AbsoluteSpan) -> Self {
        span.0
    }
}

/// Pack a match only when both inclusive start and exclusive end fit the table's span words.
impl TryFrom<MatchRange> for AbsoluteSpan {
    type Error = OperatorFault;
    fn try_from(
        MatchRange(start, RelativeOffsets(range)): MatchRange,
    ) -> Result<Self, Self::Error> {
        let offset = |relative| {
            let Some(physical) = usize::from(start).checked_add(relative) else {
                return Err(OperatorFault::InvalidSourceMatchSpan);
            };
            u32::try_from(physical)
                .map(u64::from)
                .map_err(|_overflow| OperatorFault::InvalidSourceMatchSpan)
        };
        Ok(Self(
            ((offset(range.start)? << u32::BITS) | offset(range.end)?).into(),
        ))
    }
}
