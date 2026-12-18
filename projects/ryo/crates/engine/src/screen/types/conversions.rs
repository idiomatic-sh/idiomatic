//! Transparent standard trait conversions for [`super`] screening types.

use super::{LocatedNodes, NodeSet, ScreenResults, ScreenScratch};
use crate::screen::concepts::exact::types::LocationColumn;

impl From<&ScreenScratch> for ScreenResults {
    fn from(state: &ScreenScratch) -> Self {
        Self {
            literal_positions: state.eval.literal_positions.scanned_delta,
            distinct_pairs: state.eval.distinct_pairs,
        }
    }
}

impl<'a> From<LocatedNodes<'a>> for &'a [LocationColumn] {
    fn from(located: LocatedNodes<'a>) -> Self {
        located.columns
    }
}

impl<'a> From<LocatedNodes<'a>> for NodeSet<'a> {
    fn from(located: LocatedNodes<'a>) -> Self {
        located.nodes
    }
}
