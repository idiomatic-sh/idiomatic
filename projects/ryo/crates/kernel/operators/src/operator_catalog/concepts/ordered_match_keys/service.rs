//! Merge ordered keys, rejecting duplicates before yielding the first pair.
use super::interface::OrderedMatchKeysServicePort;
use super::schema::MergeOutcome;
use crate::operator_catalog::collections::operators::ordered_match::types::{
    OrderedKey, OrderedMatchRows,
};
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::{Instruments, PointName};

/// Keep the measurement open while the caller projects each matched pair.
struct MeasuredMatches<'a, I, Rows, Span> {
    /// Recorder selected by this worker.
    kit: &'a I,
    /// Original merge point shared with rejection reporting.
    point: PointName,
    /// Remaining pairs in key and row order.
    rows: Rows,
    /// Taken on first exhaustion or closed on early drop.
    span: Option<Span>,
}

impl<'a, I: Instruments, Rows, Span> MeasuredMatches<'a, I, Rows, Span> {
    /// Start forwarding the sequence without consuming or closing its span.
    pub(super) const fn new(kit: &'a I, point: PointName, rows: Rows, span: Span) -> Self {
        Self {
            kit,
            point,
            rows,
            span: Some(span),
        }
    }
}

impl<I: Instruments, Rows: Iterator<Item = OrderedMatchRows>, Span> Iterator
    for MeasuredMatches<'_, I, Rows, Span>
{
    type Item = OrderedMatchRows;
    fn next(&mut self) -> Option<Self::Item> {
        let pair = self.rows.next();
        if pair.is_none()
            && let Some(_span) = self.span.take()
        {
            self.kit.outcome(self.point, MergeOutcome::Succeeded.into());
        }
        pair
    }
}

/// Worker-selected merger with one measurement per complete merge.
#[derive(Clone)]
pub(super) struct OrderedMatchKeysService<I> {
    /// Recorder selected at composition.
    kit: I,
}
impl<I: Instruments> OrderedMatchKeysService<I> {
    /// Retain this recorder across input pairs.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit }
    }
}
impl<I: Instruments> OrderedMatchKeysServicePort for OrderedMatchKeysService<I> {
    fn merge_keys<'a, K>(
        &'a self,
        left: &'a [OrderedKey<K>],
        right: &'a [OrderedKey<K>],
    ) -> Result<impl Iterator<Item = OrderedMatchRows> + 'a, OperatorFault>
    where
        K: Ord + 'a,
    {
        let point = concat!(module_path!(), stringify!(::merge_keys)).into();
        let span = self.kit.span(point);
        for side in [right, left] {
            if side.windows(2).any(|pair| {
                matches!(pair, [first, second] if first.key == second.key
                    && first.point.order == second.point.order)
            }) {
                self.kit.outcome(point, MergeOutcome::Failed.into());
                return Err(OperatorFault::DuplicateOrder);
            }
        }
        let mut remaining = right.iter().peekable();
        let matches = left.iter().filter_map(move |entry| {
            while remaining
                .next_if(|candidate| {
                    candidate.key < entry.key
                        || (candidate.key == entry.key
                            && candidate.point.order <= entry.point.order)
                })
                .is_some()
            {}
            remaining
                .next_if(|candidate| candidate.key == entry.key)
                .map(|matched| OrderedMatchRows {
                    left: entry.point.row,
                    right: matched.point.row,
                })
        });
        Ok(MeasuredMatches::new(&self.kit, point, matches, span))
    }
}
