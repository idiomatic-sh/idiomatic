//! Check a complete relation answer through the worker.

use crate::inbound::use_cases::walk::fixtures::FillSummary;
use ryo_language::{CatalogMembership, RelationsItem};

/// Require all columns and an independent row count.
pub(crate) fn check<R>(summary: &FillSummary, expected: usize)
where
    R: RelationsItem,
    CatalogMembership: From<[R; 0]>,
{
    assert_eq!(
        summary.answer,
        ryo_language::FactAnswer::Answered(ryo_language::FillExtent::Asked)
    );
    assert_eq!(usize::from(summary.columns), R::columns().len());
    assert_eq!(usize::from(summary.rows), expected);
}
